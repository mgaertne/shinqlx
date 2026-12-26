use pyo3::intern;
use pyo3::types::{PyCFunction, PyDict, PyString, PyTuple};
use tap::TapFallible;

use super::events_enum::EventName;
use super::handlers::team_name;
use super::{EVENT_DISPATCHERS, defer_next_frame, event_dispatcher, is_false, log_exception};
use crate::domain::player_death::{PlayerDeath, StatsPlayer};
use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};
use crate::python::events::EventDispatcher;
use crate::python::prelude::*;
use crate::python::{PlayerInfo, embed};

fn to_py_json_data<'py>(py: Python<'py>, json_str: &str) -> PyResult<Bound<'py, PyAny>> {
    py.import(intern!(py, "json"))
        .and_then(|json_module| json_module.call_method1(intern!(py, "loads"), (json_str,)))
}

/// Dispatches the event in the next frame, because the stats are received in another thread.
fn dispatch_next_frame<'py, A>(dispatcher: &Bound<'py, PyAny>, args: A) -> PyResult<()>
where
    A: IntoPyObject<'py, Output = Bound<'py, PyTuple>>,
    PyErr: From<A::Error>,
{
    defer_next_frame(
        &dispatcher.getattr(intern!(dispatcher.py(), "dispatch"))?,
        args,
    )
}

/// Whether the dispatcher for the event exists and nobody is listening to it.
fn dispatcher_without_hooks(py: Python<'_>, event: EventName) -> bool {
    EVENT_DISPATCHERS
        .load()
        .as_ref()
        .and_then(|event_dispatchers| event_dispatchers.bind(py).get_item(event.as_str()).ok())
        .and_then(|dispatcher| {
            dispatcher
                .cast::<EventDispatcher>()
                .ok()
                .map(|dispatcher| !dispatcher.has_hooks())
        })
        .unwrap_or(false)
}

fn try_handle_stats(py: Python<'_>, message: &str) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::Stats.as_str()),
        "could not get access to stats dispatcher",
    )
    .and_then(|stats_dispatcher| {
        if !stats_dispatcher.cast::<EventDispatcher>()?.has_hooks() {
            return Ok(());
        }

        dispatch_next_frame(&stats_dispatcher, (to_py_json_data(py, message)?,))
    })
}

fn dispatch_json_event(
    py: Python<'_>,
    event: &Bound<'_, PyString>,
    error_msg: &'static str,
    json: &str,
) -> PyResult<()> {
    let json_data = to_py_json_data(py, json)?;
    event_dispatcher(py, event, error_msg)
        .and_then(|dispatcher| dispatch_next_frame(&dispatcher, (json_data,)))
}

fn try_handle_game_start(py: Python<'_>, start: &GameStart) -> PyResult<()> {
    dispatch_json_event(
        py,
        intern!(py, EventName::GameStart.as_str()),
        "could not get access to game_start dispatcher",
        &start.json,
    )
}

fn try_handle_round_end(py: Python<'_>, round: &RoundEnd) -> PyResult<()> {
    dispatch_json_event(
        py,
        intern!(py, EventName::RoundEnd.as_str()),
        "could not get access to round_end dispatcher",
        &round.json,
    )
}

fn try_handle_game_end(py: Python<'_>, end: &GameEnd) -> PyResult<()> {
    dispatch_json_event(
        py,
        intern!(py, EventName::GameEnd.as_str()),
        "could not get access to game_end dispatcher",
        &end.json,
    )
}

fn player_matching<F>(py: Python<'_>, predicate: F) -> Option<Player>
where
    F: Fn(&PlayerInfo) -> bool,
{
    embed::pyshinqlx_players_info(py)
        .ok()
        .and_then(|players_info| {
            players_info
                .into_iter()
                .flatten()
                .find(|player_info| predicate(player_info))
                .map(Player::from)
        })
}

/// The player the stats name, by the SteamID64 if they have one and by the name otherwise.
fn player_of(py: Python<'_>, player: &StatsPlayer) -> Option<Player> {
    match player.steam_id {
        Some(steam_id) => player_matching(py, |info| info.steam_id == steam_id),
        None => player_matching(py, |info| info.name == player.name),
    }
}

fn try_handle_player_death(py: Python<'_>, death: &PlayerDeath) -> PyResult<()> {
    if dispatcher_without_hooks(py, EventName::Death)
        && dispatcher_without_hooks(py, EventName::Kill)
    {
        return Ok(());
    }

    let Some(victim) = player_of(py, &death.victim) else {
        return Ok(());
    };
    let opt_killer = death
        .killer
        .as_ref()
        .and_then(|killer| player_of(py, killer));

    let json_data = to_py_json_data(py, &death.json)?;
    event_dispatcher(
        py,
        intern!(py, EventName::Death.as_str()),
        "could not get access to death dispatcher",
    )
    .and_then(|death_dispatcher| {
        dispatch_next_frame(
            &death_dispatcher,
            (
                victim.to_owned(),
                opt_killer.to_owned(),
                json_data.to_owned(),
            ),
        )
    })?;

    if opt_killer.is_some() {
        event_dispatcher(
            py,
            intern!(py, EventName::Kill.as_str()),
            "could not get access to kill dispatcher",
        )
        .and_then(|kill_dispatcher| {
            dispatch_next_frame(&kill_dispatcher, (victim, opt_killer, json_data))
        })?;
    }

    Ok(())
}

fn try_handle_team_switch(py: Python<'_>, switch: &TeamSwitch) -> PyResult<()> {
    let Some(player) = player_of(py, &switch.player) else {
        return Ok(());
    };

    let team_switch_dispatcher = event_dispatcher(
        py,
        intern!(py, EventName::TeamSwitch.as_str()),
        "could not get access to team_switch dispatcher",
    )?
    .unbind();
    let player = Bound::new(py, player)?.unbind();
    let (old_team, new_team) = (
        team_name(switch.old_team).to_owned(),
        team_name(switch.new_team).to_owned(),
    );
    let dispatch_and_revert = PyCFunction::new_closure(
        py,
        Some(c"team_switch_dispatch"),
        None,
        move |arguments: &Bound<'_, PyTuple>, _keywords: Option<&Bound<'_, PyDict>>| {
            let py = arguments.py();
            let player = player.bind(py);
            let result = team_switch_dispatcher
                .bind(py)
                .call_method1(intern!(py, "dispatch"), (player, &old_team, &new_team))?;
            if is_false(&result) {
                player.put(&old_team)?;
            }
            Ok::<(), PyErr>(())
        },
    )?;
    defer_next_frame(dispatch_and_revert.as_any(), ())
}

fn logged(py: Python<'_>, result: PyResult<()>) {
    let _ = result.tap_err(|e| log_exception(py, e));
}

/// A stats message of the game, for the event `stats`.
pub(crate) fn handle_stats(py: Python<'_>, message: &str) {
    logged(py, try_handle_stats(py, message));
}

/// A match starts.
pub(crate) fn handle_game_start(py: Python<'_>, start: &GameStart) {
    logged(py, try_handle_game_start(py, start));
}

/// A round is over.
pub(crate) fn handle_round_end(py: Python<'_>, round: &RoundEnd) {
    logged(py, try_handle_round_end(py, round));
}

/// A match is over.
pub(crate) fn handle_game_end(py: Python<'_>, end: &GameEnd) {
    logged(py, try_handle_game_end(py, end));
}

/// A player died, for the events `death` and `kill`.
pub(crate) fn handle_player_death(py: Python<'_>, death: &PlayerDeath) {
    logged(py, try_handle_player_death(py, death));
}

/// A player went to another team.
pub(crate) fn handle_team_switch(py: Python<'_>, switch: &TeamSwitch) {
    logged(py, try_handle_team_switch(py, switch));
}
/// The stats listener, which reads the stats from the ZMQ socket of the server instead of the hook of the engine.
#[cfg(feature = "zmq-stats")]
pub(crate) mod socket {
    use core::pin::pin;
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::task::Poll;

    use arzmq::prelude::{
        ContextBuilder, Receiver, SocketBuilder, SubscribeBuilder, SubscribeSocket, ZmqResult,
    };
    use arzmq::security::SecurityMechanism;
    use futures::future;
    use futures::future::Either;
    use futures::task::AtomicWaker;
    use pyo3::exceptions::PyIOError;

    use super::log_exception;
    use crate::composition;
    use crate::engine::qagame::stats_feed;
    use crate::python::prelude::*;

    /// Subscribes to the ZMQ stats protocol and calls the stats event dispatcher when
    /// we get stats from it.
    #[pyclass(module = "_zmq", name = "StatsListener", frozen, eq)]
    #[derive(Debug)]
    pub(crate) struct StatsListener {
        done: AtomicBool,
        stopped: AtomicWaker,
        #[pyo3(name = "address", get)]
        pub(crate) address: String,
        #[pyo3(name = "password", get)]
        password: String,
    }

    impl StatsListener {
        fn new(done: bool, address: String, password: String) -> Self {
            Self {
                done: done.into(),
                stopped: AtomicWaker::new(),
                address,
                password,
            }
        }
    }

    impl PartialEq for StatsListener {
        fn eq(&self, other: &Self) -> bool {
            self.address == other.address
                && self.password == other.password
                && self.done.load(Ordering::Acquire) == other.done.load(Ordering::Acquire)
        }
    }

    #[pymethods]
    impl StatsListener {
        #[new]
        pub(crate) fn py_new() -> PyResult<Self> {
            let cvars = composition::cvars();

            if cvars
                .get_integer("zmq_stats_enable")?
                .is_none_or(|enabled| enabled == 0)
            {
                return Ok(Self::new(true, String::new(), String::new()));
            }

            let host = cvars
                .get("zmq_stats_ip")?
                .filter(|host| !host.is_empty())
                .unwrap_or_else(|| "127.0.0.1".into());
            let port = match cvars.get("zmq_stats_port")? {
                None => cvars.get("net_port")?.unwrap_or_default(),
                Some(port) => port,
            };
            let address = format!("tcp://{host}:{port}");
            let password = cvars.get("zmq_stats_password")?.unwrap_or_default();

            Ok(Self::new(false, address, password))
        }

        #[getter]
        fn get_done(slf: &Bound<'_, Self>) -> bool {
            slf.get_done()
        }

        fn stop(slf: &Bound<'_, Self>) {
            slf.stop()
        }

        /// Receives until 'self.done' is set to True.
        pub(crate) fn keep_receiving(slf: &Bound<'_, Self>) -> PyResult<()> {
            slf.keep_receiving()
        }
    }

    pub(crate) trait StatsListenerMethods<'py> {
        fn get_done(&self) -> bool;
        fn stop(&self);
        fn keep_receiving(&self) -> PyResult<()>;
    }

    impl<'py> StatsListenerMethods<'py> for Bound<'py, StatsListener> {
        fn get_done(&self) -> bool {
            self.get().done.load(Ordering::Acquire)
        }

        fn stop(&self) {
            let listener = self.get();
            listener.done.store(true, Ordering::Release);
            listener.stopped.wake();
        }

        fn keep_receiving(&self) -> PyResult<()> {
            spawn_receiver(self.clone().unbind())
                .map(|_| ())
                .map_err(|err| {
                    PyIOError::new_err(format!("could not start the stats thread: {err}"))
                })
        }
    }

    /// Waits until the listener is stopped.
    fn stopped(listener: &StatsListener) -> impl Future<Output = ()> {
        future::poll_fn(|context| {
            listener.stopped.register(context.waker());
            if listener.done.load(Ordering::Acquire) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
    }

    /// Hands every message of the stats socket to the handler until the listener is stopped.
    async fn receive_stats(
        listener: &StatsListener,
        mut handle_message: impl FnMut(&str),
    ) -> ZmqResult<()> {
        let socket = get_zmq_socket(&listener.address, &listener.password)?;
        let mut stopped = pin!(stopped(listener));

        while !listener.done.load(Ordering::Acquire) {
            match future::select(pin!(socket.recv_msg_wait()), stopped.as_mut()).await {
                Either::Left((message, _)) => handle_message(&message?.to_string()),
                Either::Right(_) => break,
            }
        }
        Ok(())
    }

    /// Receives the stats in a thread of its own, which sleeps until a message arrives.
    fn spawn_receiver(listener: Py<StatsListener>) -> std::io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new()
            .name("shinqlx-stats".into())
            .spawn(move || {
                let result = async_io::block_on(receive_stats(listener.get(), |message| {
                    stats_feed::queue_message(message.to_owned());
                }));
                if let Err(err) = result {
                    Python::attach(|py| {
                        log_exception(py, &PyIOError::new_err(format!("zmq error: {err:?}")));
                    });
                }
            })
    }

    fn get_zmq_socket(address: &str, password: &str) -> ZmqResult<SubscribeSocket> {
        let context = ContextBuilder::default()
            .blocky(false)
            .max_sockets(10)
            .io_threads(1)
            .build()?;

        let socket_builder = SocketBuilder::default()
            .receive_timeout(0)
            .receive_highwater_mark(0)
            .send_timeout(0)
            .send_highwater_mark(0);
        let socket_builder = if password.is_empty() {
            socket_builder
        } else {
            socket_builder
                .zap_domain("stats")
                .security_mechanism(SecurityMechanism::Plain {
                    username: "stats".into(),
                    password: password.into(),
                })
        };

        let config = SubscribeBuilder::default()
            .socket_builder(socket_builder)
            .subscribe("");

        let socket = config.build_from_context(&context)?;

        socket.connect(address)?;

        Ok(socket)
    }

    #[cfg(test)]
    mod stats_listener_tests {
        use alloc::sync::Arc;
        use core::time::Duration;
        use std::sync::mpsc;

        use arzmq::prelude::{Context, PublishSocket, SendFlags, Sender};
        use pretty_assertions::assert_eq;
        use pyo3::exceptions::PyEnvironmentError;
        use rstest::rstest;

        use super::{
            Ordering, StatsListener, StatsListenerMethods, get_zmq_socket, receive_stats,
            spawn_receiver,
        };
        use crate::python::prelude::*;
        use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
        use crate::test_prelude::*;

        #[rstest]
        #[case::without_password("")]
        #[case::with_password("p4ssw0rd")]
        #[cfg_attr(miri, ignore)]
        fn get_zmq_socket_creates_socket_with_and_without_password(#[case] password: &str) {
            let result = get_zmq_socket("tcp://127.0.0.1:1", password);

            assert!(result.is_ok());
        }

        #[rstest]
        #[cfg_attr(miri, ignore)]
        #[serial]
        fn constructor_with_no_main_engine(_pyshinqlx_setup: ()) {
            Python::attach(|py| {
                let result = StatsListener::py_new();
                assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
            });
        }

        #[test]
        #[serial]
        fn constructor_with_disabled_zmq_cvar() {
            let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "0"));
            let result = StatsListener::py_new();
            assert_eq!(
                result.expect("this should not happen"),
                StatsListener::new(true, String::new(), String::new())
            );
        }

        #[test]
        #[serial]
        fn constructor_with_defaulted_cvars() {
            let _cvars = replace_cvars(
                MemoryCvars::default()
                    .with("zmq_stats_enable", "1")
                    .with("zmq_stats_ip", "")
                    .with("zmq_stats_password", "")
                    .with("net_port", "27960"),
            );
            let result = StatsListener::py_new();
            assert_eq!(
                result.expect("this should not happen"),
                StatsListener::new(false, "tcp://127.0.0.1:27960".into(), String::new())
            );
        }

        #[test]
        #[serial]
        fn constructor_with_configured_cvars() {
            let _cvars = replace_cvars(
                MemoryCvars::default()
                    .with("zmq_stats_enable", "1")
                    .with("zmq_stats_ip", "192.168.0.1")
                    .with("zmq_stats_port", "28960")
                    .with("zmq_stats_password", "p4ssw0rd"),
            );
            let result = StatsListener::py_new();
            assert_eq!(
                result.expect("this should not happen"),
                StatsListener::new(false, "tcp://192.168.0.1:28960".into(), "p4ssw0rd".into(),)
            );
        }

        #[rstest]
        #[cfg_attr(miri, ignore)]
        #[serial]
        fn stop_sets_done_field(_pyshinqlx_setup: ()) {
            Python::attach(|py| {
                let listener =
                    Bound::new(py, StatsListener::new(false, String::new(), String::new()))
                        .expect("this should not happen");

                listener.stop();

                assert_eq!(listener.get_done(), true);
            });
        }

        fn receive_in_thread(
            listener: &Arc<StatsListener>,
            messages: mpsc::Sender<String>,
        ) -> mpsc::Receiver<Result<(), String>> {
            let (finished, result) = mpsc::channel();
            let receiving = listener.clone();
            std::thread::spawn(move || {
                let outcome = async_io::block_on(receive_stats(&receiving, |message| {
                    let _ = messages.send(message.to_owned());
                }));
                let _ = finished.send(outcome.map_err(|err| format!("{err:?}")));
            });
            result
        }

        fn stop(listener: &StatsListener) {
            listener.done.store(true, Ordering::Release);
            listener.stopped.wake();
        }

        #[test]
        #[cfg_attr(miri, ignore)]
        fn receive_stats_returns_right_away_when_already_done() {
            let listener = StatsListener::new(true, "tcp://127.0.0.1:1".into(), String::new());

            let result = async_io::block_on(receive_stats(&listener, |_| {}));

            assert!(result.is_ok());
        }

        #[test]
        #[cfg_attr(miri, ignore)]
        fn receive_stats_ends_when_stopped_while_waiting() {
            let listener = Arc::new(StatsListener::new(
                false,
                "tcp://127.0.0.1:1".into(),
                String::new(),
            ));
            let (messages, _received) = mpsc::channel();
            let result = receive_in_thread(&listener, messages);

            std::thread::sleep(Duration::from_millis(200));
            stop(&listener);

            assert_eq!(result.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));
        }

        #[test]
        #[cfg_attr(miri, ignore)]
        fn receive_stats_hands_every_message_to_the_handler() {
            let context = Context::new().expect("could not create the context");
            let publisher =
                PublishSocket::from_context(&context).expect("could not create the publisher");
            publisher
                .bind("tcp://127.0.0.1:*")
                .expect("could not bind the publisher");
            let address = publisher
                .last_endpoint()
                .expect("could not get the endpoint");
            let listener = Arc::new(StatsListener::new(false, address, String::new()));
            let (messages, received) = mpsc::channel();
            let result = receive_in_thread(&listener, messages);

            for _ in 0..100 {
                let _ = publisher.send_msg("warmup", SendFlags::DONT_WAIT);
                if received.recv_timeout(Duration::from_millis(50)).is_ok() {
                    break;
                }
            }
            for message in ["first", "second", "third"] {
                let _ = publisher.send_msg(message, SendFlags::DONT_WAIT);
            }
            let mut collected = vec![];
            while collected.last().map(String::as_str) != Some("third") {
                collected.push(
                    received
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap_or_else(|_| panic!("the messages did not arrive: {collected:?}")),
                );
            }
            collected.retain(|message| message != "warmup");
            stop(&listener);

            assert_eq!(collected, ["first", "second", "third"]);
            assert_eq!(result.recv_timeout(Duration::from_secs(10)), Ok(Ok(())));
        }

        #[rstest]
        #[cfg_attr(miri, ignore)]
        #[serial]
        fn the_receiver_thread_ends_after_stop(_pyshinqlx_setup: ()) {
            let listener = Python::attach(|py| {
                Py::new(
                    py,
                    StatsListener::new(false, "tcp://127.0.0.1:1".into(), String::new()),
                )
                .expect("could not create the listener")
            });
            let handle = spawn_receiver(Python::attach(|py| listener.clone_ref(py)))
                .expect("could not start the receiver");

            std::thread::sleep(Duration::from_millis(200));
            Python::attach(|py| listener.bind(py).stop());

            assert!(handle.join().is_ok());
        }
    }
}

#[cfg(test)]
mod handle_zmq_msg_tests {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicBool, Ordering};

    use pyo3::exceptions::{PyAssertionError, PyEnvironmentError};
    use pyo3::intern;
    use pyo3::types::{PyString, PyTuple};
    use rstest::rstest;
    use serde_json::{Value, from_str, json};

    use super::{
        to_py_json_data, try_handle_game_end, try_handle_game_start, try_handle_player_death,
        try_handle_round_end, try_handle_stats, try_handle_team_switch,
    };
    use crate::domain::event_hub::EventHub;
    use crate::domain::game_events::GameEvents;
    use crate::domain::player_death::PlayerDeath;
    use crate::domain::priority::Priority;
    use crate::domain::stats_events::{MatchEvent, MatchReader};
    use crate::engine::types::team_t;
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        DeathDispatcher, EventDispatcherManager, EventDispatcherManagerMethods, GameEndDispatcher,
        GameStartDispatcher, KillDispatcher, RoundEndDispatcher, StatsDispatcher,
        TeamSwitchDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::*;
    use crate::python::{EVENT_DISPATCHERS, PythonGameEvents, pyshinqlx_test_support};
    use crate::test_prelude::*;

    static IN_PROGRESS: AtomicBool = AtomicBool::new(false);

    /// What the event hub does with a stats message, one handler at a time and with the errors returned.
    fn try_handle_zmq_msg(py: Python<'_>, zmq_msg: &str) -> PyResult<()> {
        let stats = from_str::<Value>(zmq_msg).expect("the test data was no json");
        let reader = MatchReader::default();
        if IN_PROGRESS.load(Ordering::Acquire) {
            reader.read(&json!({"TYPE": "MATCH_STARTED", "DATA": {}}));
        }

        try_handle_stats(py, zmq_msg)?;
        if let Some(death) = PlayerDeath::from_message(zmq_msg) {
            try_handle_player_death(py, &death)?;
        }
        match reader.read(&stats) {
            Some(MatchEvent::Start(start)) => {
                IN_PROGRESS.store(true, Ordering::Release);
                try_handle_game_start(py, &start)
            }
            Some(MatchEvent::RoundOver(round)) => try_handle_round_end(py, &round),
            Some(MatchEvent::End(end)) => {
                IN_PROGRESS.store(false, Ordering::Release);
                try_handle_game_end(py, &end)
            }
            Some(MatchEvent::TeamSwitch(switch)) => try_handle_team_switch(py, &switch),
            None => Ok(()),
        }
    }

    fn players_around(specials: &[(i32, &str, u64, team_t)], other_team: team_t) -> MemoryPlayers {
        (0..16).fold(
            MemoryPlayers::default().with_max_clients(16),
            |players, client_id| {
                let (name, steam_id, team) =
                    specials.iter().find(|(id, ..)| *id == client_id).map_or(
                        ("Mocked Player", 1235, other_team),
                        |&(_, name, steam_id, team)| (name, steam_id, team),
                    );
                players
                    .with_client(
                        client_id,
                        crate::domain::players::CLIENT_ACTIVE,
                        format!(r"\name\{name}"),
                        steam_id,
                    )
                    .with_entity(client_id, name, team.0, 0)
            },
        )
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_stats_msg_forwards_to_stats_dispatcher(_pyshinqlx_setup: ()) {
        let stats_msg = r#"{"DATA": {}, "TYPE": "STATS"}"#;

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, stats_msg);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, stats_msg).expect("this should not happen");
            let asdf = capturing_hook
                .call_method1(intern!(py, "assert_called_with"), (expected_json_data,));
            assert!(asdf.as_ref().is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_stats_msg_with_no_stats_dispatcher(_pyshinqlx_setup: ()) {
        let stats_msg = r#"{"DATA": {}, "TYPE": "STATS"}"#;

        Python::attach(|py| {
            let event_dispatcher = Bound::new(py, EventDispatcherManager::default())
                .expect("could not create event dispatcher manager in python");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, stats_msg);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_game_start_msg_forwards_to_next_frame_runner(_pyshinqlx_setup: ()) {
        let game_start_data = r#"{"DATA": {"CAPTURE_LIMIT": 8, "FACTORY": "ca", "FACTORY_TITLE": "Clan Arena", "FRAG_LIMIT": 50, "GAME_TYPE": "CA", "INFECTED": 0, "INSTAGIB": 0, "MAP": "thunderstruck", "MATCH_GUID": "asdf", "MERCY_LIMIT": 0, "PLAYERS": [{"NAME": "player1", "STEAM_ID": "1234", "TEAM": 1}, {"NAME": "player2", "STEAM_ID": "5678", "TEAM": 2}], "QUADHOG": 0, "ROUND_LIMIT": 8, "SCORE_LIMIT": 150, "SERVER_TITLE": "shinqlx test server", "TIME_LIMIT": 0, "TRAINING": 0}, "TYPE": "MATCH_STARTED"}"#;

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<GameStartDispatcher>())
                .expect("could not add game_start dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "game_start"))
                .and_then(|game_start_dispatcher| {
                    game_start_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to game_start dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, game_start_data);
            assert!(result.is_ok());
            assert!(IN_PROGRESS.load(Ordering::Acquire));

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, game_start_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data
                            .get_item(intern!(py, "DATA"))
                            .expect("this should not happen"),)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_game_start_msg_with_no_game_start_dispatcher(_pyshinqlx_setup: ()) {
        let game_start_data = r#"{"DATA": {"CAPTURE_LIMIT": 8, "FACTORY": "ca", "FACTORY_TITLE": "Clan Arena", "FRAG_LIMIT": 50, "GAME_TYPE": "CA", "INFECTED": 0, "INSTAGIB": 0, "MAP": "thunderstruck", "MATCH_GUID": "asdf", "MERCY_LIMIT": 0, "PLAYERS": [{"NAME": "player1", "STEAM_ID": "1234", "TEAM": 1}, {"NAME": "player2", "STEAM_ID": "5678", "TEAM": 2}], "QUADHOG": 0, "ROUND_LIMIT": 8, "SCORE_LIMIT": 150, "SERVER_TITLE": "shinqlx test server", "TIME_LIMIT": 0, "TRAINING": 0}, "TYPE": "MATCH_STARTED"}"#;

        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, game_start_data);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_round_end_msg_forwards_to_next_frame_runner(_pyshinqlx_setup: ()) {
        let round_end_data = r#"{"DATA": {"MATCH_GUID": "asdf", "ROUND": 10, "TEAM_WON": "RED", "TIME": 539, "WARMUP": false}, "TYPE": "ROUND_OVER"}"#;

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<RoundEndDispatcher>())
                .expect("could not add round_end dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "round_end"))
                .and_then(|round_end_dispatcher| {
                    round_end_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to round_end dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, round_end_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, round_end_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data
                            .get_item(intern!(py, "DATA"))
                            .expect("this should not happen"),)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_round_end_msg_with_no_round_end_dispatcher(_pyshinqlx_setup: ()) {
        let round_end_data = r#"{"DATA": {"MATCH_GUID": "asdf", "ROUND": 10, "TEAM_WON": "RED", "TIME": 539, "WARMUP": false}, "TYPE": "ROUND_OVER"}"#;

        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, round_end_data);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_game_end_msg_forwards_to_next_frame_runner(_pyshinqlx_setup: ()) {
        let game_end_data = r#"{"DATA": {"ABORTED": false, "CAPTURE_LIMIT": 8, "EXIT_MSG": "Roundlimit hit.", "FACTORY": "ca", "FACTORY_TITLE": "Clan Arena", "FIRST_SCORER": "player1", "FRAG_LIMIT": 50, "GAME_LENGTH": 590, "GAME_TYPE": "CA", "INFECTED": 0, "INSTAGIB": 0, "LAST_LEAD_CHANGE_TIME": 41300, "LAST_SCORER": "skepp", "LAST_TEAMSCORER": "none", "MAP": "x0r3", "MATCH_GUID": "asdf", "MERCY_LIMIT": 0, "QUADHOG": 0, "RESTARTED": 0, "ROUND_LIMIT": 8, "SCORE_LIMIT": 150, "SERVER_TITLE": "shinqlx test server", "TIME_LIMIT": 0, "TRAINING": 0, "TSCORE0": 3, "TSCORE1": 8}, "TYPE": "MATCH_REPORT"}"#;

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<GameEndDispatcher>())
                .expect("could not add game_end dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "game_end"))
                .and_then(|game_end_dispatcher| {
                    game_end_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to game_end dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            IN_PROGRESS.store(true, Ordering::Release);

            let result = try_handle_zmq_msg(py, game_end_data);
            assert!(result.is_ok());
            assert!(!IN_PROGRESS.load(Ordering::Acquire));

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, game_end_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data
                            .get_item(intern!(py, "DATA"))
                            .expect("this should not happen"),)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_game_end_msg_when_game_not_in_progress(_pyshinqlx_setup: ()) {
        let game_end_data = r#"{"DATA": {"ABORTED": false, "CAPTURE_LIMIT": 8, "EXIT_MSG": "Roundlimit hit.", "FACTORY": "ca", "FACTORY_TITLE": "Clan Arena", "FIRST_SCORER": "player1", "FRAG_LIMIT": 50, "GAME_LENGTH": 590, "GAME_TYPE": "CA", "INFECTED": 0, "INSTAGIB": 0, "LAST_LEAD_CHANGE_TIME": 41300, "LAST_SCORER": "skepp", "LAST_TEAMSCORER": "none", "MAP": "x0r3", "MATCH_GUID": "asdf", "MERCY_LIMIT": 0, "QUADHOG": 0, "RESTARTED": 0, "ROUND_LIMIT": 8, "SCORE_LIMIT": 150, "SERVER_TITLE": "shinqlx test server", "TIME_LIMIT": 0, "TRAINING": 0, "TSCORE0": 3, "TSCORE1": 8}, "TYPE": "MATCH_REPORT"}"#;

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<GameEndDispatcher>())
                .expect("could not add game_end dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "game_end"))
                .and_then(|game_end_dispatcher| {
                    game_end_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to game_end dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            IN_PROGRESS.store(false, Ordering::Release);

            let result = try_handle_zmq_msg(py, game_end_data);
            assert!(result.is_ok());
            assert!(!IN_PROGRESS.load(Ordering::Acquire));

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, game_end_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data
                            .get_item(intern!(py, "DATA"))
                            .expect("this should not happen"),)
                    )
                    .is_err_and(|err| err.is_instance_of::<PyAssertionError>(py))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_game_end_msg_with_no_game_end_dispatcher(_pyshinqlx_setup: ()) {
        let game_end_data = r#"{"DATA": {"ABORTED": false, "CAPTURE_LIMIT": 8, "EXIT_MSG": "Roundlimit hit.", "FACTORY": "ca", "FACTORY_TITLE": "Clan Arena", "FIRST_SCORER": "player1", "FRAG_LIMIT": 50, "GAME_LENGTH": 590, "GAME_TYPE": "CA", "INFECTED": 0, "INSTAGIB": 0, "LAST_LEAD_CHANGE_TIME": 41300, "LAST_SCORER": "skepp", "LAST_TEAMSCORER": "none", "MAP": "x0r3", "MATCH_GUID": "asdf", "MERCY_LIMIT": 0, "QUADHOG": 0, "RESTARTED": 0, "ROUND_LIMIT": 8, "SCORE_LIMIT": 150, "SERVER_TITLE": "shinqlx test server", "TIME_LIMIT": 0, "TRAINING": 0, "TSCORE0": 3, "TSCORE1": 8}, "TYPE": "MATCH_REPORT"}"#;

        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            IN_PROGRESS.store(true, Ordering::Release);

            let result = try_handle_zmq_msg(py, game_end_data);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_with_malformed_victim(_pyshinqlx_setup: ()) {
        let player_death_data =
            r#"{"DATA": {"KILLER": null, "MOD": "HURT", "VICTIM": {}}, "TYPE": "PLAYER_DEATH"}"#;
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_trigger_hurt_entity_with_steam_id(_pyshinqlx_setup: ()) {
        let player_death_data = r#"{"DATA": {"KILLER": null, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_RED)],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DeathDispatcher>())
                .expect("could not add death dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "death"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to death dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            py.None(),
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_trigger_hurt_entity_with_name_only(_pyshinqlx_setup: ()) {
        let player_death_data = r#"{"DATA": {"KILLER": null, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "-1"}}, "TYPE": "PLAYER_DEATH"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_RED)],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DeathDispatcher>())
                .expect("could not add death dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "death"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to death dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            py.None(),
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_trigger_hurt_entity_when_player_cannot_be_found(
        _pyshinqlx_setup: (),
    ) {
        let player_death_data = r#"{"DATA": {"KILLER": null, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_trigger_hurt_entity_with_no_dispatcher(
        _pyshinqlx_setup: (),
    ) {
        let player_death_data = r#"{"DATA": {"KILLER": null, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;

        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_RED)],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    fn heard<'py>(capturing: &Bound<'py, PyModule>, items: Vec<Bound<'py, PyAny>>) -> bool {
        let py = capturing.py();
        PyTuple::new(py, items)
            .and_then(|args| capturing.call_method1(intern!(py, "assert_called_with"), args))
            .is_ok()
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_stats_that_the_hub_reads_reach_the_python_hooks_in_order(_pyshinqlx_setup: ()) {
        let death = r#"{"KILLER": {"NAME": "player2", "STEAM_ID": "5678"}, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}"#;
        let start = r#"{"MAP": "campgrounds", "FACTORY": "ca"}"#;
        let _initialized = crate::python::python_initialized(true);
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(players_around(
            &[
                (2, "player1", 1234, team_t::TEAM_RED),
                (4, "player2", 5678, team_t::TEAM_BLUE),
            ],
            team_t::TEAM_RED,
        ));
        let hub = EventHub::default();
        hub.subscribe(Priority::Normal, Arc::new(PythonGameEvents));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            let capturing_hook = capturing_hook(py);
            for (event, dispatcher_type) in [
                ("stats", py.get_type::<StatsDispatcher>()),
                ("game_start", py.get_type::<GameStartDispatcher>()),
                ("death", py.get_type::<DeathDispatcher>()),
                ("kill", py.get_type::<KillDispatcher>()),
                ("team_switch", py.get_type::<TeamSwitchDispatcher>()),
            ] {
                event_dispatcher
                    .add_dispatcher(&dispatcher_type)
                    .expect("could not add dispatcher");
                event_dispatcher
                    .get_item(event)
                    .and_then(|dispatcher| {
                        dispatcher.call_method1(
                            intern!(py, "add_hook"),
                            (
                                "asdf",
                                capturing_hook
                                    .getattr(intern!(py, "hook"))
                                    .expect("could not get capturing hook"),
                                CommandPriorities::PRI_NORMAL as i32,
                            ),
                        )
                    })
                    .expect("could not add hook to dispatcher");
            }
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            hub.stats_message(&format!(r#"{{"DATA": {start}, "TYPE": "MATCH_STARTED"}}"#));
            hub.stats_message(&format!(r#"{{"DATA": {death}, "TYPE": "PLAYER_DEATH"}}"#));
            hub.stats_message(
                r#"{"DATA": {"KILLER": {"NAME": "player1", "STEAM_ID": "1234", "OLD_TEAM": "RED", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#,
            );
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let start = to_py_json_data(py, start).expect("this should not happen");
            let death = to_py_json_data(py, death).expect("this should not happen");
            let any = || PyString::new(py, "_").into_any();
            assert!(heard(&capturing_hook, vec![any()]));
            assert!(heard(&capturing_hook, vec![start]));
            assert!(heard(&capturing_hook, vec![any()]));
            assert!(heard(&capturing_hook, vec![any(), any(), death.clone()]));
            assert!(heard(&capturing_hook, vec![any(), any(), death]));
            assert!(heard(&capturing_hook, vec![any()]));
            assert!(heard(
                &capturing_hook,
                vec![
                    any(),
                    PyString::new(py, "red").into_any(),
                    PyString::new(py, "blue").into_any()
                ]
            ));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_other_player_with_steam_id(_pyshinqlx_setup: ()) {
        let player_death_data = r#"{"DATA": {"KILLER": {"NAME": "player2", "STEAM_ID": "5678"}, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[
                (2, "player1", 1234, team_t::TEAM_RED),
                (4, "player2", 5678, team_t::TEAM_BLUE),
            ],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DeathDispatcher>())
                .expect("could not add death dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<KillDispatcher>())
                .expect("could not add kill dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "death"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to death dispatcher");
            event_dispatcher
                .get_item(intern!(py, "kill"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to kill dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            "_",
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            "_",
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_other_player_with_name_only(_pyshinqlx_setup: ()) {
        let player_death_data = r#"{"DATA": {"KILLER": {"NAME": "player2"}, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[
                (2, "player1", 1234, team_t::TEAM_RED),
                (4, "player2", 5678, team_t::TEAM_BLUE),
            ],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DeathDispatcher>())
                .expect("could not add death dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<KillDispatcher>())
                .expect("could not add kill dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "death"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to death dispatcher");
            event_dispatcher
                .get_item(intern!(py, "kill"))
                .and_then(|death_dispatcher| {
                    death_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to kill dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_death_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (expected_json_data.to_owned(),)
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            "_",
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            "_",
                            "_",
                            expected_json_data
                                .get_item(intern!(py, "DATA"))
                                .expect("this should not happen"),
                        )
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_death_msg_from_other_player_with_no_dispatcher(_pyshinqlx_setup: ()) {
        let player_death_data = r#"{"DATA": {"KILLER": {"NAME": "player2", "STEAM_ID": "5678"}, "MOD": "HURT", "VICTIM": {"NAME": "player1", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_DEATH"}"#;

        let _players = replace_players(players_around(
            &[
                (2, "player1", 1234, team_t::TEAM_RED),
                (4, "player2", 5678, team_t::TEAM_BLUE),
            ],
            team_t::TEAM_RED,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DeathDispatcher>())
                .expect("could not add death dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_death_data);
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_steam_id(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<TeamSwitchDispatcher>())
                .expect("could not add team_switch dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "team_switch"))
                .and_then(|team_switch_dispatcher| {
                    team_switch_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to team_switch dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", "spectator", "blue")
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_name_only(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "-1", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<TeamSwitchDispatcher>())
                .expect("could not add team_switch dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            event_dispatcher
                .get_item(intern!(py, "team_switch"))
                .and_then(|team_switch_dispatcher| {
                    team_switch_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to team_switch dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", "spectator", "blue")
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_when_old_and_new_team_are_the_same(
        _pyshinqlx_setup: (),
    ) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234", "TEAM": "SPECTATOR"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_no_old_team(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "STEAM_ID": "1234", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_no_new_team(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_no_name(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"OLD_TEAM": "SPECTATOR", "STEAM_ID": "-1", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_when_player_cannot_be_found(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "stats"))
                .and_then(|stats_dispatcher| {
                    stats_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            let expected_json_data =
                to_py_json_data(py, player_teamswitch_data).expect("this should not happen");
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (expected_json_data,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_matching_with_no_dispatcher(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;

        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_team_switch_msg_when_dispatcher_returns_false(_pyshinqlx_setup: ()) {
        let player_teamswitch_data = r#"{"DATA": {"KILLER": {"NAME": "player1", "OLD_TEAM": "SPECTATOR", "STEAM_ID": "1234", "TEAM": "BLUE"}}, "TYPE": "PLAYER_SWITCHTEAM"}"#;
        let cvar_string = c"1";
        let raw_cvar = cvar_string.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", raw_cvar));
        let _console = replace_console(MemoryConsole::default().expecting("put 2 spectator", 1));
        let _players = replace_players(players_around(
            &[(2, "player1", 1234, team_t::TEAM_BLUE)],
            team_t::TEAM_SPECTATOR,
        ));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<StatsDispatcher>())
                .expect("could not add stats dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<TeamSwitchDispatcher>())
                .expect("could not add team_switch dispatcher");
            event_dispatcher
                .get_item(intern!(py, "team_switch"))
                .and_then(|team_switch_dispatcher| {
                    team_switch_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            python_function_returning(py, &(RET_STOP_EVENT as i32)),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to team_switch dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_zmq_msg(py, player_teamswitch_data);
            assert!(result.is_ok());

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");
        });
    }
}
