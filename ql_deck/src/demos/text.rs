//! How values of recordings are written for the user.

use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use chrono::{DateTime, Local, TimeZone};
use ql_sqx::sidecar::{PlayerEntry, Request, RequestSource, Sidecar};

/// A time in seconds since the Unix epoch, in the time zone of the user.
pub(crate) fn local_time(seconds: u64) -> String {
    time_in(&Local, seconds)
}

fn time_in<Zone>(zone: &Zone, seconds: u64) -> String
where
    Zone: TimeZone,
    Zone::Offset: core::fmt::Display,
{
    i64::try_from(seconds)
        .ok()
        .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        .map_or_else(
            || "unknown".to_string(),
            |time| {
                time.with_timezone(zone)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            },
        )
}

/// Minutes and seconds, empty while the recording has no end.
pub(crate) fn length(sidecar: &Sidecar) -> String {
    sidecar
        .ended
        .map(|ended| {
            let seconds = ended.saturating_sub(sidecar.started);
            format!("{}:{:02}", seconds / 60, seconds % 60)
        })
        .unwrap_or_default()
}

/// The size in megabytes.
pub(crate) fn size(bytes: u64) -> String {
    let tenths = bytes.saturating_add(50_000) / 100_000;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// Whether someone asked for the recording, `auto` if only the review of the server did, with the
/// reasons that were given.
pub(crate) fn requested(requests: &[Request]) -> String {
    if requests.is_empty() {
        return String::new();
    }
    let answer = if requests
        .iter()
        .all(|request| request.source == RequestSource::Auto)
    {
        "auto"
    } else {
        "yes"
    };
    let reasons: Vec<_> = requests
        .iter()
        .map(|request| request.reason.as_str())
        .filter(|reason| !reason.is_empty())
        .collect();
    if reasons.is_empty() {
        answer.into()
    } else {
        format!("{answer}: {}", reasons.join("; "))
    }
}

/// Who asked when, and why.
pub(crate) fn request(request: &Request, players: &[PlayerEntry]) -> String {
    let who = request.requested_by.map_or_else(
        || match request.source {
            RequestSource::Auto => "the review of the server".to_string(),
            RequestSource::Manual => "not by a player".to_string(),
        },
        |steam_id| {
            players
                .iter()
                .find(|player| player.steam_id == steam_id)
                .map_or_else(
                    || format!("SteamID {steam_id}"),
                    |player| ql_sqx::without_colors(&player.name),
                )
        },
    );
    let reason = if request.reason.is_empty() {
        "no reason given"
    } else {
        &request.reason
    };
    format!("{}, {who}: {reason}", local_time(request.time))
}

#[cfg(test)]
mod text_tests {
    use chrono::Utc;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn asked(requested_by: Option<u64>, reason: &str) -> Request {
        Request {
            requested_by,
            reason: reason.into(),
            time: 0,
            source: RequestSource::Manual,
        }
    }

    fn reviewed(reason: &str) -> Request {
        Request {
            source: RequestSource::Auto,
            ..asked(None, reason)
        }
    }

    #[rstest]
    #[case::known(1_767_297_600, "2026-01-01 20:00")]
    #[case::impossible(u64::MAX, "unknown")]
    fn times_are_written_for_a_time_zone(#[case] seconds: u64, #[case] written: &str) {
        assert_eq!(time_in(&Utc, seconds), written);
    }

    #[rstest]
    #[case::running(None, "")]
    #[case::ended(Some(1_972), "31:12")]
    #[case::clock_went_back(Some(1), "0:00")]
    fn the_length_reaches_to_the_end(#[case] ended: Option<u64>, #[case] written: &str) {
        let sidecar = Sidecar {
            started: 100,
            ended,
            ..Sidecar::default()
        };

        assert_eq!(length(&sidecar), written);
    }

    #[rstest]
    #[case(0, "0.0 MB")]
    #[case(1_250_000, "1.3 MB")]
    #[case(175_000_000, "175.0 MB")]
    fn sizes_are_megabytes(#[case] bytes: u64, #[case] written: &str) {
        assert_eq!(size(bytes), written);
    }

    #[rstest]
    #[case::nobody(Vec::new(), "")]
    #[case::without_reason(Vec::from([asked(None, "")]), "yes")]
    #[case::with_reasons(Vec::from([asked(None, "aim"), asked(None, ""), asked(None, "walls")]), "yes: aim; walls")]
    #[case::only_the_review(Vec::from([reviewed("Red: 7 of 9 hits")]), "auto: Red: 7 of 9 hits")]
    #[case::review_and_player(Vec::from([reviewed("hits"), asked(Some(7), "aim")]), "yes: hits; aim")]
    fn the_list_shows_the_reasons(#[case] requests: Vec<Request>, #[case] written: &str) {
        assert_eq!(requested(&requests), written);
    }

    #[rstest]
    #[case::listed(asked(Some(7), "aim"), ", Red: aim")]
    #[case::gone(asked(Some(8), ""), ", SteamID 8: no reason given")]
    #[case::plugin(asked(None, "check"), ", not by a player: check")]
    #[case::review(reviewed("hits"), ", the review of the server: hits")]
    fn a_request_names_who_asked(#[case] asked: Request, #[case] ending: &str) {
        let players = [PlayerEntry {
            steam_id: 7,
            name: "^1Red".into(),
            client_id: 0,
        }];

        let written = request(&asked, &players);

        assert!(written.ends_with(ending), "{written}");
    }
}
