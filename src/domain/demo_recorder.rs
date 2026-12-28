//! Port for the recorder of the matches, as the plugins in Rust see it.

use core::fmt;

/// What the recorder is doing.
#[cfg_attr(
    not(feature = "demo-recording"),
    allow(
        dead_code,
        reason = "only the recorder of the server constructs the states"
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecorderState {
    /// The server cannot record, because it was built without the feature.
    #[cfg_attr(
        feature = "demo-recording",
        allow(dead_code, reason = "only a build without the feature records nothing")
    )]
    Unavailable,
    /// Recording is switched off with the cvar `qlx_demoRecord`.
    Disabled,
    /// The recorder waits for something to record.
    Waiting,
    /// A recording runs.
    Recording,
    /// The recording is paused because the disk is full.
    DiskFull,
}

/// A request to keep a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestSummary {
    pub(crate) reason: String,
    /// Whether the review of the server asked, not a player or a plugin.
    pub(crate) automatic: bool,
}

/// What the plugins in Rust need to know about a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordingSummary {
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) match_played: bool,
    pub(crate) players: usize,
    pub(crate) requests: Vec<RequestSummary>,
}

/// The state of the recorder and the recording that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecorderStatus {
    pub(crate) state: RecorderState,
    pub(crate) current: Option<RecordingSummary>,
}

/// The recordings could not be read or the request could not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) struct RecorderFailure;

impl fmt::Display for RecorderFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the recordings could not be accessed")
    }
}

impl core::error::Error for RecorderFailure {}

/// The recorder of the matches (`.dm_sqx`).
pub(crate) trait DemoRecorder: Send + Sync {
    fn status(&self) -> RecorderStatus;

    /// All recordings, the oldest first, the running one included.
    fn recordings(&self) -> Result<Vec<RecordingSummary>, RecorderFailure>;

    /// Asks to keep the running recording, or the last one if none runs. `None` if there is
    /// nothing to keep.
    fn request(
        &self,
        requested_by: Option<u64>,
        reason: &str,
    ) -> Result<Option<RecordingSummary>, RecorderFailure>;
}

/// The recorder of a server that was built without the feature: nothing is recorded.
#[cfg_attr(
    feature = "demo-recording",
    allow(dead_code, reason = "only a build without the feature records nothing")
)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UnavailableRecorder;

impl DemoRecorder for UnavailableRecorder {
    fn status(&self) -> RecorderStatus {
        RecorderStatus {
            state: RecorderState::Unavailable,
            current: None,
        }
    }

    fn recordings(&self) -> Result<Vec<RecordingSummary>, RecorderFailure> {
        Ok(Vec::new())
    }

    fn request(
        &self,
        _requested_by: Option<u64>,
        _reason: &str,
    ) -> Result<Option<RecordingSummary>, RecorderFailure> {
        Ok(None)
    }
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{
        DemoRecorder, RecorderFailure, RecorderState, RecorderStatus, RecordingSummary,
        RequestSummary,
    };

    #[derive(Debug, Default)]
    struct State {
        state: Option<RecorderState>,
        recordings: Vec<RecordingSummary>,
        running: Option<usize>,
        requests: Vec<(Option<u64>, String)>,
        broken: bool,
    }

    /// A recorder in memory, so tests need no files. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryDemoRecorder {
        state: Arc<Mutex<State>>,
    }

    impl MemoryDemoRecorder {
        /// A recorder in the state, with the recordings, the oldest first.
        pub(crate) fn new(state: RecorderState, recordings: &[RecordingSummary]) -> Self {
            Self {
                state: Arc::new(Mutex::new(State {
                    state: Some(state),
                    recordings: recordings.to_vec(),
                    ..State::default()
                })),
            }
        }

        /// The recording with the index runs.
        pub(crate) fn running(self, index: usize) -> Self {
            self.state.lock().running = Some(index);
            self
        }

        /// The recordings cannot be accessed any more.
        pub(crate) fn broken(self) -> Self {
            self.state.lock().broken = true;
            self
        }

        /// The requests that were made, with the requester and the reason.
        pub(crate) fn requests(&self) -> Vec<(Option<u64>, String)> {
            self.state.lock().requests.clone()
        }
    }

    impl DemoRecorder for MemoryDemoRecorder {
        fn status(&self) -> RecorderStatus {
            let state = self.state.lock();
            RecorderStatus {
                state: state.state.unwrap_or(RecorderState::Unavailable),
                current: state
                    .running
                    .and_then(|index| state.recordings.get(index).cloned()),
            }
        }

        fn recordings(&self) -> Result<Vec<RecordingSummary>, RecorderFailure> {
            let state = self.state.lock();
            if state.broken {
                return Err(RecorderFailure);
            }
            Ok(state.recordings.clone())
        }

        fn request(
            &self,
            requested_by: Option<u64>,
            reason: &str,
        ) -> Result<Option<RecordingSummary>, RecorderFailure> {
            let mut state = self.state.lock();
            if state.broken {
                return Err(RecorderFailure);
            }
            let target = state
                .running
                .or_else(|| state.recordings.len().checked_sub(1));
            let Some(index) = target else {
                return Ok(None);
            };
            state.requests.push((requested_by, reason.to_owned()));
            let request = RequestSummary {
                reason: reason.to_owned(),
                automatic: false,
            };
            let recording = state.recordings.get_mut(index).map(|recording| {
                recording.requests.push(request);
                recording.clone()
            });
            Ok(recording)
        }
    }
}

#[cfg(test)]
mod demo_recorder_tests {
    use pretty_assertions::assert_eq;

    use super::memory::MemoryDemoRecorder;
    use super::{
        DemoRecorder, RecorderFailure, RecorderState, RecorderStatus, RecordingSummary,
        UnavailableRecorder,
    };

    fn recording(name: &str) -> RecordingSummary {
        RecordingSummary {
            name: name.to_owned(),
            size: 1024,
            match_played: true,
            players: 4,
            requests: Vec::new(),
        }
    }

    #[test]
    fn a_server_without_the_feature_records_nothing() {
        assert_eq!(
            UnavailableRecorder.status(),
            RecorderStatus {
                state: RecorderState::Unavailable,
                current: None
            }
        );
        assert_eq!(UnavailableRecorder.recordings(), Ok(Vec::new()));
        assert_eq!(UnavailableRecorder.request(Some(1), "x"), Ok(None));
    }

    #[test]
    fn a_request_keeps_the_running_recording_and_else_the_last_one() {
        let recorder = MemoryDemoRecorder::new(
            RecorderState::Recording,
            &[recording("old"), recording("new")],
        )
        .running(0);

        let kept = recorder.request(Some(7), "nice").expect("readable");
        assert_eq!(kept.map(|kept| kept.name), Some("old".to_owned()));
        assert_eq!(recorder.requests(), [(Some(7), "nice".to_owned())]);
        assert_eq!(
            recorder.recordings().expect("readable")[0].requests.len(),
            1
        );

        let waiting = MemoryDemoRecorder::new(
            RecorderState::Waiting,
            &[recording("old"), recording("new")],
        );
        let kept = waiting.request(None, "").expect("readable");
        assert_eq!(kept.map(|kept| kept.name), Some("new".to_owned()));
    }

    #[test]
    fn nothing_is_kept_without_a_recording() {
        let recorder = MemoryDemoRecorder::new(RecorderState::Waiting, &[]);

        assert_eq!(recorder.request(Some(1), "x"), Ok(None));
        assert_eq!(recorder.requests(), Vec::new());
    }

    #[test]
    fn a_broken_recorder_fails() {
        let recorder = MemoryDemoRecorder::new(RecorderState::Waiting, &[recording("a")]).broken();

        assert_eq!(recorder.recordings(), Err(RecorderFailure));
        assert_eq!(recorder.request(None, ""), Err(RecorderFailure));
        assert_eq!(
            RecorderFailure.to_string(),
            "the recordings could not be accessed"
        );
    }
}
