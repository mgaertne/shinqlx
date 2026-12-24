use alloc::string::String;
use core::time::Duration;
use std::path::PathBuf;

use ql_sqx::findings::{Scope, Thresholds};

use super::lifecycle::Rules;
use super::review::ReviewSettings;
use super::storage::Limits;

const MEBIBYTE: u64 = 1024 * 1024;

/// What the server cvars say about recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// When to record.
    pub rules: Rules,
    /// Where recordings are stored.
    pub directory: PathBuf,
    /// How long recordings are kept.
    pub limits: Limits,
    /// Whether the commands of the clients are recorded.
    pub record_inputs: bool,
    /// How finished recordings are looked through, `None` if they are not.
    pub review: Option<ReviewSettings>,
}

impl Settings {
    /// Reads the settings with `cvar`, which returns the value of a cvar. Unset or invalid cvars mean
    /// their default, a limit of `0` means no limit.
    pub fn from_cvars(cvar: impl Fn(&str) -> Option<String>) -> Self {
        let number = |name: &str, default: u64| {
            cvar(name)
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(default)
        };
        let limit = |name, default, unit: u64| {
            Some(number(name, default))
                .filter(|&value| value > 0)
                .map(|value| value.saturating_mul(unit))
        };
        let directory = cvar("qlx_demoDir")
            .filter(|directory| !directory.is_empty())
            .map_or_else(
                || PathBuf::from(cvar("fs_homepath").unwrap_or_default()).join("demos"),
                PathBuf::from,
            );
        Self {
            rules: Rules {
                enabled: number("qlx_demoRecord", 0) != 0,
                require_human: number("qlx_demoRequireHuman", 1) != 0,
                max_length: limit("qlx_demoMaxMinutes", 90, 60).map(Duration::from_secs),
            },
            directory,
            limits: Limits {
                max_age: limit("qlx_demoKeepUnrequestedHours", 24, 3600).map(Duration::from_secs),
                max_requested_age: limit("qlx_demoKeepRequestedDays", 30, 86400)
                    .map(Duration::from_secs),
                max_total_bytes: limit("qlx_demoMaxTotalMB", 5120, MEBIBYTE),
                min_free_bytes: limit("qlx_demoMinFreeMB", 1024, MEBIBYTE),
            },
            record_inputs: number("qlx_demoUsercmds", 1) != 0,
            review: (number("qlx_demoReview", 1) != 0).then(|| review_settings(&number)),
        }
    }
}

fn review_settings(number: &impl Fn(&str, u64) -> u64) -> ReviewSettings {
    let defaults = Thresholds::default();
    let count =
        |name, default: u32| u32::try_from(number(name, default.into())).unwrap_or(u32::MAX);
    let millis = |duration: Duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    ReviewSettings {
        thresholds: Thresholds {
            afk: Duration::from_secs(number("qlx_demoReviewAfkSeconds", defaults.afk.as_secs())),
            team_damage: count("qlx_demoReviewTeamDamage", defaults.team_damage),
            gap: Duration::from_millis(number("qlx_demoReviewGapMs", millis(defaults.gap))),
            gaps: count("qlx_demoReviewGaps", defaults.gaps),
            rail_first_command_hits: count(
                "qlx_demoReviewRailHits",
                defaults.rail_first_command_hits,
            ),
            rail_first_command_percent: count(
                "qlx_demoReviewRailPercent",
                defaults.rail_first_command_percent,
            ),
            tracking_frames: count("qlx_demoReviewTrackFrames", defaults.tracking_frames),
            tracking_percent: count("qlx_demoReviewTrackPercent", defaults.tracking_percent),
            tracking_factor: count("qlx_demoReviewTrackFactor", defaults.tracking_factor),
        },
        scope: if number("qlx_demoReviewWarmup", 0) != 0 {
            Scope::MatchAndWarmup
        } else {
            Scope::Match
        },
        auto_request: number("qlx_demoAutoRequest", 1) != 0,
    }
}

#[cfg(test)]
mod settings_tests {
    use alloc::collections::BTreeMap;

    use pretty_assertions::assert_eq;

    use super::*;

    fn settings(cvars: &[(&str, &str)]) -> Settings {
        let cvars: BTreeMap<_, _> = cvars.iter().copied().collect();
        Settings::from_cvars(|name| cvars.get(name).map(|&value| value.into()))
    }

    #[test]
    fn without_cvars_nothing_is_recorded_and_the_defaults_apply() {
        let settings = settings(&[("fs_homepath", "/srv/quake")]);

        assert_eq!(
            settings,
            Settings {
                rules: Rules {
                    enabled: false,
                    require_human: true,
                    max_length: Some(Duration::from_secs(90 * 60)),
                },
                directory: "/srv/quake/demos".into(),
                limits: Limits {
                    max_age: Some(Duration::from_secs(24 * 3600)),
                    max_requested_age: Some(Duration::from_secs(30 * 86400)),
                    max_total_bytes: Some(5120 * MEBIBYTE),
                    min_free_bytes: Some(1024 * MEBIBYTE),
                },
                record_inputs: true,
                review: Some(ReviewSettings {
                    thresholds: Thresholds::default(),
                    scope: Scope::Match,
                    auto_request: true,
                }),
            }
        );
    }

    #[test]
    fn cvars_set_the_review() {
        let settings = settings(&[
            ("qlx_demoReviewAfkSeconds", "30"),
            ("qlx_demoReviewTeamDamage", "200"),
            ("qlx_demoReviewGapMs", "150"),
            ("qlx_demoReviewGaps", "8"),
            ("qlx_demoReviewRailHits", "10"),
            ("qlx_demoReviewRailPercent", "40"),
            ("qlx_demoReviewTrackFrames", "500"),
            ("qlx_demoReviewTrackPercent", "20"),
            ("qlx_demoReviewTrackFactor", "4"),
            ("qlx_demoReviewWarmup", "1"),
            ("qlx_demoAutoRequest", "0"),
        ]);

        assert_eq!(
            settings.review,
            Some(ReviewSettings {
                thresholds: Thresholds {
                    afk: Duration::from_secs(30),
                    team_damage: 200,
                    gap: Duration::from_millis(150),
                    gaps: 8,
                    rail_first_command_hits: 10,
                    rail_first_command_percent: 40,
                    tracking_frames: 500,
                    tracking_percent: 20,
                    tracking_factor: 4,
                },
                scope: Scope::MatchAndWarmup,
                auto_request: false,
            })
        );
    }

    #[test]
    fn the_review_can_be_switched_off() {
        assert_eq!(settings(&[("qlx_demoReview", "0")]).review, None);
    }

    #[test]
    fn cvars_replace_the_defaults() {
        let settings = settings(&[
            ("qlx_demoRecord", "1"),
            ("qlx_demoRequireHuman", "0"),
            ("qlx_demoMaxMinutes", "0"),
            ("qlx_demoDir", "/var/demos"),
            ("qlx_demoKeepUnrequestedHours", "2"),
            ("qlx_demoKeepRequestedDays", "3"),
            ("qlx_demoMaxTotalMB", "0"),
            ("qlx_demoMinFreeMB", "-5"),
            ("qlx_demoUsercmds", "0"),
        ]);

        assert!(!settings.record_inputs);

        assert!(settings.rules.enabled);
        assert!(!settings.rules.require_human);
        assert_eq!(settings.rules.max_length, None);
        assert_eq!(settings.directory, PathBuf::from("/var/demos"));
        assert_eq!(settings.limits.max_age, Some(Duration::from_secs(7200)));
        assert_eq!(
            settings.limits.max_requested_age,
            Some(Duration::from_secs(3 * 86400))
        );
        assert_eq!(settings.limits.max_total_bytes, None);
        assert_eq!(settings.limits.min_free_bytes, Some(1024 * MEBIBYTE));
    }
}
