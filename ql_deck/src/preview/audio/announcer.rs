//! What the announcer of the game says before a round, which recordings do not hold.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use ql_sqx::scene::{Effect, Marker, MarkerKind, Occurrence};

/// The folder the sounds are named in, whatever voice is heard.
const FOLDER: &str = "sound/vo/";
/// The last words before a round with how long before its start they begin. They are a second apart,
/// and "fight" takes the 630 ms before the start.
const COUNT: [(&str, Duration); 4] = [
    ("three", Duration::from_millis(3630)),
    ("two", Duration::from_millis(2630)),
    ("one", Duration::from_millis(1630)),
    ("fight", Duration::from_millis(630)),
];
/// Said so that it ends just as the count begins.
const INTRODUCTION: (&str, Duration) = ("round_begins_in", Duration::from_millis(5730));

/// Whose voice announces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Announcer {
    #[default]
    Standard,
    Female,
    Evil,
}

impl Announcer {
    pub(crate) const ALL: [Self; 3] = [Self::Standard, Self::Female, Self::Evil];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Female => "Female",
            Self::Evil => "Evil",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Standard => FOLDER,
            Self::Female => "sound/vo_female/",
            Self::Evil => "sound/vo_evil/",
        }
    }

    /// The files that can give a sound in this voice, the standard voice last.
    pub(super) fn files(self, name: &str) -> Vec<String> {
        match name.strip_prefix(FOLDER) {
            Some(word) if self != Self::Standard => {
                Vec::from([format!("{}{word}", self.folder()), name.into()])
            }
            _ => Vec::from([name.into()]),
        }
    }
}

/// The announcements of all rounds that were counted down and started, in the order of time.
pub(crate) fn announcements(markers: &[Marker]) -> Vec<Occurrence> {
    let mut counted_since = None;
    let mut said = Vec::new();
    for marker in markers {
        match marker.kind {
            MarkerKind::RoundCountdown { .. } => counted_since = Some(marker.at),
            MarkerKind::RoundStart { .. } => {
                let Some(since) = counted_since.take() else {
                    continue;
                };
                said.extend(core::iter::once(INTRODUCTION).chain(COUNT).filter_map(
                    |(word, before)| {
                        let at = marker.at.checked_sub(before).filter(|&at| at >= since)?;
                        Some(Occurrence {
                            at,
                            client: None,
                            position: [0.0; 3],
                            effect: Effect::Announcement(format!("{FOLDER}{word}")),
                        })
                    },
                ));
            }
            _ => {}
        }
    }
    said
}

/// Those after `from` up to `to`.
pub(super) fn between(said: &[Occurrence], from: Duration, to: Duration) -> &[Occurrence] {
    let first = said.partition_point(|occurrence| occurrence.at <= from);
    let end = said.partition_point(|occurrence| occurrence.at <= to);
    &said[first..end.max(first)]
}

#[cfg(test)]
mod announcer_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes;

    fn words(said: &[Occurrence]) -> Vec<(u128, &str)> {
        said.iter()
            .map(|occurrence| {
                let Effect::Announcement(name) = &occurrence.effect else {
                    panic!("an announcement: {occurrence:?}");
                };
                (occurrence.at.as_millis(), name.trim_start_matches(FOLDER))
            })
            .collect()
    }

    #[test]
    fn fight_ends_as_the_round_starts() {
        let markers = [
            test_scenes::marker(10, MarkerKind::RoundCountdown { number: 1 }),
            test_scenes::marker(20, MarkerKind::RoundStart { number: 1 }),
        ];

        let said = announcements(&markers);

        assert_eq!(
            words(&said),
            [
                (14_270, "round_begins_in"),
                (16_370, "three"),
                (17_370, "two"),
                (18_370, "one"),
                (19_370, "fight"),
            ]
        );
        let heard = between(&said, Duration::from_secs(17), Duration::from_secs(19));
        assert_eq!(words(heard), [(17_370, "two"), (18_370, "one")]);
    }

    #[test]
    fn nothing_is_said_before_the_countdown_or_without_one() {
        let markers = [
            test_scenes::marker(5, MarkerKind::RoundStart { number: 1 }),
            test_scenes::marker(18, MarkerKind::RoundCountdown { number: 2 }),
            test_scenes::marker(20, MarkerKind::RoundStart { number: 2 }),
            test_scenes::marker(30, MarkerKind::RoundCountdown { number: 3 }),
        ];

        let said = announcements(&markers);

        assert_eq!(words(&said), [(18_370, "one"), (19_370, "fight")]);
    }

    #[rstest]
    #[case::standard(Announcer::Standard, "sound/vo/one", &["sound/vo/one"])]
    #[case::evil(Announcer::Evil, "sound/vo/one", &["sound/vo_evil/one", "sound/vo/one"])]
    #[case::other_sounds(Announcer::Female, "sound/items/flight", &["sound/items/flight"])]
    fn a_voice_has_its_own_folder(
        #[case] announcer: Announcer,
        #[case] name: &str,
        #[case] expected: &[&str],
    ) {
        assert_eq!(announcer.files(name), expected);
    }
}
