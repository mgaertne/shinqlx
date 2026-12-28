//! The recorder of the matches for the plugins in Rust: the catalog of the recordings behind the
//! port of the domain.

use std::time::{SystemTime, UNIX_EPOCH};

use ql_sqx::sidecar::{Request, RequestSource};

use super::catalog::{RecorderState as CatalogState, RecordingInfo, catalog};
use crate::domain::demo_recorder::{
    DemoRecorder, RecorderFailure, RecorderState, RecorderStatus, RecordingSummary, RequestSummary,
};

/// The adapter that reads the catalog of the server.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CatalogRecorder;

fn state(state: CatalogState) -> RecorderState {
    match state {
        CatalogState::Disabled => RecorderState::Disabled,
        CatalogState::Waiting => RecorderState::Waiting,
        CatalogState::Recording => RecorderState::Recording,
        CatalogState::DiskFull => RecorderState::DiskFull,
    }
}

fn summary(recording: &RecordingInfo) -> RecordingSummary {
    let sidecar = &recording.sidecar;
    RecordingSummary {
        name: recording.name.clone(),
        size: recording.size,
        match_played: sidecar.match_played,
        players: sidecar.players.len(),
        requests: sidecar
            .requests
            .iter()
            .map(|request| RequestSummary {
                reason: request.reason.clone(),
                automatic: request.source == RequestSource::Auto,
            })
            .collect(),
    }
}

impl DemoRecorder for CatalogRecorder {
    fn status(&self) -> RecorderStatus {
        let (recorder_state, current) = catalog().status();
        RecorderStatus {
            state: state(recorder_state),
            current: current.as_ref().map(summary),
        }
    }

    fn recordings(&self) -> Result<Vec<RecordingSummary>, RecorderFailure> {
        let recordings = catalog().recordings().map_err(|_| RecorderFailure)?;
        Ok(recordings.iter().map(summary).collect())
    }

    fn request(
        &self,
        requested_by: Option<u64>,
        reason: &str,
    ) -> Result<Option<RecordingSummary>, RecorderFailure> {
        let request = Request {
            requested_by,
            reason: reason.into(),
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            source: RequestSource::Manual,
        };
        let recording = catalog()
            .request(None, &request)
            .map_err(|_| RecorderFailure)?;
        Ok(recording.as_ref().map(summary))
    }
}

#[cfg(test)]
mod recorder_tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;
    use ql_sqx::sidecar::{PlayerEntry, Request, RequestSource, Sidecar};

    use super::{CatalogState, RecorderState, RecordingInfo, RequestSummary, state, summary};

    fn player(client_id: u8) -> PlayerEntry {
        PlayerEntry {
            steam_id: u64::from(client_id),
            name: format!("player{client_id}"),
            client_id,
        }
    }

    #[test]
    fn the_states_of_the_catalog_are_those_of_the_port() {
        assert_eq!(state(CatalogState::Disabled), RecorderState::Disabled);
        assert_eq!(state(CatalogState::Waiting), RecorderState::Waiting);
        assert_eq!(state(CatalogState::Recording), RecorderState::Recording);
        assert_eq!(state(CatalogState::DiskFull), RecorderState::DiskFull);
    }

    #[test]
    fn a_recording_is_summed_up_with_its_requests() {
        let request = |reason: &str, source| Request {
            requested_by: None,
            reason: reason.to_owned(),
            time: 1,
            source,
        };
        let sidecar = Sidecar {
            match_played: true,
            players: vec![player(1), player(2)],
            requests: vec![
                request("afk", RequestSource::Auto),
                request("nice", RequestSource::Manual),
            ],
            ..Sidecar::default()
        };
        let recording = RecordingInfo {
            name: "20260101_100000_aerowalk".to_owned(),
            path: PathBuf::from("/nowhere/20260101_100000_aerowalk.dm_sqx"),
            size: 4096,
            sidecar,
        };

        let summary = summary(&recording);

        assert_eq!(summary.name, "20260101_100000_aerowalk");
        assert_eq!(summary.size, 4096);
        assert!(summary.match_played);
        assert_eq!(summary.players, 2);
        assert_eq!(
            summary.requests,
            [
                RequestSummary {
                    reason: "afk".to_owned(),
                    automatic: true
                },
                RequestSummary {
                    reason: "nice".to_owned(),
                    automatic: false
                },
            ]
        );
    }
}
