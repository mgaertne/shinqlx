//! The Python interface to the recordings of the matches (`.dm_sqx`).
//!
//! The names exist in every build; without the cargo feature `demo-recording` nothing is recorded
//! and there is nothing to find. The classes only hold plain Rust data.

use std::path::PathBuf;

use pyo3::types::PyTuple;

use super::{map_info, string_enums::DemoStates};
use crate::python::prelude::*;

/// A player of a recording.
#[pyclass(module = "_shinqlx", name = "DemoPlayer", frozen, eq, get_all)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemoPlayer {
    /// The SteamID, which the engine makes up for a bot.
    steam_id: u64,
    /// The name with its color codes.
    name: String,
    /// The client ID of the player.
    client_id: u8,
}

#[pymethods]
impl DemoPlayer {
    fn __repr__(&self) -> String {
        format!(
            "DemoPlayer(steam_id={}, name={:?}, client_id={})",
            self.steam_id, self.name, self.client_id
        )
    }
}

/// A request to keep a recording.
#[pyclass(module = "_shinqlx", name = "DemoRequest", frozen, eq, get_all)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemoRequest {
    /// The SteamID of the player who asked, if one is named.
    pub(super) requested_by: Option<u64>,
    /// Why the recording was requested.
    pub(super) reason: String,
    /// The time of the request, in seconds since the Unix epoch.
    pub(super) time: u64,
    /// `auto` if the review of the server asked, `manual` for players and plugins.
    pub(super) source: &'static str,
}

impl DemoRequest {
    /// Whether the review of the server asked, not a player or plugin.
    pub(super) fn is_auto(&self) -> bool {
        self.source == "auto"
    }
}

#[pymethods]
impl DemoRequest {
    fn __repr__(&self) -> String {
        format!(
            "DemoRequest(requested_by={}, reason={:?}, time={}, source={:?})",
            map_info::repr_option(self.requested_by.as_ref()),
            self.reason,
            self.time,
            self.source
        )
    }
}

/// A moment the review of a finished recording noted for the admins.
#[pyclass(module = "_shinqlx", name = "DemoFinding", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemoFinding {
    kind: String,
    suspicious: bool,
    steam_id: Option<u64>,
    name: String,
    client_id: u8,
    text: String,
    moments: Vec<u64>,
}

#[pymethods]
impl DemoFinding {
    /// The kind: `afk`, `team_damage`, `connection`, `rail_first_command` or `tracking`.
    #[getter]
    fn kind(&self) -> &str {
        &self.kind
    }

    /// Whether it hints at a broken rule; such a finding asks to keep the recording.
    #[getter]
    fn suspicious(&self) -> bool {
        self.suspicious
    }

    /// The SteamID of the player, `None` if the game told none.
    #[getter]
    fn steam_id(&self) -> Option<u64> {
        self.steam_id
    }

    /// The name of the player without color codes.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// The client ID of the player.
    #[getter]
    fn client_id(&self) -> u8 {
        self.client_id
    }

    /// What was measured, like `no input, longest 16 s`.
    #[getter]
    fn text(&self) -> &str {
        &self.text
    }

    /// The moments to look at, in milliseconds since the begin of the recording.
    #[getter]
    fn moments<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, &self.moments)
    }

    fn __repr__(&self) -> String {
        format!(
            "DemoFinding(kind={:?}, name={:?}, client_id={}, text={:?})",
            self.kind, self.name, self.client_id, self.text
        )
    }
}

/// How a recorded match ended.
#[pyclass(module = "_shinqlx", name = "DemoResult", frozen, eq, get_all)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DemoResult {
    /// Whether the match was aborted.
    aborted: bool,
    /// The score of the red team, only meaningful in team games.
    red_score: i32,
    /// The score of the blue team, only meaningful in team games.
    blue_score: i32,
}

#[pymethods]
impl DemoResult {
    fn __repr__(&self) -> String {
        format!(
            "DemoResult(aborted={}, red_score={}, blue_score={})",
            if self.aborted { "True" } else { "False" },
            self.red_score,
            self.blue_score
        )
    }
}

/// What the game reported about a player of a recorded match.
#[pyclass(module = "_shinqlx", name = "DemoScore", frozen, eq, get_all)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemoScore {
    /// The SteamID, `0` for bots.
    steam_id: u64,
    /// The name of the player.
    name: String,
    /// The team: `free`, `red`, `blue` or `spectator`.
    team: String,
    /// The score of the player.
    score: i32,
}

#[pymethods]
impl DemoScore {
    fn __repr__(&self) -> String {
        format!(
            "DemoScore(steam_id={}, name={:?}, team={:?}, score={})",
            self.steam_id, self.name, self.team, self.score
        )
    }
}

/// A snapshot of a recording of the matches.
#[pyclass(module = "_shinqlx", name = "Recording", frozen, eq)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Recording {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) map: String,
    pub(super) factory: String,
    pub(super) gametype: String,
    pub(super) started: u64,
    pub(super) ended: Option<u64>,
    pub(super) size: u64,
    pub(super) match_played: bool,
    pub(super) players: Vec<DemoPlayer>,
    pub(super) requests: Vec<DemoRequest>,
    pub(super) match_guid: Option<String>,
    pub(super) result: Option<DemoResult>,
    pub(super) scores: Vec<DemoScore>,
    pub(super) reviewed: bool,
    pub(super) findings: Vec<DemoFinding>,
}

#[pymethods]
impl Recording {
    /// The file name without `.dm_sqx`, which identifies the recording.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// The path of the file.
    #[getter]
    fn path(&self) -> &str {
        &self.path
    }

    /// The map of the recording.
    #[getter]
    fn map(&self) -> &str {
        &self.map
    }

    /// The factory of the recording.
    #[getter]
    fn factory(&self) -> &str {
        &self.factory
    }

    /// The short name of the game type, like `ca`.
    #[getter]
    fn gametype(&self) -> &str {
        &self.gametype
    }

    /// The start, in seconds since the Unix epoch.
    #[getter]
    fn started(&self) -> u64 {
        self.started
    }

    /// The end, or `None` while the recording runs and if the server stopped without ending it.
    #[getter]
    fn ended(&self) -> Option<u64> {
        self.ended
    }

    /// The size of the file in bytes.
    #[getter]
    fn size(&self) -> u64 {
        self.size
    }

    /// Whether a match was played during the recording, not only the warmup.
    #[getter]
    fn match_played(&self) -> bool {
        self.match_played
    }

    /// Everyone who was in the game, spectators included.
    #[getter]
    fn players<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        map_info::tuple_of(py, self.players.iter().cloned())
    }

    /// The requests to keep the recording.
    #[getter]
    fn requests<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        map_info::tuple_of(py, self.requests.iter().cloned())
    }

    /// The identifier the stats of the game give the match, `None` without a match.
    #[getter]
    fn match_guid(&self) -> Option<&str> {
        self.match_guid.as_deref()
    }

    /// How the match ended, `None` until the game has reported it.
    #[getter]
    fn result(&self) -> Option<DemoResult> {
        self.result
    }

    /// What the game reported about the players at the end of the match, or when they left it.
    #[getter]
    fn scores<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        map_info::tuple_of(py, self.scores.iter().cloned())
    }

    /// Whether the server looked through the finished recording for moments worth a review.
    #[getter]
    fn reviewed(&self) -> bool {
        self.reviewed
    }

    /// What the review noted, empty without a review.
    #[getter]
    fn findings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        map_info::tuple_of(py, self.findings.iter().cloned())
    }

    fn __repr__(&self) -> String {
        format!(
            "Recording(name={:?}, map={:?}, started={}, ended={}, size={})",
            self.name,
            self.map,
            self.started,
            map_info::repr_option(self.ended.as_ref()),
            self.size
        )
    }
}

/// The state of the recorder of the matches.
#[pyclass(module = "_shinqlx", name = "DemoStatus", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemoStatus {
    pub(super) state: &'static str,
    pub(super) current: Option<Recording>,
}

#[pymethods]
impl DemoStatus {
    /// What the recorder is doing.
    #[getter]
    fn state<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        map_info::enum_member(py, "DemoStates", self.state)
    }

    /// The running recording, if there is one.
    #[getter]
    fn current(&self) -> Option<Recording> {
        self.current.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "DemoStatus(state={:?}, current={})",
            self.state,
            map_info::repr_option(self.current.as_ref().map(|current| &current.name))
        )
    }
}

/// A demo that an export has written.
#[pyclass(module = "_shinqlx", name = "ExportedDemo", frozen, eq, get_all)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportedDemo {
    /// The path of the demo.
    pub(super) path: String,
    /// The player whose view the demo shows.
    player: DemoPlayer,
}

#[pymethods]
impl ExportedDemo {
    fn __repr__(&self) -> String {
        format!(
            "ExportedDemo(path={:?}, player={})",
            self.path,
            self.player.__repr__()
        )
    }
}

/// What the recorder is doing.
#[pyfunction]
#[pyo3(name = "demo_status")]
pub(crate) fn pyshinqlx_demo_status(py: Python<'_>) -> DemoStatus {
    library::status(py)
}

/// All recordings, the oldest first.
pub(super) fn all_recordings(py: Python<'_>) -> PyResult<Vec<Recording>> {
    library::recordings(py)
}

/// All recordings, the oldest first, the running one included.
#[pyfunction]
#[pyo3(name = "recordings")]
pub(crate) fn pyshinqlx_recordings(py: Python<'_>) -> PyResult<Bound<'_, PyTuple>> {
    map_info::tuple_of(py, all_recordings(py)?)
}

/// The recording of a name.
#[pyfunction]
#[pyo3(name = "recording", signature = (name), text_signature = "(name)")]
pub(crate) fn pyshinqlx_recording(py: Python<'_>, name: &str) -> Option<Recording> {
    library::recording(py, name)
}

/// Asks to keep a recording.
#[pyfunction]
#[pyo3(
    name = "request_demo",
    signature = (name = None, *, requested_by = None, reason = ""),
    text_signature = "(name = None, *, requested_by = None, reason = \"\")"
)]
pub(crate) fn pyshinqlx_request_demo(
    py: Python<'_>,
    name: Option<&str>,
    requested_by: Option<u64>,
    reason: &str,
) -> PyResult<Option<Recording>> {
    library::request(py, name, requested_by, reason)
}

/// Writes demos (`.dm_91`) of a recording into a directory, which is created if needed.
#[pyfunction]
#[pyo3(
    name = "export_demo",
    signature = (name, directory, *, steam_ids = None, include_private = true),
    text_signature = "(name, directory, *, steam_ids = None, include_private = True)"
)]
pub(crate) fn pyshinqlx_export_demo<'py>(
    py: Python<'py>,
    name: &str,
    directory: PathBuf,
    steam_ids: Option<&Bound<'py, PyAny>>,
    include_private: bool,
) -> PyResult<Bound<'py, PyTuple>> {
    let steam_ids = steam_ids
        .map(|steam_ids| {
            steam_ids
                .try_iter()?
                .map(|steam_id| steam_id?.extract::<u64>())
                .collect::<PyResult<Vec<_>>>()
        })
        .transpose()?;
    map_info::tuple_of(
        py,
        library::export(py, name, &directory, steam_ids.as_deref(), include_private)?,
    )
}

#[cfg(not(feature = "demo-recording"))]
mod library {
    use std::path::Path;

    use pyo3::exceptions::PyRuntimeError;

    use super::{DemoStates, DemoStatus, ExportedDemo, Recording};
    use crate::python::prelude::*;

    pub(super) fn status(_py: Python<'_>) -> DemoStatus {
        DemoStatus {
            state: DemoStates::Unavailable.as_str(),
            current: None,
        }
    }

    pub(super) fn recordings(_py: Python<'_>) -> PyResult<Vec<Recording>> {
        Ok(Vec::new())
    }

    pub(super) fn recording(_py: Python<'_>, _name: &str) -> Option<Recording> {
        None
    }

    pub(super) fn request(
        _py: Python<'_>,
        _name: Option<&str>,
        _requested_by: Option<u64>,
        _reason: &str,
    ) -> PyResult<Option<Recording>> {
        Ok(None)
    }

    pub(super) fn export(
        _py: Python<'_>,
        _name: &str,
        _directory: &Path,
        _steam_ids: Option<&[u64]>,
        _include_private: bool,
    ) -> PyResult<Vec<ExportedDemo>> {
        Err(PyRuntimeError::new_err(
            "this build of shinqlx cannot record demos",
        ))
    }
}

#[cfg(feature = "demo-recording")]
pub(crate) use library::demo_finished_dispatcher;

#[cfg(feature = "demo-recording")]
mod library {
    use std::{
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };

    use pyo3::{
        exceptions::{PyFileExistsError, PyFileNotFoundError, PyOSError, PyRuntimeError},
        intern,
    };
    use ql_sqx::{
        PrivateMessages,
        sidecar::{FindingEntry, MatchResult, PlayerEntry, PlayerScore, Request, RequestSource},
    };

    use super::{
        DemoFinding, DemoPlayer, DemoRequest, DemoStates, DemoStatus, ExportedDemo, Recording,
    };
    use crate::{
        demo_capture::{
            catalog,
            catalog::{ExportFailure, RecorderState, RecordingInfo, catalog},
        },
        python,
        python::{
            DemoResult, DemoScore, events, events::DemoFinishedDispatcherMethods,
            events_enum::EventName, prelude::*,
        },
    };

    /// Tells the plugins that the file of a recording is written.
    pub(crate) fn demo_finished_dispatcher(recording: &RecordingInfo) {
        if !events::event_wanted(EventName::DemoFinished) || !pyshinqlx_is_initialized() {
            return;
        }
        Python::attach(|py| {
            if let Err(error) = dispatch_finished(py, Recording::from(recording)) {
                python::log_exception(py, &error);
            }
        });
    }

    fn dispatch_finished(py: Python<'_>, recording: Recording) -> PyResult<()> {
        let dispatcher = python::event_dispatcher(
            py,
            intern!(py, EventName::DemoFinished.as_str()),
            "could not get access to demo finished dispatcher",
        )?;
        DemoFinishedDispatcherMethods::dispatch(dispatcher.cast()?, &Bound::new(py, recording)?)?;
        Ok(())
    }

    pub(super) fn status(py: Python<'_>) -> DemoStatus {
        let (state, current) = py.detach(|| catalog().status());
        let state = match state {
            RecorderState::Disabled => DemoStates::Disabled,
            RecorderState::Waiting => DemoStates::Waiting,
            RecorderState::Recording => DemoStates::Recording,
            RecorderState::DiskFull => DemoStates::DiskFull,
        };
        DemoStatus {
            state: state.as_str(),
            current: current.as_ref().map(Recording::from),
        }
    }

    pub(super) fn recordings(py: Python<'_>) -> PyResult<Vec<Recording>> {
        let recordings = py
            .detach(|| catalog().recordings().map_err(|error| error.to_string()))
            .map_err(PyOSError::new_err)?;
        Ok(recordings.iter().map(Recording::from).collect())
    }

    pub(super) fn recording(py: Python<'_>, name: &str) -> Option<Recording> {
        py.detach(|| catalog().find(name))
            .as_ref()
            .map(Recording::from)
    }

    pub(super) fn request(
        py: Python<'_>,
        name: Option<&str>,
        requested_by: Option<u64>,
        reason: &str,
    ) -> PyResult<Option<Recording>> {
        let request = Request {
            requested_by,
            reason: reason.into(),
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            source: RequestSource::Manual,
        };
        let recording = py
            .detach(|| {
                catalog()
                    .request(name, &request)
                    .map_err(|error| error.to_string())
            })
            .map_err(PyOSError::new_err)?;
        Ok(recording.as_ref().map(Recording::from))
    }

    pub(super) fn export(
        py: Python<'_>,
        name: &str,
        directory: &Path,
        steam_ids: Option<&[u64]>,
        include_private: bool,
    ) -> PyResult<Vec<ExportedDemo>> {
        if catalog::is_game_thread() {
            return Err(PyRuntimeError::new_err(
                "export_demo takes too long for the game thread, call it from a function \
                 decorated with @shinqlx.thread",
            ));
        }
        let private_messages = if include_private {
            PrivateMessages::Include
        } else {
            PrivateMessages::Omit
        };
        let demos = py
            .detach(|| {
                let recording = catalog().find(name)?;
                let demos = catalog::export(&recording, directory, private_messages, steam_ids);
                Some(demos.map_err(|failure| (exception_for(&failure), failure.to_string())))
            })
            .ok_or_else(|| PyFileNotFoundError::new_err(format!("no recording {name:?}")))?
            .map_err(|(exception, message)| exception(message))?;
        Ok(demos
            .into_iter()
            .map(|(path, player)| ExportedDemo {
                path: path.to_string_lossy().into_owned(),
                player: DemoPlayer::from(&player),
            })
            .collect())
    }

    fn exception_for(failure: &ExportFailure) -> fn(String) -> PyErr {
        match failure {
            ExportFailure::Exists(_) => PyFileExistsError::new_err,
            ExportFailure::Directory(..) | ExportFailure::Cleanup(..) => PyOSError::new_err,
            ExportFailure::Demo(_) => PyRuntimeError::new_err,
        }
    }

    impl From<&PlayerEntry> for DemoPlayer {
        fn from(player: &PlayerEntry) -> Self {
            Self {
                steam_id: player.steam_id,
                name: player.name.clone(),
                client_id: player.client_id,
            }
        }
    }

    impl From<&Request> for DemoRequest {
        fn from(request: &Request) -> Self {
            Self {
                requested_by: request.requested_by,
                reason: request.reason.clone(),
                time: request.time,
                source: match request.source {
                    RequestSource::Auto => "auto",
                    RequestSource::Manual => "manual",
                },
            }
        }
    }

    impl From<&FindingEntry> for DemoFinding {
        fn from(finding: &FindingEntry) -> Self {
            Self {
                kind: finding.kind.clone(),
                suspicious: finding.suspicious,
                steam_id: finding.steam_id,
                name: finding.name.clone(),
                client_id: finding.client_id,
                text: finding.text.clone(),
                moments: finding.moments.clone(),
            }
        }
    }

    impl From<MatchResult> for DemoResult {
        fn from(result: MatchResult) -> Self {
            Self {
                aborted: result.aborted,
                red_score: result.red_score,
                blue_score: result.blue_score,
            }
        }
    }

    impl From<&PlayerScore> for DemoScore {
        fn from(score: &PlayerScore) -> Self {
            Self {
                steam_id: score.steam_id,
                name: score.name.clone(),
                team: score.team.clone(),
                score: score.score,
            }
        }
    }

    impl From<&RecordingInfo> for Recording {
        fn from(recording: &RecordingInfo) -> Self {
            let sidecar = &recording.sidecar;
            Self {
                name: recording.name.clone(),
                path: recording.path.to_string_lossy().into_owned(),
                map: sidecar.map.clone(),
                factory: sidecar.factory.clone(),
                gametype: sidecar.gametype.clone(),
                started: sidecar.started,
                ended: sidecar.ended,
                size: recording.size,
                match_played: sidecar.match_played,
                players: sidecar.players.iter().map(DemoPlayer::from).collect(),
                requests: sidecar.requests.iter().map(DemoRequest::from).collect(),
                match_guid: sidecar.match_guid.clone(),
                result: sidecar.result.map(DemoResult::from),
                scores: sidecar.scores.iter().map(DemoScore::from).collect(),
                reviewed: sidecar.review.is_some(),
                findings: sidecar.findings.iter().map(DemoFinding::from).collect(),
            }
        }
    }
}

#[cfg(test)]
mod demos_tests {
    use pyo3::{ffi::c_str, types::PyDict};
    use rstest::rstest;

    use super::*;
    use crate::{python::pyshinqlx_setup_fixture::pyshinqlx_setup, test_prelude::*};

    fn run(py: Python<'_>, code: &core::ffi::CStr, directory: &str) {
        let globals = PyDict::new(py);
        globals
            .set_item("shinqlx", py.import("shinqlx").expect("importable"))
            .expect("set");
        globals.set_item("directory", directory).expect("set");
        py.run(code, Some(&globals), None).expect("passes");
    }

    #[cfg(not(feature = "demo-recording"))]
    #[rstest]
    #[cfg_attr(
        miri,
        ignore = "calls into the Python interpreter, which Miri cannot do"
    )]
    #[serial]
    fn without_the_feature_there_is_nothing(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            run(
                py,
                c_str!(
                    r#"
assert shinqlx.demo_status().state == shinqlx.DemoStates.UNAVAILABLE
assert shinqlx.demo_status().current is None
assert shinqlx.recordings() == ()
assert shinqlx.recording("20260101_100000_aerowalk") is None
assert shinqlx.request_demo(requested_by=1, reason="check") is None
try:
    shinqlx.export_demo("20260101_100000_aerowalk", directory)
except RuntimeError:
    pass
else:
    raise AssertionError("exported")
"#
                ),
                "/nowhere",
            );
        });
    }

    #[cfg(feature = "demo-recording")]
    #[rstest]
    #[cfg_attr(
        miri,
        ignore = "calls into the Python interpreter, which Miri cannot do"
    )]
    #[serial]
    fn hooked_plugins_hear_of_finished_recordings(_pyshinqlx_setup: ()) {
        use ql_sqx::sidecar::Sidecar;

        use crate::{
            demo_capture::catalog::RecordingInfo,
            python::{
                EVENT_DISPATCHERS,
                commands::CommandPriorities,
                events::{
                    DemoFinishedDispatcher, EventDispatcher, EventDispatcherManager,
                    EventDispatcherManagerMethods, EventDispatcherMethods,
                },
            },
        };

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let manager =
                Bound::new(py, EventDispatcherManager::default()).expect("a dispatcher manager");
            manager
                .add_dispatcher(&py.get_type::<DemoFinishedDispatcher>())
                .expect("added");
            EVENT_DISPATCHERS.store(Some(manager.clone().unbind().into()));
            let globals = PyDict::new(py);
            py.run(
                c"received = []\ndef handler(recording):\n    received.append(recording.name)",
                Some(&globals),
                None,
            )
            .expect("defined");
            let handler = globals.get_item("handler").expect("readable");
            manager
                .get_item("demo_finished")
                .expect("registered")
                .cast::<EventDispatcher>()
                .expect("a dispatcher")
                .add_hook(
                    "test_plugin",
                    &handler.expect("a function"),
                    CommandPriorities::PRI_NORMAL as i32,
                )
                .expect("hooked");

            let _initialized = python_initialized(true);
            library::demo_finished_dispatcher(&RecordingInfo {
                name: "finished".into(),
                path: "/nowhere/finished.dm_sqx".into(),
                size: 1,
                sidecar: Sidecar::default(),
            });

            py.run(c"assert received == [\"finished\"]", Some(&globals), None)
                .expect("received");
        });
    }

    #[cfg(feature = "demo-recording")]
    #[rstest]
    #[cfg_attr(
        miri,
        ignore = "calls into the Python interpreter, which Miri cannot do"
    )]
    #[serial]
    fn the_running_recording_and_its_people_are_described(_pyshinqlx_setup: ()) {
        use ql_sqx::{
            findings::{Scope, Thresholds},
            sidecar::{
                FindingEntry, MatchResult, PlayerEntry, PlayerScore, Request, RequestSource,
                Review, Sidecar,
            },
        };

        use crate::demo_capture::catalog::{Recording, Space, catalog};

        let directory = tempfile::tempdir().expect("a directory");
        let path = directory.path().join("20260101_100000_aerowalk.dm_sqx");
        std::fs::write(&path, b"abc").expect("written");
        let sidecar = Sidecar {
            map: "aerowalk".into(),
            factory: "duel".into(),
            gametype: "duel".into(),
            started: 100,
            match_played: true,
            match_guid: Some("guid-1".into()),
            result: Some(MatchResult {
                aborted: false,
                red_score: 3,
                blue_score: 5,
            }),
            scores: vec![PlayerScore {
                steam_id: 5,
                name: "Someone".into(),
                team: "red".into(),
                score: 12,
            }],
            players: vec![PlayerEntry {
                steam_id: 5,
                name: "Someone".into(),
                client_id: 2,
            }],
            requests: vec![Request {
                requested_by: None,
                reason: "check".into(),
                time: 7,
                source: RequestSource::Manual,
            }],
            review: Some(Review::new(&Thresholds::default(), Scope::Match)),
            findings: vec![FindingEntry {
                kind: "afk".into(),
                suspicious: false,
                steam_id: Some(5),
                name: "Someone".into(),
                client_id: 2,
                text: "no input, longest 16 s".into(),
                moments: vec![61_000, 90_500],
            }],
            ..Sidecar::default()
        };
        catalog().configure(directory.path(), Recording::Enabled, Space::Available);
        catalog().begin(path, sidecar).expect("described");

        Python::attach(|py| {
            run(
                py,
                c_str!(
                    r#"
status = shinqlx.demo_status()
recording = status.current
assert status.state == shinqlx.DemoStates.RECORDING
assert (recording.factory, recording.started, recording.size) == ("duel", 100, 3)
assert recording.match_played and recording.path.endswith("aerowalk.dm_sqx")
((player,), (request,)) = (recording.players, recording.requests)
assert repr(player) == 'DemoPlayer(steam_id=5, name="Someone", client_id=2)'
assert repr(request) == 'DemoRequest(requested_by=None, reason="check", time=7, source="manual")'
assert recording.reviewed
(finding,) = recording.findings
assert (finding.kind, finding.suspicious, finding.steam_id, finding.moments) == ("afk", False, 5, (61000, 90500))
assert (finding.name, finding.client_id, finding.text) == ("Someone", 2, "no input, longest 16 s")
assert repr(finding) == 'DemoFinding(kind="afk", name="Someone", client_id=2, text="no input, longest 16 s")'
assert (recording.name, recording.gametype, recording.match_guid) == ("20260101_100000_aerowalk", "duel", "guid-1")
assert (recording.map, recording.ended, recording.size) == ("aerowalk", None, 3)
assert repr(recording.result) == "DemoResult(aborted=False, red_score=3, blue_score=5)"
(score,) = recording.scores
assert (score.steam_id, score.name, score.team, score.score) == (5, "Someone", "red", 12)
assert repr(score) == 'DemoScore(steam_id=5, name="Someone", team="red", score=12)'
assert repr(recording) == 'Recording(name="20260101_100000_aerowalk", map="aerowalk", started=100, ended=None, size=3)'
assert repr(status) == 'DemoStatus(state="recording", current="20260101_100000_aerowalk")', repr(status)
"#
                ),
                "",
            );
        });
        catalog().end(200).expect("ended");
    }

    #[cfg(feature = "demo-recording")]
    #[rstest]
    #[cfg_attr(
        miri,
        ignore = "calls into the Python interpreter, which Miri cannot do"
    )]
    #[serial]
    fn the_state_of_the_recorder_and_unusable_folders_are_reported(_pyshinqlx_setup: ()) {
        use crate::demo_capture::catalog::catalog;

        let file = tempfile::NamedTempFile::new().expect("a file");
        let blocked = file.path().to_str().expect("utf-8");

        Python::attach(|py| {
            for (enabled, has_room, code) in [
                (
                    false,
                    true,
                    c"assert shinqlx.demo_status().state == shinqlx.DemoStates.DISABLED",
                ),
                (
                    true,
                    false,
                    c"assert shinqlx.demo_status().state == shinqlx.DemoStates.DISK_FULL",
                ),
            ] {
                catalog().configure(file.path(), enabled.into(), has_room.into());
                run(py, code, blocked);
            }
            run(
                py,
                c_str!(
                    r#"
for failing in (shinqlx.recordings, lambda: shinqlx.request_demo()):
    try:
        failing()
    except OSError:
        pass
    else:
        raise AssertionError("listed")
"#
                ),
                blocked,
            );
        });
    }

    #[cfg(feature = "demo-recording")]
    #[rstest]
    #[cfg_attr(
        miri,
        ignore = "calls into the Python interpreter, which Miri cannot do"
    )]
    #[serial]
    fn recordings_are_listed_requested_and_exported(_pyshinqlx_setup: ()) {
        use ql_sqx::{ArchiveWriter, Event, Frame, PlayerState};

        use crate::demo_capture::catalog::{Recording, Space, catalog};

        let directory = tempfile::tempdir().expect("a directory");
        let file = std::fs::File::create(directory.path().join("20260101_100000_aerowalk.dm_sqx"))
            .expect("created");
        let mut writer = ArchiveWriter::start(file, &[], &[]).expect("started");
        writer
            .event(&Event::Frame(Frame {
                server_time: 25,
                entities: Vec::new(),
                players: vec![(0, PlayerState::default())],
            }))
            .expect("written");
        writer.finish().expect("finished");
        catalog().configure(directory.path(), Recording::Enabled, Space::Available);

        Python::attach(|py| {
            run(
                py,
                c_str!(
                    r#"
name = "20260101_100000_aerowalk"
assert shinqlx.demo_status().state == shinqlx.DemoStates.WAITING
(recording,) = shinqlx.recordings()
assert recording == shinqlx.recording(name)
assert (recording.name, recording.map, recording.ended) == (name, "aerowalk", None)
assert recording.players == () and recording.requests == ()
assert not recording.reviewed and recording.findings == ()
assert shinqlx.recording("unknown") is None
try:
    shinqlx.export_demo(name, recording.path)
except OSError:
    pass
else:
    raise AssertionError("exported into a file")

requested = shinqlx.request_demo(name, requested_by=7, reason="check")
((request,),) = (requested.requests,)
assert (request.requested_by, request.reason, request.source) == (7, "check", "manual")
assert shinqlx.request_demo("unknown") is None

(demo,) = shinqlx.export_demo(name, directory + "/demos", include_private=False)
assert demo.path.endswith("_client00.dm_91") and demo.player.client_id == 0
assert repr(demo).startswith("ExportedDemo(path=") and "player=DemoPlayer(" in repr(demo)
assert shinqlx.export_demo(name, directory + "/other", steam_ids={5}) == ()
for failing, error in (
    (lambda: shinqlx.export_demo(name, directory + "/demos"), FileExistsError),
    (lambda: shinqlx.export_demo("unknown", directory), FileNotFoundError),
    (lambda: shinqlx.export_demo(name, directory, steam_ids=["x"]), TypeError),
):
    try:
        failing()
    except error:
        pass
    else:
        raise AssertionError(error)
"#
                ),
                directory.path().to_str().expect("utf-8"),
            );
        });
    }
}
