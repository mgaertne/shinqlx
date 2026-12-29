//! Looks through a finished recording for moments worth a review by the admins, notes them next to
//! it and asks to keep it when a finding is suspicious. Runs on the thread that wrote the file.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use ql_sqx::ArchiveReader;
use ql_sqx::findings::{self, Finding, Scope, Thresholds};
use ql_sqx::sidecar::{FindingEntry, Request, RequestSource, Review, Sidecar};

use super::catalog;

/// How finished recordings are looked through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewSettings {
    /// From when on something is noted.
    pub thresholds: Thresholds,
    /// Whether the warmup is looked at too.
    pub scope: Scope,
    /// Whether a suspicious finding asks to keep the recording.
    pub auto_request: bool,
}

/// Whether a recording is looked through: one with a match always, others only with the warmup.
fn wanted(sidecar: &Sidecar, scope: Scope) -> bool {
    sidecar.match_played || scope == Scope::MatchAndWarmup
}

/// The request to keep a recording with suspicious findings, naming the players and what was
/// measured.
fn auto_request(findings: &[Finding], time: u64) -> Option<Request> {
    let reasons: Vec<String> = findings
        .iter()
        .filter(|finding| finding.kind.is_suspicion())
        .map(|finding| {
            format!(
                "{}: {}",
                finding.stay.name.as_deref().unwrap_or_default(),
                finding.kind
            )
        })
        .collect();
    (!reasons.is_empty()).then(|| Request {
        requested_by: None,
        reason: reasons.join("; "),
        time,
        source: RequestSource::Auto,
    })
}

/// Notes the review in the sidecar; returns the request that was added.
fn note(
    sidecar: &mut Sidecar,
    findings: &[Finding],
    settings: &ReviewSettings,
    time: u64,
) -> Option<Request> {
    sidecar.review = Some(Review::new(&settings.thresholds, settings.scope));
    sidecar.findings = findings.iter().map(FindingEntry::from).collect();
    let request = auto_request(findings, time).filter(|_| settings.auto_request)?;
    sidecar.add_request(request.clone());
    Some(request)
}

/// Looks through the recording at `path` and notes what it found. Failures are logged, as nobody
/// waits for the review.
pub(super) fn review(path: &Path, settings: &ReviewSettings, time: u64) {
    let wanted = match ql_sqx::sidecar::read(path) {
        Ok(Some(sidecar)) => wanted(&sidecar, settings.scope),
        Ok(None) => settings.scope == Scope::MatchAndWarmup,
        Err(error) => {
            log::error!(target: "shinqlx", func = "demo"; "Could not review {}: {error}", path.display());
            return;
        }
    };
    if !wanted {
        return;
    }
    let found = File::open(path)
        .map_err(Into::into)
        .and_then(|file| ArchiveReader::new(BufReader::new(file)))
        .and_then(|reader| findings::find(reader, &settings.thresholds, settings.scope));
    let found = match found {
        Ok(found) => found,
        Err(error) => {
            log::error!(target: "shinqlx", func = "demo"; "Could not review {}: {error}", path.display());
            return;
        }
    };
    let mut request = None;
    let noted = catalog::catalog().change_finished(path, |sidecar| {
        request = note(sidecar, &found, settings, time);
    });
    if let Err(error) = noted {
        log::error!(target: "shinqlx", func = "demo"; "Could not note the review of {}: {error}", path.display());
        return;
    }
    let kinds: Vec<String> = found
        .iter()
        .map(|finding| {
            format!(
                "{} {}",
                finding.kind.name(),
                finding.stay.name.as_deref().unwrap_or_default()
            )
        })
        .collect();
    log::info!(
        target: "shinqlx",
        func = "demo";
        "Reviewed {}: {} findings{}{}",
        path.display(), found.len(), if kinds.is_empty() { "" } else { ": " }, kinds.join(", ")
    );
    if let Some(request) = request {
        log::warn!(
            target: "shinqlx",
            func = "demo";
            "Asked to keep {} for the admins: {}",
            path.display(), request.reason
        );
    }
}

#[cfg(test)]
mod review_tests {
    use core::time::Duration;

    use pretty_assertions::assert_eq;
    use ql_sqx::Stay;
    use ql_sqx::findings::FindingKind;
    use rstest::rstest;

    use super::*;

    fn finding(kind: FindingKind) -> Finding {
        Finding {
            stay: Stay {
                client: 2,
                number: 1,
                name: Some("Red".into()),
                steam_id: Some(76_561_198_000_000_001),
            },
            kind,
            moments: vec![Duration::from_secs(61)],
        }
    }

    fn suspicious() -> Finding {
        finding(FindingKind::RailFirstCommand { first: 7, hits: 9 })
    }

    fn event() -> Finding {
        finding(FindingKind::Afk {
            longest: Duration::from_secs(16),
        })
    }

    fn settings(auto_request: bool) -> ReviewSettings {
        ReviewSettings {
            thresholds: Thresholds::default(),
            scope: Scope::Match,
            auto_request,
        }
    }

    #[rstest]
    #[case::match_played(true, Scope::Match, true)]
    #[case::only_warmup(false, Scope::Match, false)]
    #[case::warmup_asked_for(false, Scope::MatchAndWarmup, true)]
    fn recordings_with_a_match_are_reviewed(
        #[case] match_played: bool,
        #[case] scope: Scope,
        #[case] reviewed: bool,
    ) {
        let sidecar = Sidecar {
            match_played,
            ..Sidecar::default()
        };

        assert_eq!(wanted(&sidecar, scope), reviewed);
    }

    #[test]
    fn findings_and_thresholds_are_noted() {
        let mut sidecar = Sidecar::default();

        let request = note(&mut sidecar, &[event()], &settings(true), 9);

        assert_eq!(request, None);
        assert_eq!(
            sidecar.review,
            Some(Review::new(&Thresholds::default(), Scope::Match))
        );
        assert_eq!(sidecar.findings, [FindingEntry::from(&event())]);
        assert!(sidecar.requests.is_empty());
    }

    #[test]
    fn a_suspicious_finding_asks_to_keep_the_recording() {
        let mut sidecar = Sidecar::default();

        let request = note(&mut sidecar, &[event(), suspicious()], &settings(true), 9);

        let expected = Request {
            requested_by: None,
            reason: "Red: 7 of 9 railgun hits in the first command on the target".into(),
            time: 9,
            source: RequestSource::Auto,
        };
        assert_eq!(request.as_ref(), Some(&expected));
        assert_eq!(sidecar.requests, [expected]);
    }

    #[test]
    fn without_auto_requests_a_suspicious_finding_is_only_noted() {
        let mut sidecar = Sidecar::default();

        let request = note(&mut sidecar, &[suspicious()], &settings(false), 9);

        assert_eq!(request, None);
        assert!(sidecar.requests.is_empty());
        assert_eq!(sidecar.findings.len(), 1);
    }

    #[test]
    fn a_request_of_a_player_stays_next_to_the_one_of_the_review() {
        let player = Request {
            requested_by: None,
            reason: "plugin".into(),
            time: 1,
            source: RequestSource::Manual,
        };
        let mut sidecar = Sidecar {
            requests: vec![player.clone()],
            ..Sidecar::default()
        };

        note(&mut sidecar, &[suspicious()], &settings(true), 9);
        note(&mut sidecar, &[suspicious()], &settings(true), 10);

        assert_eq!(sidecar.requests.len(), 2);
        assert_eq!(sidecar.requests[0], player);
        assert_eq!(sidecar.requests[1].time, 10);
    }

    fn recording_named(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "shinqlx-review-{}-{name}.dm_sqx",
            std::process::id()
        ))
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_recording_without_sidecar_is_skipped_unless_the_warmup_is_looked_at() {
        let path = recording_named("no-sidecar");

        review(&path, &settings(true), 1);

        assert!(ql_sqx::sidecar::read(&path).expect("readable").is_none());
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_recording_that_cannot_be_opened_is_only_logged() {
        let path = recording_named("missing");
        let settings = ReviewSettings {
            scope: Scope::MatchAndWarmup,
            ..settings(true)
        };

        review(&path, &settings, 1);

        assert!(ql_sqx::sidecar::read(&path).expect("readable").is_none());
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_broken_sidecar_is_left_alone_and_only_logged() {
        let path = recording_named("broken-sidecar");
        let sidecar_path = ql_sqx::sidecar::path_of(&path);
        std::fs::write(&sidecar_path, b"{ not json").expect("writable");

        review(&path, &settings(true), 1);

        let content = std::fs::read(&sidecar_path).expect("still there");
        std::fs::remove_file(&sidecar_path).expect("removable");
        assert_eq!(content, b"{ not json");
    }
}
