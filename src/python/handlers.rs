use alloc::borrow::Cow;
use alloc::sync::Arc;
use core::hint::cold_path;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

use arc_swap::ArcSwapOption;
use pyo3::exceptions::{PyEnvironmentError, PyValueError};
use pyo3::types::{IntoPyDict, PyBool, PyDict, PyInt, PyString};
use pyo3::{IntoPyObjectExt, PyTraverseError, PyVisit, intern};
use regex_lite::{Regex, RegexBuilder};
use tap::{TapFallible, TapOptional};

use super::{
    BLUE_TEAM_CHAT_CHANNEL, CHAT_CHANNEL, COMMANDS, CONSOLE_CHANNEL, EVENT_DISPATCHERS,
    FREE_CHAT_CHANNEL, RED_TEAM_CHAT_CHANNEL, SPECTATOR_CHAT_CHANNEL, event_dispatcher, is_false,
    late_init, log_debug, log_exception, set_map_subtitles,
};
use crate::domain::game_events::{Team, TeamChoice, UserinfoDecision};
use crate::engine::types::MAX_CLIENTS;
use crate::python::commands::CommandInvokerMethods;
use crate::python::events::{
    CatalogReadyDispatcherMethods, ChatEventDispatcherMethods, ClientCommandDispatcherMethods,
    ConsolePrintDispatcherMethods, CvarChangedDispatcherMethods, DamageDispatcherMethods,
    FlagStatusDispatcherMethods, FrameEventDispatcherMethods, GameCountdownDispatcherMethods,
    ItemPickupDispatcherMethods, ItemTouchDispatcherMethods, KamikazeExplodeDispatcherMethods,
    KamikazeUseDispatcherMethods, MapChangeAttemptDispatcherMethods, MapDispatcherMethods,
    MedalDispatcherMethods, NewGameDispatcherMethods, ObjectiveDispatcherMethods,
    PlayerConnectDispatcherMethods, PlayerDisconnectDispatcherMethods,
    PlayerLoadedDispatcherMethods, PlayerSpawnDispatcherMethods, RoundCountdownDispatcherMethods,
    RoundStartDispatcherMethods, ServerCommandDispatcherMethods, SetConfigstringDispatcherMethods,
    TeamSwitchAttemptDispatcherMethods, UserinfoDispatcherMethods, VoteCalledDispatcherMethods,
    VoteDispatcherMethods, VoteEndedDispatcherMethods, VoteStartedDispatcherMethods,
    WeaponFiredDispatcherMethods,
};
use crate::python::events_enum::EventName;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, MAX_MSG_LENGTH, RconDummyPlayer};

fn try_handle_rcon(py: Python<'_>, cmd: &str) -> PyResult<Option<bool>> {
    COMMANDS.load().as_ref().map_or(Ok(None), |commands| {
        let rcon_dummy_player =
            Bound::new(py, RconDummyPlayer::py_new(py, py.None().bind(py), None))?;

        let shinqlx_console_channel = CONSOLE_CHANNEL
            .load()
            .as_ref()
            .map_or(py.None(), |channel| channel.clone_ref(py).into_any());

        commands
            .bind(py)
            .handle_input(
                rcon_dummy_player.as_super().as_super(),
                cmd,
                shinqlx_console_channel.bind(py),
            )
            .map(|_| None)
    })
}

/// Console commands that are processed as regular shinqlx commands as if the owner executes them.
#[pyfunction]
pub(crate) fn handle_rcon(py: Python<'_>, cmd: &str) -> Option<bool> {
    try_handle_rcon(py, cmd).unwrap_or_else(|e| {
        log_exception(py, &e);
        Some(true)
    })
}

#[cfg(test)]
mod handle_rcon_tests {
    use pyo3::intern;
    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{handle_rcon, try_handle_rcon};
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        CommandDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{
        COMMANDS, Command, CommandInvoker, CommandInvokerMethods, EVENT_DISPATCHERS,
        pyshinqlx_test_support,
    };
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_rcon_with_no_commands(_pyshinqlx_setup: ()) {
        COMMANDS.store(None);
        EVENT_DISPATCHERS.store(None);

        Python::attach(|py| {
            let result = try_handle_rcon(py, "asdf");
            assert!(result.is_ok_and(|value| value.is_none()));
        })
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_rcon_with_command_invoker_in_place(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let plugin = pyshinqlx_test_support::test_plugin(py)
                .call0()
                .expect("this should not happen");
            let capturing_hook = capturing_hook(py);
            let cmd_handler = capturing_hook
                .getattr(intern!(py, "hook"))
                .expect("could not get handler from test module");
            let command = Command::py_new(
                &plugin,
                pyshinqlx_test_support::command_names(PyString::intern(py, "asdf").as_any()),
                &cmd_handler,
                0,
                py.None().bind(py),
                py.None().bind(py),
                false,
                0,
                false,
                "",
            )
            .expect("could not create command");
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("could not add command to command invoker");
            COMMANDS.store(Some(command_invoker.unbind().into()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_rcon(py, "asdf");
            assert!(result.is_ok_and(|value| value.is_none()));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", ["asdf"], "_"))
                    .is_ok()
            );
        })
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_rcon_with_no_main_engine(_pyshinqlx_setup: ()) {
        EVENT_DISPATCHERS.store(None);

        Python::attach(|py| {
            let plugin = pyshinqlx_test_support::test_plugin(py)
                .call0()
                .expect("this should not happen");
            let cmd_handler = pyshinqlx_test_support::python_function_raising_exception(py);

            let command = Command::py_new(
                &plugin,
                pyshinqlx_test_support::command_names(PyString::intern(py, "asdf").as_any()),
                &cmd_handler,
                0,
                py.None().bind(py),
                py.None().bind(py),
                false,
                0,
                false,
                "",
            )
            .expect("could not create command");
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("could not add command to command invoker");
            COMMANDS.store(Some(command_invoker.unbind().into()));

            let result = handle_rcon(py, "asdf");
            assert!(result.is_some_and(|value| value));
        });
    }
}

static RE_SAY: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r#"^say +(?P<quote>"?)(?P<msg>.+)$"#)
        .case_insensitive(true)
        .multi_line(true)
        .build()
        .expect("the pattern of RE_SAY is a valid regex")
});
static RE_SAY_TEAM: LazyLock<Regex> = LazyLock::new(|| {
    RegexBuilder::new(r#"^say_team +(?P<quote>"?)(?P<msg>.+)$"#)
        .case_insensitive(true)
        .multi_line(true)
        .build()
        .expect("the pattern of RE_SAY_TEAM is a valid regex")
});
/// Extracts the message of a say or say_team command and makes it safe to be put in quotes again.
fn chat_message(command_regex: &Regex, command: &str) -> Option<String> {
    command_regex.captures(command).and_then(|captures| {
        captures.name("msg").map(|msg| {
            captures
                .name("quote")
                .filter(|value| !value.as_str().is_empty())
                .map(|quote| {
                    msg.as_str()
                        .strip_suffix(quote.as_str())
                        .unwrap_or(msg.as_str())
                })
                .unwrap_or(msg.as_str())
                .replace('"', "'")
        })
    })
}

/// What the handlers of an engine event decided for the text of the event.
pub(crate) enum Outcome {
    /// A handler stopped the event.
    Blocked,
    /// The event goes on with the text the handler was given.
    Unchanged,
    /// The event goes on with another text.
    Replaced(String),
    /// Reported to Python as `True`: the event goes on with its text.
    Accepted,
    /// Reported to Python as `None`: the event goes on with its text.
    Ignored,
}

impl Outcome {
    /// The text the engine goes on with, or `None` if the event is stopped.
    pub(crate) fn into_text(self, original: &str) -> Option<Cow<'_, str>> {
        match self {
            Self::Blocked => None,
            Self::Replaced(text) => Some(Cow::Owned(text)),
            Self::Unchanged | Self::Accepted | Self::Ignored => Some(Cow::Borrowed(original)),
        }
    }

    /// The value Python receives from the handler, where `original` is the text of the event.
    fn into_py<'py>(self, py: Python<'py>, original: &str) -> Bound<'py, PyAny> {
        match self {
            Self::Blocked => PyBool::new(py, false).to_owned().into_any(),
            Self::Unchanged => PyString::new(py, original).into_any(),
            Self::Replaced(text) => PyString::new(py, &text).into_any(),
            Self::Accepted => PyBool::new(py, true).to_owned().into_any(),
            Self::Ignored => py.None().into_bound(py),
        }
    }

    /// Relates an outcome that is relative to the text the handlers received to the original
    /// text of the event, where `updated` is the text if the hooks changed it.
    fn relative_to(self, updated: Option<String>, original: &str) -> Self {
        match (self, updated) {
            (Self::Unchanged, Some(text)) => Self::Replaced(text),
            (Self::Replaced(text), _) if text == original => Self::Unchanged,
            (outcome, _) => outcome,
        }
    }

    /// Stops the event if a handler of the dispatcher returned `False`, otherwise `outcome`.
    fn blocked_or(result: &Bound<'_, PyAny>, outcome: Self) -> Self {
        if is_false(result) {
            Self::Blocked
        } else {
            outcome
        }
    }
}

#[cfg(test)]
mod outcome_tests {
    use alloc::borrow::Cow;

    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::Outcome;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[case(Outcome::Blocked, None)]
    #[case(Outcome::Unchanged, Some(Cow::Borrowed("asdf")))]
    #[case(Outcome::Accepted, Some(Cow::Borrowed("asdf")))]
    #[case(Outcome::Ignored, Some(Cow::Borrowed("asdf")))]
    #[case(Outcome::Replaced("qwertz".to_owned()), Some(Cow::Owned("qwertz".to_owned())))]
    fn into_text_gives_the_text_the_engine_goes_on_with(
        #[case] outcome: Outcome,
        #[case] expected: Option<Cow<'static, str>>,
    ) {
        assert_eq!(outcome.into_text("asdf"), expected);
    }

    #[rstest]
    #[case(Outcome::Unchanged, Some("qwertz".to_owned()), "asdf", Some("qwertz"))]
    #[case(Outcome::Unchanged, None, "asdf", None)]
    #[case(Outcome::Replaced("asdf".to_owned()), None, "asdf", None)]
    #[case(Outcome::Replaced("other".to_owned()), None, "asdf", Some("other"))]
    #[case(Outcome::Ignored, Some("qwertz".to_owned()), "asdf", None)]
    fn relative_to_relates_the_outcome_to_the_original_text(
        #[case] outcome: Outcome,
        #[case] updated: Option<String>,
        #[case] original: &str,
        #[case] expected_text: Option<&str>,
    ) {
        let result = outcome.relative_to(updated, original);

        match (result, expected_text) {
            (Outcome::Replaced(text), Some(expected)) => assert_eq!(text, expected),
            (Outcome::Unchanged | Outcome::Ignored, None) => (),
            _ => panic!("unexpected outcome"),
        }
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn into_py_gives_the_values_python_handlers_return(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let is_bool = |outcome: Outcome, value: bool| {
                outcome
                    .into_py(py, "asdf")
                    .cast::<PyBool>()
                    .is_ok_and(|result| result.is_true() == value)
            };
            assert!(is_bool(Outcome::Blocked, false));
            assert!(is_bool(Outcome::Accepted, true));
            assert!(Outcome::Ignored.into_py(py, "asdf").is_none());
            assert!(
                Outcome::Unchanged
                    .into_py(py, "asdf")
                    .extract::<String>()
                    .is_ok_and(|text| text == "asdf")
            );
            assert!(
                Outcome::Replaced("qwertz".to_owned())
                    .into_py(py, "asdf")
                    .extract::<String>()
                    .is_ok_and(|text| text == "qwertz")
            );
        });
    }
}

fn handle_say(py: Python<'_>, player: &Bound<'_, Player>, msg: &str) -> PyResult<Outcome> {
    let result = event_dispatcher(
        py,
        intern!(py, EventName::Chat.as_str()),
        "could not get access to chat dispatcher",
    )
    .and_then(|chat_dispatcher| {
        let Some(ref main_chat_channel) = *CHAT_CHANNEL.load() else {
            cold_path();
            return Err(PyEnvironmentError::new_err(
                "could not get access to main chat channel",
            ));
        };

        ChatEventDispatcherMethods::dispatch(
            chat_dispatcher.cast()?,
            player,
            msg,
            main_chat_channel.bind(py),
        )
    })?;

    Ok(Outcome::blocked_or(
        &result,
        Outcome::Replaced(format!("say \"{msg}\"")),
    ))
}

fn handle_say_team(py: Python<'_>, player: &Bound<'_, Player>, msg: &str) -> PyResult<Outcome> {
    let result = event_dispatcher(
        py,
        intern!(py, EventName::Chat.as_str()),
        "could not get access to chat dispatcher",
    )
    .and_then(|chat_dispatcher| {
        let channel = match player.get().get_team(py)?.as_str() {
            "free" => &FREE_CHAT_CHANNEL,
            "red" => &RED_TEAM_CHAT_CHANNEL,
            "blue" => &BLUE_TEAM_CHAT_CHANNEL,
            _ => &SPECTATOR_CHAT_CHANNEL,
        };
        let Some(ref chat_channel) = *channel.load() else {
            cold_path();
            return Err(PyEnvironmentError::new_err(
                "could not get access to team chat channel",
            ));
        };
        ChatEventDispatcherMethods::dispatch(
            chat_dispatcher.cast()?,
            player,
            msg,
            chat_channel.bind(py),
        )
    })?;

    Ok(Outcome::blocked_or(
        &result,
        Outcome::Replaced(format!("say_team \"{msg}\"")),
    ))
}

fn client_player(py: Python<'_>, client_id: i32) -> PyResult<Bound<'_, Player>> {
    Bound::new(py, Player::from_client_id(client_id, None))
}

fn team_name(team: Team) -> &'static str {
    match team {
        Team::Free => "free",
        Team::Red => "red",
        Team::Blue => "blue",
        Team::Spectator => "spectator",
    }
}

fn try_handle_vote_called(
    py: Python<'_>,
    client_id: i32,
    vote: &str,
    args: &str,
) -> PyResult<bool> {
    let player = client_player(py, client_id)?;
    let result = event_dispatcher(
        py,
        intern!(py, EventName::VoteCalled.as_str()),
        "could not get access to vote called dispatcher",
    )
    .and_then(|vote_called_dispatcher| {
        VoteCalledDispatcherMethods::dispatch(
            vote_called_dispatcher.cast()?,
            &player,
            vote,
            PyString::new(py, args).as_any(),
        )
    })?;

    Ok(!is_false(&result))
}

/// A player called a vote; `false` if the handlers of the event dropped the call.
pub(crate) fn handle_vote_called(py: Python<'_>, client_id: i32, vote: &str, args: &str) -> bool {
    try_handle_vote_called(py, client_id, vote, args).unwrap_or_else(|e| {
        log_exception(py, &e);
        true
    })
}

fn try_handle_vote(py: Python<'_>, client_id: i32, yes: bool) -> PyResult<bool> {
    let player = client_player(py, client_id)?;
    let result = event_dispatcher(
        py,
        intern!(py, EventName::Vote.as_str()),
        "could not get access to vote dispatcher",
    )
    .and_then(|vote_dispatcher| {
        VoteDispatcherMethods::dispatch(vote_dispatcher.cast()?, &player, yes)
    })?;

    Ok(!is_false(&result))
}

/// A player voted; `false` if the handlers of the event dropped the vote.
pub(crate) fn handle_vote(py: Python<'_>, client_id: i32, yes: bool) -> bool {
    try_handle_vote(py, client_id, yes).unwrap_or_else(|e| {
        log_exception(py, &e);
        true
    })
}

fn try_handle_team_switch_attempt(
    py: Python<'_>,
    client_id: i32,
    current: Team,
    target: TeamChoice,
) -> PyResult<bool> {
    let player = client_player(py, client_id)?;
    let target_team = match target {
        TeamChoice::Team(team) => team_name(team),
        TeamChoice::Any => "any",
    };
    let result = event_dispatcher(
        py,
        intern!(py, EventName::TeamSwitchAttempt.as_str()),
        "could not get access to team switch attempt dispatcher",
    )
    .and_then(|team_switch_attempt_dispatcher| {
        TeamSwitchAttemptDispatcherMethods::dispatch(
            team_switch_attempt_dispatcher.cast()?,
            &player,
            team_name(current),
            target_team,
        )
    })?;

    Ok(!is_false(&result))
}

/// A player asked for another team; `false` if the handlers of the event keep the player in the
/// team.
pub(crate) fn handle_team_switch_attempt(
    py: Python<'_>,
    client_id: i32,
    current: Team,
    target: TeamChoice,
) -> bool {
    try_handle_team_switch_attempt(py, client_id, current, target).unwrap_or_else(|e| {
        log_exception(py, &e);
        true
    })
}

fn try_handle_userinfo_change(
    py: Python<'_>,
    client_id: i32,
    changed: &[(String, String)],
) -> PyResult<UserinfoDecision> {
    let player = client_player(py, client_id)?;
    let result = event_dispatcher(
        py,
        intern!(py, EventName::Userinfo.as_str()),
        "could not get access to userinfo dispatcher",
    )
    .and_then(|userinfo_dispatcher| {
        UserinfoDispatcherMethods::dispatch(
            userinfo_dispatcher.cast()?,
            &player,
            &changed
                .iter()
                .map(|(key, value)| (key, value))
                .into_py_dict(py)?,
        )
    })?;

    if is_false(&result) {
        return Ok(UserinfoDecision::Drop);
    }
    Ok(result
        .cast::<PyDict>()
        .map_or(UserinfoDecision::Keep, |values| {
            UserinfoDecision::Update(
                values
                    .iter()
                    .map(|(key, value)| (key.to_string(), value.to_string()))
                    .collect(),
            )
        }))
}

/// The userinfo of a player changes; the handlers of the event may drop the change or change the
/// values.
pub(crate) fn handle_userinfo_change(
    py: Python<'_>,
    client_id: i32,
    changed: &[(String, String)],
) -> UserinfoDecision {
    try_handle_userinfo_change(py, client_id, changed).unwrap_or_else(|e| {
        log_exception(py, &e);
        UserinfoDecision::Keep
    })
}

fn try_handle_vote_started(
    py: Python<'_>,
    caller: Option<i32>,
    vote: &str,
    args: &str,
) -> PyResult<()> {
    let vote_started_dispatcher = event_dispatcher(
        py,
        intern!(py, EventName::VoteStarted.as_str()),
        "could not get access to vote started dispatcher",
    )?;
    if let Some(client_id) = caller {
        let player = client_player(py, client_id)?;
        VoteStartedDispatcherMethods::caller(vote_started_dispatcher.cast()?, player.as_any());
    }
    VoteStartedDispatcherMethods::dispatch(
        vote_started_dispatcher.cast()?,
        vote,
        PyString::new(py, args).as_any(),
    )?;
    Ok(())
}

/// A vote started.
pub(crate) fn handle_vote_started(py: Python<'_>, caller: Option<i32>, vote: &str, args: &str) {
    if let Err(e) = try_handle_vote_started(py, caller, vote, args) {
        log_exception(py, &e);
    }
}

fn try_handle_vote_ended(py: Python<'_>, passed: bool) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::VoteEnded.as_str()),
        "could not get access to vote ended dispatcher",
    )
    .and_then(|vote_ended_dispatcher| {
        VoteEndedDispatcherMethods::dispatch(vote_ended_dispatcher.cast()?, passed)
    })?;
    Ok(())
}

/// The running vote ended.
pub(crate) fn handle_vote_ended(py: Python<'_>, passed: bool) {
    if let Err(e) = try_handle_vote_ended(py, passed) {
        log_exception(py, &e);
    }
}

fn try_handle_game_countdown(py: Python<'_>) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::GameCountdown.as_str()),
        "could not get access to game countdown dispatcher",
    )
    .and_then(|game_countdown_dispatcher| {
        GameCountdownDispatcherMethods::dispatch(game_countdown_dispatcher.cast()?)
    })?;
    Ok(())
}

/// The countdown before the game starts.
pub(crate) fn handle_game_countdown(py: Python<'_>) {
    if let Err(e) = try_handle_game_countdown(py) {
        log_exception(py, &e);
    }
}

fn try_handle_round_countdown(py: Python<'_>, round: i32) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::RoundCountdown.as_str()),
        "could not get access to round countdown dispatcher",
    )
    .and_then(|round_dispatcher| {
        RoundCountdownDispatcherMethods::dispatch(round_dispatcher.cast()?, round)
    })?;
    Ok(())
}

/// The countdown before a round starts.
pub(crate) fn handle_round_countdown(py: Python<'_>, round: i32) {
    if let Err(e) = try_handle_round_countdown(py, round) {
        log_exception(py, &e);
    }
}

fn try_handle_round_start(py: Python<'_>, round: i32) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::RoundStart.as_str()),
        "could not get access to round start dispatcher",
    )
    .and_then(|round_dispatcher| {
        RoundStartDispatcherMethods::dispatch(round_dispatcher.cast()?, round)
    })?;
    Ok(())
}

/// A round starts.
pub(crate) fn handle_round_start(py: Python<'_>, round: i32) {
    if let Err(e) = try_handle_round_start(py, round) {
        log_exception(py, &e);
    }
}

fn route_client_command(
    py: Python<'_>,
    player: &Bound<'_, Player>,
    cmd: &str,
) -> PyResult<Outcome> {
    if let Some(msg) = chat_message(&RE_SAY, cmd) {
        return handle_say(py, player, &msg);
    }
    if let Some(msg) = chat_message(&RE_SAY_TEAM, cmd) {
        return handle_say_team(py, player, &msg);
    }

    Ok(Outcome::Unchanged)
}

fn client_command_outcome(py: Python<'_>, client_id: i32, cmd: &str) -> PyResult<Outcome> {
    let player = Bound::new(py, Player::from_client_id(client_id, None))?;

    let return_value = event_dispatcher(
        py,
        intern!(py, EventName::ClientCommand.as_str()),
        "could not get access to client command dispatcher",
    )
    .and_then(|client_command_dispatcher| {
        ClientCommandDispatcherMethods::dispatch(client_command_dispatcher.cast()?, &player, cmd)
    })?;
    if is_false(&return_value) {
        return Ok(Outcome::Blocked);
    };

    let updated = return_value
        .extract::<&str>()
        .ok()
        .filter(|text| *text != cmd)
        .map(str::to_owned);
    let outcome = route_client_command(py, &player, updated.as_deref().unwrap_or(cmd))?;
    Ok(outcome.relative_to(updated, cmd))
}

#[cfg(test)]
fn try_handle_client_command(py: Python<'_>, client_id: i32, cmd: &str) -> PyResult<Py<PyAny>> {
    client_command_outcome(py, client_id, cmd).map(|outcome| outcome.into_py(py, cmd).unbind())
}

/// Parses a client command and passes it on to the event dispatcher, for the dispatcher of the engine.
pub(crate) fn handle_client_command_outcome(py: Python<'_>, client_id: i32, cmd: &str) -> Outcome {
    client_command_outcome(py, client_id, cmd).unwrap_or_else(|e| {
        log_exception(py, &e);
        Outcome::Accepted
    })
}

/// Parses a client command and passes it on to the event dispatcher.
#[pyfunction]
pub(crate) fn handle_client_command(py: Python<'_>, client_id: i32, cmd: &str) -> Py<PyAny> {
    handle_client_command_outcome(py, client_id, cmd)
        .into_py(py, cmd)
        .unbind()
}

#[cfg(test)]
mod handle_client_command_tests {

    use std::sync::LazyLock;

    use arc_swap::ArcSwapOption;
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_client_command, try_handle_client_command};
    use crate::engine::types::team_t;
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::channels::TeamChatChannel;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        ChatEventDispatcher, ClientCommandDispatcher, EventDispatcher, EventDispatcherManager,
        EventDispatcherManagerMethods, EventDispatcherMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::{ReplacedGlobal, capturing_hook};
    use crate::python::{
        BLUE_TEAM_CHAT_CHANNEL, CHAT_CHANNEL, EVENT_DISPATCHERS, FREE_CHAT_CHANNEL,
        RED_TEAM_CHAT_CHANNEL, SPECTATOR_CHAT_CHANNEL, pyshinqlx_test_support,
    };
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_client_command_only(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "client_command"))
                .and_then(|client_command_dispatcher| {
                    client_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to client_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "cp \"asdf\"")
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", "cp \"asdf\"",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_client_command_with_no_event_dispatchers(
        _pyshinqlx_setup: (),
    ) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            EVENT_DISPATCHERS.store(None);

            let result = try_handle_client_command(py, 42, "cp \"asdf\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_client_command_only_when_dispatcher_returns_false(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .get_item(intern!(py, "client_command"))
                .and_then(|client_command_dispatcher| {
                    client_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to client_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_client_command_only_when_dispatcher_returns_other_client_command(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .get_item(intern!(py, "client_command"))
                .and_then(|client_command_dispatcher| {
                    client_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(py, &"quit"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to client_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "quit")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_msg_send(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            let _channel = ReplacedGlobal::new(&CHAT_CHANNEL, Some(channel.unbind()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "chat"))
                .and_then(|chat_dispatcher| {
                    chat_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get hook from capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say \"test with \"quotation marks\"\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "say \"test with 'quotation marks'\"")
            }),);
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", "test with 'quotation marks'", "_"),
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_msg_that_caused_panic(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            let _channel = ReplacedGlobal::new(&CHAT_CHANNEL, Some(channel.unbind()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "chat"))
                .and_then(|chat_dispatcher| {
                    chat_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get hook from capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result =
                try_handle_client_command(py, 42, "say \"bob: долбоеб ты оказывается)\"\n");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "say \"bob: долбоеб ты оказывается)\"")
            }),);
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", "bob: долбоеб ты оказывается)", "_"),
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_msg_with_no_chat_dispatcher(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            let _channel = ReplacedGlobal::new(&CHAT_CHANNEL, Some(channel.unbind()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say \"hi @all\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_msg_with_no_chat_channel(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let _channel = ReplacedGlobal::new(&CHAT_CHANNEL, None);

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say \"hi @all\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_msg_when_dispatcher_returns_false(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            let _channel = ReplacedGlobal::new(&CHAT_CHANNEL, Some(channel.unbind()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            event_dispatcher
                .get_item(intern!(py, "chat"))
                .and_then(|chat_dispatcher| {
                    chat_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say \"hi @all\"");
            assert!(result.is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[case(team_t::TEAM_FREE, "free", "free_chat", &FREE_CHAT_CHANNEL)]
    #[case(team_t::TEAM_RED, "red", "red_team_chat", &RED_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_BLUE, "blue", "blue_team_chat", &BLUE_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_SPECTATOR, "spectator", "spectator_chat", &SPECTATOR_CHAT_CHANNEL)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_team_msg_send(
        _pyshinqlx_setup: (),
        #[case] team: team_t,
        #[case] team_str: &str,
        #[case] team_name: &str,
        #[case] channel: &LazyLock<ArcSwapOption<Py<TeamChatChannel>>>,
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team.0, 0),
        );
        Python::attach(|py| {
            let py_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    team_str,
                    team_name,
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            channel.store(Some(py_channel.unbind().into()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "chat"))
                .and_then(|chat_dispatcher| {
                    chat_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get hook from capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result =
                try_handle_client_command(py, 42, "say_team \"test with \"quotation marks\"\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "say_team \"test with 'quotation marks'\"")
            }));
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", "test with 'quotation marks'", "_"),
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[case(team_t::TEAM_FREE, &FREE_CHAT_CHANNEL)]
    #[case(team_t::TEAM_RED, &RED_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_BLUE, &BLUE_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_SPECTATOR, &SPECTATOR_CHAT_CHANNEL)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_team_msg_with_no_team_channel(
        _pyshinqlx_setup: (),
        #[case] team: team_t,
        #[case] channel: &LazyLock<ArcSwapOption<Py<TeamChatChannel>>>,
    ) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team.0, 0),
        );
        Python::attach(|py| {
            channel.store(None);

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result =
                try_handle_client_command(py, 42, "say_team \"test with \"quotation marks\"\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case(team_t::TEAM_FREE, "free", "free_chat", &FREE_CHAT_CHANNEL)]
    #[case(team_t::TEAM_RED, "red", "red_team_chat", &RED_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_BLUE, "blue", "blue_team_chat", &BLUE_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_SPECTATOR, "spectator", "spectator_chat", &SPECTATOR_CHAT_CHANNEL)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_team_msg_with_no_chat_dispatcher(
        _pyshinqlx_setup: (),
        #[case] team: team_t,
        #[case] team_str: &str,
        #[case] team_name: &str,
        #[case] channel: &LazyLock<ArcSwapOption<Py<TeamChatChannel>>>,
    ) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team.0, 0),
        );
        Python::attach(|py| {
            let py_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    team_str,
                    team_name,
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            channel.store(Some(py_channel.unbind().into()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say_team \"hi @all\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case(team_t::TEAM_FREE, "free", "free_chat", &FREE_CHAT_CHANNEL)]
    #[case(team_t::TEAM_RED, "red", "red_team_chat", &RED_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_BLUE, "blue", "blue_team_chat", &BLUE_TEAM_CHAT_CHANNEL)]
    #[case(team_t::TEAM_SPECTATOR, "spectator", "spectator_chat", &SPECTATOR_CHAT_CHANNEL)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_client_command_for_team_msg_when_dispatcher_returns_false(
        _pyshinqlx_setup: (),
        #[case] team: team_t,
        #[case] team_str: &str,
        #[case] team_name: &str,
        #[case] channel: &LazyLock<ArcSwapOption<Py<TeamChatChannel>>>,
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team.0, 0),
        );
        Python::attach(|py| {
            let py_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    team_str,
                    team_name,
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("could not create TeamChatchannel in python");
            channel.store(Some(py_channel.unbind().into()));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("This should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                .expect("could not add client_command dispatcher");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ChatEventDispatcher>())
                .expect("could not add chat dispatcher");
            event_dispatcher
                .get_item(intern!(py, "chat"))
                .and_then(|chat_dispatcher| {
                    chat_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to chat dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_client_command(py, 42, "say_team \"hi @all\"");
            assert!(result.is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_client_command_with_no_event_dispatchers(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(
                    42,
                    crate::domain::players::CLIENT_ACTIVE,
                    r"\name\Mocked Player\sex\male",
                    1234,
                )
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        EVENT_DISPATCHERS.store(None);

        Python::attach(|py| {
            let result = handle_client_command(py, 42, "asdf");
            assert!(
                result
                    .cast_bound::<PyBool>(py)
                    .is_ok_and(|value| value.is_true())
            );
        });
    }
}

fn server_command_outcome(py: Python<'_>, client_id: i32, cmd: &str) -> PyResult<Outcome> {
    let server_command_dispatcher = EVENT_DISPATCHERS
        .load()
        .as_ref()
        .and_then(|event_dispatchers| {
            event_dispatchers
                .bind(py)
                .get_item(intern!(py, "server_command"))
                .ok()
        })
        .ok_or_else(|| {
            cold_path();
            PyEnvironmentError::new_err("could not get access to server command dispatcher")
        })?;

    let return_value = if server_command_dispatcher
        .cast::<EventDispatcher>()?
        .has_hooks()
    {
        let Ok(player) = (0..MAX_CLIENTS as i32)
            .find(|&id| id == client_id)
            .map_or(Ok(py.None().bind(py).to_owned()), |id| {
                Bound::new(py, Player::from_client_id(id, None)).map(Bound::into_any)
            })
        else {
            cold_path();
            return Ok(Outcome::Accepted);
        };

        Some(ServerCommandDispatcherMethods::dispatch(
            server_command_dispatcher.cast()?,
            &player,
            cmd,
        )?)
    } else {
        None
    };
    if return_value
        .as_ref()
        .is_some_and(|return_value| is_false(return_value))
    {
        return Ok(Outcome::Blocked);
    };

    let updated = return_value
        .as_ref()
        .and_then(|return_value| return_value.extract::<&str>().ok())
        .filter(|text| *text != cmd)
        .map(str::to_owned);
    Ok(Outcome::Unchanged.relative_to(updated, cmd))
}

#[cfg(test)]
fn try_handle_server_command<'py>(
    py: Python<'py>,
    client_id: i32,
    cmd: &str,
) -> PyResult<Bound<'py, PyAny>> {
    server_command_outcome(py, client_id, cmd).map(|outcome| outcome.into_py(py, cmd))
}

/// Passes a server command on to the event dispatcher, for the dispatcher of the engine.
pub(crate) fn handle_server_command_outcome(py: Python<'_>, client_id: i32, cmd: &str) -> Outcome {
    server_command_outcome(py, client_id, cmd).unwrap_or_else(|e| {
        log_exception(py, &e);
        Outcome::Accepted
    })
}

/// Handles commands sent by the server.
#[pyfunction]
pub(crate) fn handle_server_command(py: Python<'_>, client_id: i32, cmd: &str) -> Py<PyAny> {
    handle_server_command_outcome(py, client_id, cmd)
        .into_py(py, cmd)
        .unbind()
}

#[cfg(test)]
mod handle_server_command_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_server_command, try_handle_server_command};
    use crate::engine::types::team_t;
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, ServerCommandDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_server_command_without_hooks_does_not_build_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ServerCommandDispatcher>())
                .expect("could not add server command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_server_command(py, 42, "cs 700 \"value\"");

            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>()
                    .is_ok_and(|command| command == "cs 700 \"value\"")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_for_general_server_command(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ServerCommandDispatcher>())
                .expect("could not add server_command dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "server_command"))
                .and_then(|server_command_dispatcher| {
                    server_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to server_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_server_command(py, -1, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>()
                    .is_ok_and(|str_value| str_value == "cp \"asdf\"")
            }));
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (py.None(), "cp \"asdf\"",)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_for_dedicated_player_server_command(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(
                    42,
                    crate::domain::players::CLIENT_ACTIVE,
                    r"\name\Mocked Player\sex\male",
                    1234,
                )
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ServerCommandDispatcher>())
                .expect("could not add server_command dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "server_command"))
                .and_then(|server_command_dispatcher| {
                    server_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to server_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_server_command(py, 42, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>()
                    .is_ok_and(|str_value| str_value == "cp \"asdf\"")
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", "cp \"asdf\"",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_for_server_command_with_no_event_dispatcher(_pyshinqlx_setup: ()) {
        EVENT_DISPATCHERS.store(None);

        Python::attach(|py| {
            let result = try_handle_server_command(py, -1, "cp \"asdf\"");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_for_server_command_returning_false(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ServerCommandDispatcher>())
                .expect("could not add server_command dispatcher");
            event_dispatcher
                .get_item(intern!(py, "server_command"))
                .and_then(|server_command_dispatcher| {
                    server_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to server_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_server_command(py, -1, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_for_server_command_returning_other_string(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ServerCommandDispatcher>())
                .expect("could not add server_command dispatcher");
            event_dispatcher
                .get_item(intern!(py, "server_command"))
                .and_then(|server_command_dispatcher| {
                    server_command_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(py, &"quit"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to server_command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_server_command(py, -1, "cp \"asdf\"");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>()
                    .is_ok_and(|str_value| str_value == "quit")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_server_command_with_no_event_dispatchers(_pyshinqlx_setup: ()) {
        EVENT_DISPATCHERS.store(None);
        Python::attach(|py| {
            let result = handle_server_command(py, -1, "asdf");
            assert!(
                result
                    .cast_bound::<PyBool>(py)
                    .is_ok_and(|value| value.is_true())
            );
        });
    }
}

#[cfg(test)]
mod derived_event_handler_tests {
    use alloc::collections::BTreeMap;

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::type_object::PyTypeInfo;
    use rstest::rstest;

    use super::{
        handle_game_countdown, handle_map, handle_round_countdown, handle_round_start,
        handle_team_switch_attempt, handle_userinfo_change, handle_vote, handle_vote_called,
        handle_vote_ended, handle_vote_started, try_handle_game_countdown, try_handle_map,
        try_handle_round_countdown, try_handle_round_start, try_handle_team_switch_attempt,
        try_handle_userinfo_change, try_handle_vote, try_handle_vote_called, try_handle_vote_ended,
        try_handle_vote_started,
    };
    use crate::domain::game_events::{Team, TeamChoice, UserinfoDecision};
    use crate::engine::types::{CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_YES, team_t};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, GameCountdownDispatcher, MapDispatcher, RoundCountdownDispatcher,
        RoundStartDispatcher, TeamSwitchAttemptDispatcher, UserinfoDispatcher,
        VoteCalledDispatcher, VoteDispatcher, VoteEndedDispatcher, VoteStartedDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::{self, capturing_hook};
    use crate::test_prelude::*;

    fn mocked_engine() -> impl Sized {
        (
            replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1")),
            replace_players(
                MemoryPlayers::default()
                    .with_max_clients(64)
                    .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                    .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
            ),
        )
    }

    fn store_dispatcher<D: PyTypeInfo>(
        py: Python<'_>,
        event: &str,
        hook: Option<&Bound<'_, PyAny>>,
    ) {
        let manager =
            Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
        manager
            .add_dispatcher(&py.get_type::<D>())
            .expect("could not add dispatcher");
        if let Some(hook) = hook {
            manager
                .get_item(event)
                .and_then(|dispatcher| {
                    dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook("asdf", hook, CommandPriorities::PRI_NORMAL as i32)
                })
                .expect("could not add hook to dispatcher");
        }
        EVENT_DISPATCHERS.store(Some(manager.unbind().into()));
    }

    fn store_empty_dispatchers(py: Python<'_>) {
        let manager =
            Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
        EVENT_DISPATCHERS.store(Some(manager.unbind().into()));
    }

    fn hook_of<'py>(capturing: &Bound<'py, PyModule>) -> Bound<'py, PyAny> {
        capturing
            .getattr(intern!(capturing.py(), "hook"))
            .expect("could not get hook from capturing hook")
    }

    fn assert_called_with<'py>(
        capturing: &Bound<'py, PyModule>,
        args: impl pyo3::call::PyCallArgs<'py>,
    ) {
        assert!(
            capturing
                .call_method1(intern!(capturing.py(), "assert_called_with"), args)
                .is_ok()
        );
    }

    fn stopping_hook(py: Python<'_>) -> Bound<'_, PyAny> {
        pyshinqlx_test_support::python_function_returning(py, &(RET_STOP_EVENT as i32))
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_call_reaches_the_hooks_and_goes_on(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<VoteCalledDispatcher>(py, "vote_called", Some(&hook_of(&capturing)));

            assert!(try_handle_vote_called(py, 42, "map", "thunderstruck").is_ok_and(|go| go));
            assert_called_with(&capturing, ("_", "map", "thunderstruck"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_call_a_hook_stops_is_dropped(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_dispatcher::<VoteCalledDispatcher>(py, "vote_called", Some(&stopping_hook(py)));

            assert!(!handle_vote_called(py, 42, "map", "thunderstruck"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_call_without_its_dispatcher_fails_and_goes_on(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_empty_dispatchers(py);

            assert!(
                try_handle_vote_called(py, 42, "map", "thunderstruck")
                    .is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py))
            );
            assert!(handle_vote_called(py, 42, "map", "thunderstruck"));
        });
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_reaches_the_hooks_with_its_answer(_pyshinqlx_setup: (), #[case] yes: bool) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<VoteDispatcher>(py, "vote", Some(&hook_of(&capturing)));

            assert!(try_handle_vote(py, 42, yes).is_ok_and(|go| go));
            assert_called_with(&capturing, ("_", yes));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_a_hook_stops_is_dropped(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_dispatcher::<VoteDispatcher>(py, "vote", Some(&stopping_hook(py)));

            assert!(!handle_vote(py, 42, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_without_its_dispatcher_fails_and_goes_on(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_empty_dispatchers(py);

            assert!(
                try_handle_vote(py, 42, true)
                    .is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py))
            );
            assert!(handle_vote(py, 42, true));
        });
    }

    #[rstest]
    #[case(Team::Free, TeamChoice::Team(Team::Red), "free", "red")]
    #[case(Team::Red, TeamChoice::Team(Team::Blue), "red", "blue")]
    #[case(Team::Blue, TeamChoice::Team(Team::Spectator), "blue", "spectator")]
    #[case(Team::Spectator, TeamChoice::Any, "spectator", "any")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_team_switch_attempt_reaches_the_hooks_with_the_team_names(
        _pyshinqlx_setup: (),
        #[case] current: Team,
        #[case] target: TeamChoice,
        #[case] current_name: &str,
        #[case] target_name: &str,
    ) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<TeamSwitchAttemptDispatcher>(
                py,
                "team_switch_attempt",
                Some(&hook_of(&capturing)),
            );

            assert!(try_handle_team_switch_attempt(py, 42, current, target).is_ok_and(|go| go));
            assert_called_with(&capturing, ("_", current_name, target_name));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_team_switch_attempt_a_hook_stops_is_dropped(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_dispatcher::<TeamSwitchAttemptDispatcher>(
                py,
                "team_switch_attempt",
                Some(&stopping_hook(py)),
            );

            assert!(!handle_team_switch_attempt(
                py,
                42,
                Team::Red,
                TeamChoice::Team(Team::Blue)
            ));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_team_switch_attempt_without_its_dispatcher_fails_and_goes_on(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_empty_dispatchers(py);

            assert!(
                try_handle_team_switch_attempt(py, 42, Team::Red, TeamChoice::Any)
                    .is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py))
            );
            assert!(handle_team_switch_attempt(
                py,
                42,
                Team::Red,
                TeamChoice::Any
            ));
        });
    }

    fn changed_values() -> Vec<(String, String)> {
        vec![("name".to_owned(), "Anna".to_owned())]
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_userinfo_change_reaches_the_hooks_and_is_kept(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<UserinfoDispatcher>(py, "userinfo", Some(&hook_of(&capturing)));

            assert!(
                try_handle_userinfo_change(py, 42, &changed_values())
                    .is_ok_and(|decision| decision == UserinfoDecision::Keep)
            );
            assert_called_with(
                &capturing,
                (
                    "_",
                    BTreeMap::from([("name", "Anna")])
                        .into_pyobject(py)
                        .expect("could not build dict"),
                ),
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_userinfo_change_a_hook_stops_is_dropped(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_dispatcher::<UserinfoDispatcher>(py, "userinfo", Some(&stopping_hook(py)));

            assert_eq!(
                handle_userinfo_change(py, 42, &changed_values()),
                UserinfoDecision::Drop
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_hook_can_change_the_values_of_a_userinfo_change(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let replacing = pyshinqlx_test_support::python_function_returning(
                py,
                &BTreeMap::from([("name", "Berta"), ("rate", "25000")]),
            );
            store_dispatcher::<UserinfoDispatcher>(py, "userinfo", Some(&replacing));

            assert_eq!(
                handle_userinfo_change(py, 42, &changed_values()),
                UserinfoDecision::Update(vec![
                    ("name".to_owned(), "Berta".to_owned()),
                    ("rate".to_owned(), "25000".to_owned()),
                ])
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_userinfo_change_without_its_dispatcher_fails_and_is_kept(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_empty_dispatchers(py);

            assert!(
                try_handle_userinfo_change(py, 42, &changed_values())
                    .is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py))
            );
            assert_eq!(
                handle_userinfo_change(py, 42, &changed_values()),
                UserinfoDecision::Keep
            );
        });
    }

    #[rstest]
    #[case(Some(42), "map", "thunderstruck")]
    #[case(None, "shuffle", "")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_that_started_reaches_the_hooks(
        _pyshinqlx_setup: (),
        #[case] caller: Option<i32>,
        #[case] vote: &str,
        #[case] args: &str,
    ) {
        let _engine = mocked_engine();
        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default().with(CS_VOTE_STRING as u16, "map thunderstruck"),
        );
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<VoteStartedDispatcher>(
                py,
                "vote_started",
                Some(&hook_of(&capturing)),
            );

            assert!(try_handle_vote_started(py, caller, vote, args).is_ok());
            assert!(
                capturing
                    .call_method1(intern!(py, "assert_called_with"), ("_", vote, args))
                    .is_ok()
                    || capturing
                        .call_method1(intern!(py, "assert_called_with"), (vote, args))
                        .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_vote_that_ended_reaches_the_hooks_with_the_tally(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_VOTE_STRING as u16, "map thunderstruck")
                .with(CS_VOTE_YES as u16, "42")
                .with(CS_VOTE_NO as u16, "1"),
        );
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<VoteEndedDispatcher>(py, "vote_ended", Some(&hook_of(&capturing)));

            assert!(try_handle_vote_ended(py, true).is_ok());
            assert_called_with(&capturing, ((42, 1), "map", "thunderstruck", true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_game_countdown_reaches_the_hooks(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<GameCountdownDispatcher>(
                py,
                "game_countdown",
                Some(&hook_of(&capturing)),
            );

            assert!(try_handle_game_countdown(py).is_ok());
            assert_called_with(&capturing, ());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_round_countdown_and_a_round_start_reach_the_hooks_with_the_round(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let countdown = capturing_hook(py);
            store_dispatcher::<RoundCountdownDispatcher>(
                py,
                "round_countdown",
                Some(&hook_of(&countdown)),
            );
            assert!(try_handle_round_countdown(py, 3).is_ok());
            assert_called_with(&countdown, (3,));

            let start = capturing_hook(py);
            store_dispatcher::<RoundStartDispatcher>(py, "round_start", Some(&hook_of(&start)));
            assert!(try_handle_round_start(py, 4).is_ok());
            assert_called_with(&start, (4,));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_new_map_reaches_the_hooks_with_the_map_and_its_factory(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            let capturing = capturing_hook(py);
            store_dispatcher::<MapDispatcher>(py, "map", Some(&hook_of(&capturing)));

            assert!(try_handle_map(py, "campgrounds", "ca").is_ok());
            assert_called_with(&capturing, ("campgrounds", "ca"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_events_without_a_dispatcher_fail_and_are_only_logged(_pyshinqlx_setup: ()) {
        let _engine = mocked_engine();
        Python::attach(|py| {
            store_empty_dispatchers(py);

            let failed = |result: PyResult<()>| {
                result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py))
            };
            assert!(failed(try_handle_vote_started(py, Some(42), "map", "")));
            assert!(failed(try_handle_vote_ended(py, true)));
            assert!(failed(try_handle_game_countdown(py)));
            assert!(failed(try_handle_round_countdown(py, 1)));
            assert!(failed(try_handle_round_start(py, 1)));
            assert!(failed(try_handle_map(py, "campgrounds", "ca")));

            handle_vote_started(py, Some(42), "map", "");
            handle_vote_ended(py, true);
            handle_game_countdown(py);
            handle_round_countdown(py, 1);
            handle_round_start(py, 1);
            handle_map(py, "campgrounds", "ca");
        });
    }
}

fn try_run_frame_tasks(py: Python<'_>) -> PyResult<()> {
    py.import(intern!(py, "shinqlx"))
        .and_then(|shinqlx_module| shinqlx_module.getattr(intern!(py, "frame_tasks")))
        .and_then(|frame_tasks| {
            frame_tasks
                .call_method(
                    intern!(py, "run"),
                    (),
                    Some(&[(intern!(py, "blocking"), false)].into_py_dict(py)?),
                )
                .map(|_| ())
        })
}

fn try_handle_frame(py: Python<'_>) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::Frame.as_str()),
        "could not get access to frame dispatcher",
    )
    .and_then(|frame_dispatcher| {
        if !frame_dispatcher.cast::<EventDispatcher>()?.has_hooks() {
            return Ok(Ok(()));
        }

        FrameEventDispatcherMethods::dispatch(frame_dispatcher.cast()?).map(|_| Ok(()))
    })?
}

fn try_transfer_next_frame_tasks(py: Python<'_>) -> PyResult<()> {
    let shinqlx_module = py.import(intern!(py, "shinqlx"))?;
    let next_frame_tasks = shinqlx_module.getattr(intern!(py, "next_frame_tasks"))?;
    let frame_tasks = shinqlx_module.getattr(intern!(py, "frame_tasks"))?;

    while !next_frame_tasks
        .call_method0(intern!(py, "empty"))?
        .is_truthy()?
    {
        let (func, args, kwargs) = next_frame_tasks
            .call_method0(intern!(py, "get_nowait"))?
            .extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>, Bound<'_, PyAny>)>()?;
        frame_tasks.call_method1(intern!(py, "enter"), (0, 1, func, args, kwargs))?;
    }

    Ok(())
}

fn transfer_next_frame_tasks(py: Python<'_>) {
    try_transfer_next_frame_tasks(py).unwrap_or_else(|e| log_exception(py, &e));
}

/// This will be called every frame.
#[pyfunction]
pub(crate) fn handle_frame(py: Python<'_>) -> Option<bool> {
    while try_run_frame_tasks(py)
        .tap_err(|e| {
            log_exception(py, e);
        })
        .is_err()
    {}

    let return_value = try_handle_frame(py).map_or_else(
        |e| {
            log_exception(py, &e);
            Some(true)
        },
        |_| None,
    );

    transfer_next_frame_tasks(py);

    return_value
}

#[cfg(test)]
mod handle_frame_tests {

    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use pyo3::intern;
    use pyo3::types::{IntoPyDict, PyBool, PyDict, PyTuple};
    use rstest::rstest;

    use super::{handle_frame, transfer_next_frame_tasks, try_handle_frame, try_run_frame_tasks};
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{EventDispatcherManagerMethods, FrameEventDispatcher};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{
        EVENT_DISPATCHERS, EventDispatcher, EventDispatcherManager, EventDispatcherMethods,
    };
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_run_frame_tasks_with_no_pending_tasks(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks)]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            let result = try_run_frame_tasks(py);
            assert!(result.is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_run_frame_tasks_pending_task_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
def throws_exception():
    raise ValueError("stop calling me!")

for event in frame_tasks.queue:
    frame_tasks.cancel(event)

frame_tasks.enter(0, 1, throws_exception, (), {})
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks)]
                        .into_py_dict(py)
                        .expect("this shouöd not happen"),
                ),
            )
            .expect("this should not happend");

            let result = try_run_frame_tasks(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_run_frame_tasks_pending_task_succeeds(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)

frame_tasks.enter(0, 1, capturing_hook, ("asdf", 42), {})
"#,
                None,
                Some(
                    &[
                        ("frame_tasks", frame_tasks),
                        (
                            "capturing_hook",
                            capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                        ),
                    ]
                    .into_py_dict(py)
                    .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            let result = try_run_frame_tasks(py);
            assert!(result.is_ok());
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("asdf", 42,))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_frame_with_hook(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<FrameEventDispatcher>())
                .expect("could not add frame dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "frame"))
                .and_then(|frame_dispatcher| {
                    frame_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to frame dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_frame(py);
            assert!(result.is_ok());
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ())
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_frame_with_no_event_dispatchers(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            EVENT_DISPATCHERS.store(None);

            let result = try_handle_frame(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn transfer_next_frame_tasks_with_none_pending(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let next_frame_tasks = shinqlx_module
                .getattr(intern!(py, "next_frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
while not next_frame_tasks.empty():
    next_frame_tasks.get_nowait()
            "#,
                None,
                Some(
                    &[("next_frame_tasks", next_frame_tasks.to_owned())]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks.to_owned())]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            transfer_next_frame_tasks(py);
            assert!(
                frame_tasks
                    .call_method0(intern!(py, "empty"))
                    .is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .expect("this should not happen")
                            .is_true()
                    })
            );
            assert!(
                next_frame_tasks
                    .call_method0(intern!(py, "empty"))
                    .is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .expect("this should not happen")
                            .is_true()
                    })
            );
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks.to_owned())]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn transfer_next_frame_tasks_with_pending_tasks_for_next_frame(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let next_frame_tasks = shinqlx_module
                .getattr(intern!(py, "next_frame_tasks"))
                .expect("this should not happen");
            next_frame_tasks
                .call_method1(
                    intern!(py, "put_nowait"),
                    ((capturing_hook, PyTuple::empty(py), PyDict::new(py)),),
                )
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks.to_owned())]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            transfer_next_frame_tasks(py);
            assert!(
                frame_tasks
                    .call_method0(intern!(py, "empty"))
                    .is_ok_and(|value| {
                        !value
                            .cast::<PyBool>()
                            .expect("this should not happen")
                            .is_true()
                    })
            );
            assert!(
                next_frame_tasks
                    .call_method0(intern!(py, "empty"))
                    .is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .expect("this should not happen")
                            .is_true()
                    })
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn later_with_frames_runs_after_as_many_handled_frames(
        #[from(crate::python::pyshinqlx_setup_fixture::empty_frame_tasks)] _empty_frame_tasks: (),
    ) {
        Python::attach(|py| {
            py.run(
                cr#"
import shinqlx

calls = []

@shinqlx.later(frames=3)
def remember():
    calls.append(True)

@shinqlx.next_frame
def remember_next():
    calls.append("next")

remember()
remember_next()
"#,
                None,
                None,
            )
            .expect("could not defer the calls");

            let mut calls_after_frame = vec![];
            for _ in 0..4 {
                assert!(try_run_frame_tasks(py).is_ok());
                transfer_next_frame_tasks(py);
                let calls = py
                    .eval(c"len(calls)", None, None)
                    .and_then(|calls| calls.extract::<usize>())
                    .expect("could not count the calls");
                calls_after_frame.push(calls);
            }

            assert_eq!(calls_after_frame, vec![0, 1, 1, 2]);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_frame_when_frame_tasks_throws_exception(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
def throws_exception():
    raise ValueError("stop calling me!")

for event in frame_tasks.queue:
    frame_tasks.cancel(event)

frame_tasks.enter(0, 1, throws_exception, (), {})
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks)]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<FrameEventDispatcher>())
                .expect("could not add frame dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "frame"))
                .and_then(|frame_dispatcher| {
                    frame_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to frame dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = handle_frame(py);
            assert!(result.is_none());
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ())
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_frame_when_frame_handler_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let frame_tasks = shinqlx_module
                .getattr(intern!(py, "frame_tasks"))
                .expect("this should not happen");
            py.run(
                cr#"
for event in frame_tasks.queue:
    frame_tasks.cancel(event)
"#,
                None,
                Some(
                    &[("frame_tasks", frame_tasks)]
                        .into_py_dict(py)
                        .expect("this should not happen"),
                ),
            )
            .expect("this should not happend");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this shold not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<FrameEventDispatcher>())
                .expect("could not add frame dispatcher");
            EVENT_DISPATCHERS.store(None);

            let result = handle_frame(py);
            assert!(result.is_some_and(|value| value));
        });
    }
}

pub(crate) static IS_FIRST_GAME: AtomicBool = AtomicBool::new(true);

/// Sets Python up for the first game, which the plugins need before they hear anything about it.
fn late_init_once<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyModule>> {
    let shinqlx_module = py.import(intern!(py, "shinqlx"))?;
    if IS_FIRST_GAME.load(Ordering::Acquire) {
        late_init(&shinqlx_module)?;
        IS_FIRST_GAME.store(false, Ordering::Release);
    }
    Ok(shinqlx_module)
}

fn try_handle_map(py: Python<'_>, mapname: &str, factory: &str) -> PyResult<()> {
    late_init_once(py)?;
    event_dispatcher(
        py,
        intern!(py, EventName::Map.as_str()),
        "could not get access to map dispatcher",
    )
    .and_then(|map_dispatcher| {
        MapDispatcherMethods::dispatch(map_dispatcher.cast()?, mapname, factory)
    })?;
    Ok(())
}

/// A new map is loaded.
pub(crate) fn handle_map(py: Python<'_>, mapname: &str, factory: &str) {
    if let Err(e) = try_handle_map(py, mapname, factory) {
        cold_path();
        log_exception(py, &e);
    }
}

fn try_handle_new_game(py: Python<'_>) -> PyResult<()> {
    let shinqlx_module = late_init_once(py)?;

    set_map_subtitles(&shinqlx_module)?;

    event_dispatcher(
        py,
        intern!(py, EventName::NewGame.as_str()),
        "could not get access to new game dispatcher",
    )
    .and_then(|new_game_dispatcher| {
        NewGameDispatcherMethods::dispatch(new_game_dispatcher.cast()?)
    })?;

    Ok(())
}

/// This handler is called whenever a new game is initialized.
#[pyfunction]
pub(crate) fn handle_new_game(
    py: Python<'_>,
    #[allow(unused_variables, reason = "kept for the signature of minqlx")] is_restart: bool,
) -> Option<bool> {
    match try_handle_new_game(py).tap_err(|e| {
        cold_path();
        log_exception(py, e);
    }) {
        Err(_) => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod handle_new_game_tests {

    use core::sync::atomic::Ordering;

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use rstest::rstest;

    use super::{IS_FIRST_GAME, handle_new_game, try_handle_new_game};
    use crate::engine::types::{CS_AUTHOR, CS_AUTHOR2, CS_MESSAGE};
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, NewGameDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::*;
    use crate::python::{EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_new_game_when_game_restarted_stores_map_titles_and_authors(_pyshinqlx_setup: ()) {
        IS_FIRST_GAME.store(false, Ordering::Release);

        let configstrings = MemoryConfigstrings::default()
            .with(CS_MESSAGE as u16, "thunderstruck")
            .with(CS_AUTHOR as u16, "Till 'Firestarter' Merker")
            .with(CS_AUTHOR2 as u16, "None");
        let _configstrings = replace_configstrings(configstrings.clone());
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<NewGameDispatcher>())
                .expect("could not add new_game dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_new_game(py);
            assert!(result.is_ok());

            assert!(configstrings.get(CS_AUTHOR as u16).is_ok_and(|value| {
                value.starts_with("Till 'Firestarter' Merker")
                    && value.contains(" - Running shinqlx ")
                    && value.contains(" with plugins ")
            }));
            assert!(configstrings.get(CS_AUTHOR2 as u16).is_ok_and(|value| {
                value.starts_with("None")
                    && value.ends_with(
                        " - Check ^6https://github.com/mgaertne/shinqlx^7 for more details.",
                    )
            }));
            let pyshinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            assert!(
                pyshinqlx_module
                    .getattr(intern!(py, "_map_title"))
                    .and_then(|value| value.extract::<String>())
                    .is_ok_and(|str_value| str_value == "thunderstruck")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_new_game_when_game_restarted_invokes_new_game_dispatcher(_pyshinqlx_setup: ()) {
        IS_FIRST_GAME.store(false, Ordering::Release);

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_MESSAGE as u16, "")
                .with(CS_AUTHOR as u16, "")
                .with(CS_AUTHOR2 as u16, ""),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<NewGameDispatcher>())
                .expect("could not add new_game dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "new_game"))
                .and_then(|new_game_dispatcher| {
                    new_game_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to new_game dispatcher");
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_new_game(py);
            assert!(result.is_ok());

            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ())
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_new_game_when_game_restarted_with_missing_new_game_dispatcher(
        _pyshinqlx_setup: (),
    ) {
        IS_FIRST_GAME.store(false, Ordering::Release);

        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_MESSAGE as u16, "")
                .with(CS_AUTHOR as u16, "")
                .with(CS_AUTHOR2 as u16, ""),
        );
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_new_game(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    static TEMP_DIR: std::sync::LazyLock<tempfile::TempDir> = std::sync::LazyLock::new(|| {
        tempfile::Builder::new()
            .tempdir()
            .expect("this should not happen")
    });

    #[rstest]
    #[cfg(feature = "zmq-stats")]
    #[cfg_attr(any(miri, target_os = "macos"), ignore)]
    #[serial]
    fn try_handle_new_game_when_first_game_with_zmq_enabled(_pyshinqlx_setup: ()) {
        let temp_path = TEMP_DIR.path().to_string_lossy().to_string();
        let _cvars = replace_cvars(
            MemoryCvars::default()
                .with("zmq_stats_enable", "1")
                .with("qlx_pluginsPath", &temp_path)
                .with("fs_homepath", &temp_path),
        );
        IS_FIRST_GAME.store(true, Ordering::Release);

        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_MESSAGE as u16, "")
                .with(CS_AUTHOR as u16, "")
                .with(CS_AUTHOR2 as u16, ""),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<NewGameDispatcher>())
                .expect("could not add new_game dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_new_game(py);
            let _ = py
                .import(intern!(py, "shinqlx"))
                .and_then(|module| module.setattr(intern!(py, "_stats"), py.None()));
            assert!(result.is_ok());

            assert!(!IS_FIRST_GAME.load(Ordering::Acquire));
        });
    }

    #[rstest]
    #[cfg_attr(any(miri, target_os = "macos"), ignore)]
    #[serial]
    fn try_handle_new_game_when_first_game(_pyshinqlx_setup: ()) {
        let temp_path = TEMP_DIR.path().to_string_lossy().to_string();
        let _cvars = replace_cvars(
            MemoryCvars::default()
                .with("zmq_stats_enable", "0")
                .with("qlx_pluginsPath", &temp_path)
                .with("fs_homepath", &temp_path),
        );
        IS_FIRST_GAME.store(true, Ordering::Release);

        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_MESSAGE as u16, "")
                .with(CS_AUTHOR as u16, "")
                .with(CS_AUTHOR2 as u16, ""),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<NewGameDispatcher>())
                .expect("could not add new_game dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_new_game(py);
            let _ = py
                .import(intern!(py, "shinqlx"))
                .and_then(|module| module.setattr(intern!(py, "_stats"), py.None()));
            assert!(result.is_ok());

            assert!(!IS_FIRST_GAME.load(Ordering::Acquire));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_new_game_when_game_restarted_with_missing_new_game_dispatcher(_pyshinqlx_setup: ()) {
        EVENT_DISPATCHERS.store(None);

        IS_FIRST_GAME.store(false, Ordering::Release);

        Python::attach(|py| {
            let result = handle_new_game(py, true);
            assert!(result.is_some_and(|value| value));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_new_game_when_dispatcher_returns_ok(_pyshinqlx_setup: ()) {
        IS_FIRST_GAME.store(false, Ordering::Release);

        let _configstrings = replace_configstrings(
            MemoryConfigstrings::default()
                .with(CS_MESSAGE as u16, "")
                .with(CS_AUTHOR as u16, "")
                .with(CS_AUTHOR2 as u16, ""),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<NewGameDispatcher>())
                .expect("could not add new_game dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = handle_new_game(py, true);
            assert!(result.is_none());
        });
    }
}

fn set_configstring_outcome(py: Python<'_>, index: u32, value: &str) -> PyResult<Outcome> {
    let result = event_dispatcher(
        py,
        intern!(py, EventName::SetConfigstring.as_str()),
        "could not get access to set configstring dispatcher",
    )
    .and_then(|set_configstring_dispatcher| {
        if !set_configstring_dispatcher
            .cast::<EventDispatcher>()?
            .has_hooks()
        {
            return Ok(None);
        }

        SetConfigstringDispatcherMethods::dispatch(
            set_configstring_dispatcher.cast()?,
            index,
            value,
        )
        .map(Some)
    })?;

    if result
        .as_ref()
        .is_some_and(|result_value| is_false(result_value))
    {
        return Ok(Outcome::Blocked);
    }

    let updated = result
        .and_then(|result_value| result_value.extract::<String>().ok())
        .filter(|text| text != value);
    Ok(Outcome::Unchanged.relative_to(updated, value))
}

#[cfg(test)]
fn try_handle_set_configstring(py: Python<'_>, index: u32, value: &str) -> PyResult<Py<PyAny>> {
    set_configstring_outcome(py, index, value).map(|outcome| outcome.into_py(py, value).unbind())
}

/// Passes a configstring on to the event dispatcher, for the dispatcher of the engine.
pub(crate) fn handle_set_configstring_outcome(py: Python<'_>, index: u32, value: &str) -> Outcome {
    set_configstring_outcome(py, index, value).unwrap_or_else(|e| {
        log_exception(py, &e);
        Outcome::Accepted
    })
}

/// Called whenever the server tries to set a configstring.
#[pyfunction]
pub(crate) fn handle_set_configstring(py: Python<'_>, index: u32, value: &str) -> Py<PyAny> {
    handle_set_configstring_outcome(py, index, value)
        .into_py(py, value)
        .unbind()
}

#[cfg(test)]
mod handle_set_configstring_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_set_configstring, try_handle_set_configstring};
    use crate::engine::types::{CS_ALLREADY_TIME, CS_AUTHOR};
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, SetConfigstringDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_set_configstring_forwards_to_python(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<SetConfigstringDispatcher>())
                .expect("could not add set_configstring dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "set_configstring"))
                .and_then(|set_configstring_dispatcher| {
                    set_configstring_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to set_configstring dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_set_configstring(py, CS_AUTHOR, "ShiN0");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "ShiN0")
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), (CS_AUTHOR, "ShiN0"))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_set_configstring_when_dispatcher_returns_false(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<SetConfigstringDispatcher>())
                .expect("could not add set_configstring dispatcher");
            event_dispatcher
                .get_item(intern!(py, "set_configstring"))
                .and_then(|set_configstring_dispatcher| {
                    set_configstring_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to set_configstring dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_set_configstring(py, CS_AUTHOR, "ShiN0");
            assert!(result.is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_set_configstring_when_dispatcher_is_missing(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_set_configstring(py, CS_AUTHOR, "ShiN0");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_set_configstring_when_dispatcher_returns_other_value(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<SetConfigstringDispatcher>())
                .expect("could not add set_configstring dispatcher");
            event_dispatcher
                .get_item(intern!(py, "set_configstring"))
                .and_then(|set_configstring_dispatcher| {
                    set_configstring_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(py, &"quit"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to set_configstring dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_set_configstring(py, CS_AUTHOR, "ShiN0");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "quit")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_set_configstring_with_no_event_dispatchers(_pyshinqlx_setup: ()) {
        EVENT_DISPATCHERS.store(None);

        Python::attach(|py| {
            let result = handle_set_configstring(py, CS_ALLREADY_TIME, "42");
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_player_connect(py: Python<'_>, client_id: i32, _is_bot: bool) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::PlayerConnect.as_str()),
        "could not get access to player connect dispatcher",
    )
    .and_then(|player_connect_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        PlayerConnectDispatcherMethods::dispatch(
            player_connect_dispatcher.cast()?,
            &Bound::new(py, player)?,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player tries to connect.
#[pyfunction]
pub(crate) fn handle_player_connect(py: Python<'_>, client_id: i32, is_bot: bool) -> Py<PyAny> {
    try_handle_player_connect(py, client_id, is_bot).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_player_connect_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_player_connect, try_handle_player_connect};
    use crate::engine::types::team_t;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, PlayerConnectDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_connect_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<PlayerConnectDispatcher>())
                .expect("could not add player_connect dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "player_connect"))
                .and_then(|player_connect_dispatcher| {
                    player_connect_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to player_connect dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_player_connect(py, 42, false);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_connect_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_player_connect(py, 42, false);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_connect_when_dispatcher_returns_other_string(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<PlayerConnectDispatcher>())
                .expect("could not add player_connect dispatcher");
            event_dispatcher
                .get_item(intern!(py, "player_connect"))
                .and_then(|player_connect_dispatcher| {
                    player_connect_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(py, &"quit"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to player_connect dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_player_connect(py, 42, false);
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "quit")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_player_connect_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_player_connect(py, 42, false);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_player_loaded(py: Python<'_>, client_id: i32) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::PlayerLoaded.as_str()),
        "could not get access to player loaded dispatcher",
    )
    .and_then(|player_loaded_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        PlayerLoadedDispatcherMethods::dispatch(
            player_loaded_dispatcher.cast()?,
            &Bound::new(py, player)?,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player has connected and finished loading.
#[pyfunction]
pub(crate) fn handle_player_loaded(py: Python<'_>, client_id: i32) -> Py<PyAny> {
    try_handle_player_loaded(py, client_id).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_player_loaded_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_player_loaded, try_handle_player_loaded};
    use crate::engine::types::team_t;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, PlayerLoadedDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_loaded_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<PlayerLoadedDispatcher>())
                .expect("could not add client_loaded dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "player_loaded"))
                .and_then(|player_loaded_dispatcher| {
                    player_loaded_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to player_loaded dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_player_loaded(py, 42);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_loaded_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_player_loaded(py, 42);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_player_loaded_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_player_loaded(py, 42);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_player_disconnect(
    py: Python<'_>,
    client_id: i32,
    reason: Option<String>,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::PlayerDisconnect.as_str()),
        "could not get access to player disconnect dispatcher",
    )
    .and_then(|player_disconnect_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        PlayerDisconnectDispatcherMethods::dispatch(
            player_disconnect_dispatcher.cast()?,
            &Bound::new(py, player)?,
            &reason.into_bound_py_any(py)?,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player disconnects.
#[pyfunction]
#[pyo3(signature = (client_id, reason=None), text_signature = "(client_id, reason=None)")]
pub(crate) fn handle_player_disconnect(
    py: Python<'_>,
    client_id: i32,
    reason: Option<String>,
) -> Py<PyAny> {
    try_handle_player_disconnect(py, client_id, reason).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_player_disconnect_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_player_disconnect, try_handle_player_disconnect};
    use crate::engine::types::team_t;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, PlayerDisconnectDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_disconnect_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<PlayerDisconnectDispatcher>())
                .expect("could not add player_disconnect dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "player_disconnect"))
                .and_then(|player_disconnect_dispatcher| {
                    player_disconnect_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to player_disconnect dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_player_disconnect(py, 42, None);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", "_"))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_disconnect_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_player_disconnect(py, 42, Some("disconnected".into()));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_player_disconnect_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_player_disconnect(py, 42, None);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_player_spawn(py: Python<'_>, client_id: i32) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::PlayerSpawn.as_str()),
        "could not get access to player spawn dispatcher",
    )
    .and_then(|player_spawn_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        PlayerSpawnDispatcherMethods::dispatch(
            player_spawn_dispatcher.cast()?,
            &Bound::new(py, player)?,
        )
        .map(|value| value.unbind())
    })
}

/// Called when a player spawns.
#[pyfunction]
pub(crate) fn handle_player_spawn(py: Python<'_>, client_id: i32) -> Py<PyAny> {
    try_handle_player_spawn(py, client_id).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_player_spawn_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_player_spawn, try_handle_player_spawn};
    use crate::engine::types::team_t;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, PlayerSpawnDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_spawn_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<PlayerSpawnDispatcher>())
                .expect("could not add player_spawn dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "player_spawn"))
                .and_then(|player_spawn_dispatcher| {
                    player_spawn_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to player_spawn dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_player_spawn(py, 42);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_player_spawn_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_player_spawn(py, 42);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_player_spawn_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_player_spawn(py, 42);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_cvar_changed(
    py: Python<'_>,
    cvar_name: &str,
    old_value: &str,
    new_value: &str,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::CvarChanged.as_str()),
        "could not get access to cvar changed dispatcher",
    )
    .and_then(|cvar_changed_dispatcher| {
        CvarChangedDispatcherMethods::dispatch(
            cvar_changed_dispatcher.cast()?,
            cvar_name,
            old_value,
            new_value,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever the value of a cvar changed.
#[pyfunction]
pub(crate) fn handle_cvar_changed(
    py: Python<'_>,
    cvar_name: &str,
    old_value: &str,
    new_value: &str,
) -> Py<PyAny> {
    try_handle_cvar_changed(py, cvar_name, old_value, new_value).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_cvar_changed_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::try_handle_cvar_changed;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_cvar_changed_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_cvar_changed(py, "sv_hostname", "old", "new");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

fn try_handle_weapon_fired(py: Python<'_>, client_id: i32, weapon: i32) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::WeaponFired.as_str()),
        "could not get access to weapon fired dispatcher",
    )
    .and_then(|weapon_fired_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        WeaponFiredDispatcherMethods::dispatch(
            weapon_fired_dispatcher.cast()?,
            &Bound::new(py, player)?,
            weapon,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player fires a weapon.
#[pyfunction]
pub(crate) fn handle_weapon_fired(py: Python<'_>, client_id: i32, weapon: i32) -> Py<PyAny> {
    try_handle_weapon_fired(py, client_id, weapon).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_weapon_fired_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::try_handle_weapon_fired;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_weapon_fired_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_weapon_fired(py, 42, 5);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

fn try_handle_objective(
    py: Python<'_>,
    client_id: i32,
    kind: &str,
    count: i32,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::Objective.as_str()),
        "could not get access to objective dispatcher",
    )
    .and_then(|objective_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        ObjectiveDispatcherMethods::dispatch(
            objective_dispatcher.cast()?,
            &Bound::new(py, player)?,
            kind,
            count,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player scores an objective of a team mode.
#[pyfunction]
pub(crate) fn handle_objective(
    py: Python<'_>,
    client_id: i32,
    kind: &str,
    count: i32,
) -> Py<PyAny> {
    try_handle_objective(py, client_id, kind, count).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_objective_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::try_handle_objective;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_objective_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_objective(py, 42, "capture", 1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

fn try_handle_medal(
    py: Python<'_>,
    client_id: i32,
    medal: &str,
    total: i32,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::Medal.as_str()),
        "could not get access to medal dispatcher",
    )
    .and_then(|medal_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        MedalDispatcherMethods::dispatch(
            medal_dispatcher.cast()?,
            &Bound::new(py, player)?,
            medal,
            total,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player is awarded a medal.
#[pyfunction]
pub(crate) fn handle_medal(py: Python<'_>, client_id: i32, medal: &str, total: i32) -> Py<PyAny> {
    try_handle_medal(py, client_id, medal, total).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_medal_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::try_handle_medal;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_medal_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_medal(py, 42, "IMPRESSIVE", 1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

/// The name of the flag of the team number the game module passes to its stats event.
fn flag_team_name(team: i32) -> &'static str {
    match team {
        1 => "red",
        2 => "blue",
        _ => "neutral",
    }
}

/// The name of the flag state the game module passes to its stats event, where 3 and 4 count as taken too.
fn flag_status_name(status: i32) -> &'static str {
    match status {
        0 => "at_base",
        2 => "dropped",
        _ => "taken",
    }
}

fn try_handle_flag_status(
    py: Python<'_>,
    team: i32,
    status: i32,
    carrier_id: Option<i32>,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::FlagStatus.as_str()),
        "could not get access to flag status dispatcher",
    )
    .and_then(|flag_status_dispatcher| {
        let carrier = carrier_id
            .map(|client_id| Bound::new(py, Player::from_client_id(client_id, None)))
            .transpose()?;

        FlagStatusDispatcherMethods::dispatch(
            flag_status_dispatcher.cast()?,
            flag_team_name(team),
            flag_status_name(status),
            carrier.as_ref(),
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a flag changes its state.
#[pyfunction]
pub(crate) fn handle_flag_status(
    py: Python<'_>,
    team: i32,
    status: i32,
    carrier_id: Option<i32>,
) -> Py<PyAny> {
    try_handle_flag_status(py, team, status, carrier_id).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_flag_status_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::{flag_status_name, flag_team_name, try_handle_flag_status};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[case(1, "red")]
    #[case(2, "blue")]
    #[case(3, "neutral")]
    fn flag_team_names(#[case] team: i32, #[case] expected: &str) {
        assert_eq!(flag_team_name(team), expected);
    }

    #[rstest]
    #[case(0, "at_base")]
    #[case(1, "taken")]
    #[case(2, "dropped")]
    #[case(3, "taken")]
    #[case(4, "taken")]
    fn flag_status_names(#[case] status: i32, #[case] expected: &str) {
        assert_eq!(flag_status_name(status), expected);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_flag_status_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_flag_status(py, 1, 1, Some(42));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

fn try_handle_item_pickup(
    py: Python<'_>,
    client_id: i32,
    entity_id: i32,
    classname: &str,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::ItemPickup.as_str()),
        "could not get access to item pickup dispatcher",
    )
    .and_then(|item_pickup_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        ItemPickupDispatcherMethods::dispatch(
            item_pickup_dispatcher.cast()?,
            &Bound::new(py, player)?,
            entity_id,
            classname,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player has picked an item up.
#[pyfunction]
pub(crate) fn handle_item_pickup(
    py: Python<'_>,
    client_id: i32,
    entity_id: i32,
    classname: &str,
) -> Py<PyAny> {
    try_handle_item_pickup(py, client_id, entity_id, classname).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_item_pickup_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_item_pickup, try_handle_item_pickup};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_item_pickup_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_item_pickup(py, 42, 100, "item_armor_body");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_item_pickup_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_item_pickup(py, 42, 100, "item_armor_body");
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_catalog_ready(py: Python<'_>) -> PyResult<()> {
    event_dispatcher(
        py,
        intern!(py, EventName::CatalogReady.as_str()),
        "could not get access to catalog ready dispatcher",
    )
    .and_then(|catalog_ready_dispatcher| {
        CatalogReadyDispatcherMethods::dispatch(catalog_ready_dispatcher.cast()?)
    })?;

    Ok(())
}

/// This will be called whenever a scan of the maps has finished and its catalog can be read.
#[pyfunction]
pub(crate) fn handle_catalog_ready(py: Python<'_>) -> Option<bool> {
    match try_handle_catalog_ready(py).tap_err(|e| {
        cold_path();
        log_exception(py, e);
    }) {
        Err(_) => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod handle_catalog_ready_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::PyModule;
    use rstest::rstest;

    use super::{handle_catalog_ready, try_handle_catalog_ready};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        CatalogReadyDispatcher, EventDispatcher, EventDispatcherManager,
        EventDispatcherManagerMethods, EventDispatcherMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_catalog_ready_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_catalog_ready(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_catalog_ready_when_the_dispatcher_is_missing_reports_the_failure(
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            assert_eq!(handle_catalog_ready(py), Some(true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_catalog_ready_calls_the_hooks_of_the_plugins(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let manager = Bound::new(py, EventDispatcherManager::default())
                .expect("could not create event dispatcher manager in python");
            EventDispatcherManagerMethods::add_dispatcher(
                &manager,
                &py.get_type::<CatalogReadyDispatcher>(),
            )
            .expect("could not add the dispatcher");
            let hook = PyModule::from_code(
                py,
                c"
calls = []

def hook():
    calls.append(True)
",
                c"",
                c"",
            )
            .expect("this should not happen");
            EventDispatcherManagerMethods::__getitem__(&manager, "catalog_ready")
                .and_then(|dispatcher| {
                    EventDispatcherMethods::add_hook(
                        dispatcher.cast::<EventDispatcher>()?,
                        "test_plugin",
                        &hook.getattr("hook")?,
                        CommandPriorities::PRI_NORMAL as i32,
                    )
                })
                .expect("could not add the hook");
            EVENT_DISPATCHERS.store(Some(manager.unbind().into()));

            assert_eq!(handle_catalog_ready(py), None);

            let calls = hook.getattr("calls").and_then(|calls| calls.len());
            assert_eq!(calls.expect("a list"), 1);
        });
    }
}

fn try_handle_map_change_attempt(
    py: Python<'_>,
    mapname: &str,
    factory: Option<&str>,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::MapChangeAttempt.as_str()),
        "could not get access to map change dispatcher",
    )
    .and_then(|map_change_attempt_dispatcher| {
        MapChangeAttemptDispatcherMethods::dispatch(
            map_change_attempt_dispatcher.cast()?,
            mapname,
            factory,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever the server is told to change the map, before the engine looks for the map.
#[pyfunction]
#[pyo3(signature = (mapname, factory=None))]
pub(crate) fn handle_map_change_attempt(
    py: Python<'_>,
    mapname: &str,
    factory: Option<&str>,
) -> Py<PyAny> {
    try_handle_map_change_attempt(py, mapname, factory).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_map_change_attempt_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_map_change_attempt, try_handle_map_change_attempt};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_map_change_attempt_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_map_change_attempt(py, "thunderstruck", None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_map_change_attempt_when_dispatcher_throws_exception_lets_the_map_change_pass(
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_map_change_attempt(py, "thunderstruck", Some("ffa"));
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_item_touch(
    py: Python<'_>,
    client_id: i32,
    entity_id: i32,
    classname: &str,
) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::ItemTouch.as_str()),
        "could not get access to item touch dispatcher",
    )
    .and_then(|item_touch_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        ItemTouchDispatcherMethods::dispatch(
            item_touch_dispatcher.cast()?,
            &Bound::new(py, player)?,
            entity_id,
            classname,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player touches an item, before the game decides whether the player picks it up.
#[pyfunction]
pub(crate) fn handle_item_touch(
    py: Python<'_>,
    client_id: i32,
    entity_id: i32,
    classname: &str,
) -> Py<PyAny> {
    try_handle_item_touch(py, client_id, entity_id, classname).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_item_touch_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_item_touch, try_handle_item_touch};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::events::EventDispatcherManager;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_item_touch_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_item_touch(py, 42, 100, "item_armor_body");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_item_touch_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_item_touch(py, 42, 100, "item_armor_body");
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_kamikaze_use(py: Python<'_>, client_id: i32) -> PyResult<Py<PyAny>> {
    event_dispatcher(
        py,
        intern!(py, EventName::KamikazeUse.as_str()),
        "could not get access to kamikaze use dispatcher",
    )
    .and_then(|kamikaze_use_dispatcher| {
        let player = Player::from_client_id(client_id, None);

        KamikazeUseDispatcherMethods::dispatch(
            kamikaze_use_dispatcher.cast()?,
            &Bound::new(py, player)?,
        )
        .map(|value| value.unbind())
    })
}

/// This will be called whenever a player uses the kamikaze item.
#[pyfunction]
pub(crate) fn handle_kamikaze_use(py: Python<'_>, client_id: i32) -> Py<PyAny> {
    try_handle_kamikaze_use(py, client_id).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_kamikaze_use_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_kamikaze_use, try_handle_kamikaze_use};
    use crate::engine::types::team_t;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, KamikazeUseDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_kamikaze_use_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<KamikazeUseDispatcher>())
                .expect("could not add kamikaze_use dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "kamikaze_use"))
                .and_then(|kamikaze_use_dispatcher| {
                    kamikaze_use_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to kamikaze_use dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_kamikaze_use(py, 42);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_kamikaze_use_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_kamikaze_use(py, 42);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_kamikaze_use_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_kamikaze_use(py, 42);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_kamikaze_explode(
    py: Python<'_>,
    client_id: i32,
    is_used_on_demand: bool,
) -> PyResult<Py<PyAny>> {
    let player = Player::from_client_id(client_id, None);

    let Some(kamikaze_explode_dispatcher) =
        EVENT_DISPATCHERS
            .load()
            .as_ref()
            .and_then(|event_dispatchers| {
                event_dispatchers
                    .bind(py)
                    .get_item(intern!(py, "kamikaze_explode"))
                    .ok()
            })
    else {
        cold_path();
        return Err(PyEnvironmentError::new_err(
            "could not get access to kamikaze explode dispatcher",
        ));
    };

    KamikazeExplodeDispatcherMethods::dispatch(
        kamikaze_explode_dispatcher.cast()?,
        &Bound::new(py, player)?,
        is_used_on_demand,
    )
    .map(|value| value.unbind())
}

/// This will be called whenever a kamikaze explodes.
#[pyfunction]
pub(crate) fn handle_kamikaze_explode(
    py: Python<'_>,
    client_id: i32,
    is_used_on_demand: bool,
) -> Py<PyAny> {
    try_handle_kamikaze_explode(py, client_id, is_used_on_demand).unwrap_or_else(|e| {
        log_exception(py, &e);
        PyBool::new(py, true).to_owned().into_any().unbind()
    })
}

#[cfg(test)]
mod handle_kamikaze_explode_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{handle_kamikaze_explode, try_handle_kamikaze_explode};
    use crate::engine::types::team_t;
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, KamikazeExplodeDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_kamikaze_explode_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<KamikazeExplodeDispatcher>())
                .expect("could not add kamikaze_explode dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "kamikaze_explode"))
                .and_then(|kamikaze_explode_dispatcher| {
                    kamikaze_explode_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to kamikaze_explode dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_kamikaze_explode(py, 42, false);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", false))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_kamikaze_explode_used_on_demand_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<KamikazeExplodeDispatcher>())
                .expect("could not add kamikaze_explode dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "kamikaze_explode"))
                .and_then(|kamikaze_explode_dispatcher| {
                    kamikaze_explode_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to kamikaze_explode dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_kamikaze_explode(py, 42, true);
            assert!(result.as_ref().is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", true))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_kamikaze_explode_with_no_dispatcher(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_kamikaze_explode(py, 42, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_kamikaze_explode_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_kamikaze_explode(py, 42, false);
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

fn try_handle_damage(
    py: Python<'_>,
    target_id: i32,
    attacker_id: Option<i32>,
    damage: i32,
    dflags: i32,
    means_of_death: i32,
) -> PyResult<Option<bool>> {
    event_dispatcher(
        py,
        intern!(py, EventName::Damage.as_str()),
        "could not get access to damage dispatcher",
    )
    .and_then(|damage_dispatcher| {
        if !damage_dispatcher.cast::<EventDispatcher>()?.has_hooks() {
            return Ok(None);
        }

        let target_player = if (0..MAX_CLIENTS as i32).contains(&target_id) {
            Bound::new(py, Player::from_client_id(target_id, None))?.into_any()
        } else {
            PyInt::new(py, target_id).into_any()
        };

        let attacker_player = attacker_id.and_then(|attacker_id| {
            if (0..MAX_CLIENTS as i32).contains(&attacker_id) {
                Bound::new(py, Player::from_client_id(attacker_id, None))
                    .map(|py_player| py_player.into_any())
                    .ok()
            } else {
                attacker_id.into_bound_py_any(py).ok()
            }
        });

        DamageDispatcherMethods::dispatch(
            damage_dispatcher.cast()?,
            &target_player,
            &attacker_player.unwrap_or(py.None().bind(py).to_owned()),
            damage,
            dflags,
            means_of_death,
        )
        .map(|_| None)
    })
}

/// This will be called whenever damage is happening in the game.
#[pyfunction]
#[pyo3(signature = (target_id, attacker_id, damage, dflags, means_of_death))]
pub(crate) fn handle_damage(
    py: Python<'_>,
    target_id: i32,
    attacker_id: Option<i32>,
    damage: i32,
    dflags: i32,
    means_of_death: i32,
) -> Option<bool> {
    try_handle_damage(py, target_id, attacker_id, damage, dflags, means_of_death).unwrap_or_else(
        |e| {
            log_exception(py, &e);
            Some(true)
        },
    )
}

#[cfg(test)]
mod handle_damage_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use rstest::rstest;

    use super::{handle_damage, try_handle_damage};
    use crate::engine::types::meansOfDeath_t::{MOD_ROCKET, MOD_ROCKET_SPLASH, MOD_TRIGGER_HURT};
    use crate::engine::types::{DAMAGE_NO_ARMOR, DAMAGE_NO_PROTECTION, DAMAGE_RADIUS, team_t};
    use crate::python::EVENT_DISPATCHERS;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        DamageDispatcher, EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_damage_without_hooks_does_not_build_players(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DamageDispatcher>())
                .expect("could not add damage dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_damage(
                py,
                42,
                Some(43),
                42,
                DAMAGE_NO_PROTECTION as i32,
                MOD_ROCKET as i32,
            );

            assert!(result.is_ok_and(|value| value.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_damage_forwards_to_dispatcher(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DamageDispatcher>())
                .expect("could not add damage dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "damage"))
                .and_then(|damage_dispatcher| {
                    damage_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to damage dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_damage(
                py,
                42,
                None,
                42,
                DAMAGE_NO_PROTECTION as i32,
                MOD_ROCKET as i32,
            );
            assert!(result.as_ref().is_ok_and(|value| value.is_none()));
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", py.None(), 42, DAMAGE_NO_PROTECTION, MOD_ROCKET as i32)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_damage_forwards_to_dispatcher_with_entity_target(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DamageDispatcher>())
                .expect("could not add damage dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "damage"))
                .and_then(|damage_dispatcher| {
                    damage_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to damage dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_damage(
                py,
                420,
                Some(42),
                42,
                DAMAGE_NO_PROTECTION as i32,
                MOD_ROCKET as i32,
            );
            assert!(result.as_ref().is_ok_and(|value| value.is_none()));
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (420, "_", 42, DAMAGE_NO_PROTECTION, MOD_ROCKET as i32)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_damage_forwards_to_dispatcher_with_entity_attacking(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(64)
                .with_client(42, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(42, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<DamageDispatcher>())
                .expect("could not add damage dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "damage"))
                .and_then(|damage_dispatcher| {
                    damage_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to damage dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_damage(
                py,
                42,
                Some(420),
                42,
                DAMAGE_NO_PROTECTION as i32,
                MOD_ROCKET as i32,
            );
            assert!(result.as_ref().is_ok_and(|value| value.is_none()));
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        ("_", 420, 42, DAMAGE_NO_PROTECTION, MOD_ROCKET as i32)
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_daamage_with_no_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_damage(
                py,
                42,
                Some(420),
                21,
                DAMAGE_NO_ARMOR as i32,
                MOD_TRIGGER_HURT as i32,
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_damage_when_dispatcher_throws_exception(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_damage(
                py,
                42,
                None,
                100,
                DAMAGE_RADIUS as i32,
                MOD_ROCKET_SPLASH as i32,
            );
            assert!(result.is_some_and(|value| value));
        });
    }
}

static PRINT_REDIRECTION: LazyLock<ArcSwapOption<Py<PrintRedirector>>> =
    LazyLock::new(ArcSwapOption::empty);

fn console_print_outcome(py: Python<'_>, text: &str) -> PyResult<Outcome> {
    log_debug("handle_console_print", text.trim_end_matches('\n'));

    let result = event_dispatcher(
        py,
        intern!(py, EventName::ConsolePrint.as_str()),
        "could not get access to console print dispatcher",
    )
    .and_then(|console_print_dispatcher| {
        if !console_print_dispatcher
            .cast::<EventDispatcher>()?
            .has_hooks()
        {
            return Ok(None);
        }

        ConsolePrintDispatcherMethods::dispatch(console_print_dispatcher.cast()?, text).map(Some)
    })?;
    if result.as_ref().is_some_and(|result| is_false(result)) {
        return Ok(Outcome::Blocked);
    }

    PRINT_REDIRECTION
        .load()
        .as_ref()
        .tap_some(|print_redirector| {
            print_redirector.bind(py).append(text);
        });

    Ok(result
        .and_then(|result| result.extract::<String>().ok())
        .filter(|returned| returned != text)
        .map_or(Outcome::Unchanged, Outcome::Replaced))
}

#[cfg(test)]
fn try_handle_console_print(py: Python<'_>, text: &str) -> PyResult<Py<PyAny>> {
    console_print_outcome(py, text).map(|outcome| outcome.into_py(py, text).unbind())
}

/// Passes console output on to the event dispatcher, for the dispatcher of the engine.
pub(crate) fn handle_console_print_outcome(py: Python<'_>, text: &str) -> Outcome {
    if text.is_empty() {
        return Outcome::Ignored;
    }

    console_print_outcome(py, text).unwrap_or_else(|e| {
        log_exception(py, &e);
        Outcome::Accepted
    })
}

/// Called whenever the server prints something to the console and when rcon is used.
#[pyfunction]
pub(crate) fn handle_console_print(py: Python<'_>, text: &str) -> Py<PyAny> {
    handle_console_print_outcome(py, text)
        .into_py(py, text)
        .unbind()
}

#[cfg(test)]
mod handle_console_print_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;
    use tap::TapOptional;

    use super::{
        PRINT_REDIRECTION, PrintRedirector, PrintRedirectorMethods, handle_console_print,
        try_handle_console_print,
    };
    use crate::python::PythonReturnCodes::RET_STOP_EVENT;
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        ConsolePrintDispatcher, EventDispatcher, EventDispatcherManager,
        EventDispatcherManagerMethods, EventDispatcherMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{ConsoleChannel, EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_console_print_forwards_to_python(_pyshinqlx_setup: ()) {
        PRINT_REDIRECTION.store(None);

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ConsolePrintDispatcher>())
                .expect("could not add console_print dispatcher");
            let capturing_hook = capturing_hook(py);
            event_dispatcher
                .get_item(intern!(py, "console_print"))
                .and_then(|console_print_dispatcher| {
                    console_print_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &capturing_hook
                                .getattr(intern!(py, "hook"))
                                .expect("could not get capturing hook"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to console_print dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_console_print(py, "asdf");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "asdf")
            }));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("asdf",))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_console_print_when_dispatcher_returns_false(_pyshinqlx_setup: ()) {
        PRINT_REDIRECTION.store(None);

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ConsolePrintDispatcher>())
                .expect("could not add console_print dispatcher");
            event_dispatcher
                .get_item(intern!(py, "console_print"))
                .and_then(|console_print_dispatcher| {
                    console_print_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(
                                py,
                                &(RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to console_print dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_console_print(py, "asdf");
            assert!(result.is_ok_and(|value| {
                value
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_console_print_when_dispatcher_returns_other_string(_pyshinqlx_setup: ()) {
        PRINT_REDIRECTION.store(None);

        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ConsolePrintDispatcher>())
                .expect("could not add console_print dispatcher");
            event_dispatcher
                .get_item(intern!(py, "console_print"))
                .and_then(|console_print_dispatcher| {
                    console_print_dispatcher
                        .cast::<EventDispatcher>()
                        .expect("this should not happen")
                        .add_hook(
                            "asdf",
                            &pyshinqlx_test_support::python_function_returning(py, &"quit"),
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                })
                .expect("could not add hook to console_print dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_console_print(py, "asdf");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "quit")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_console_print_when_print_is_redirected(_pyshinqlx_setup: ()) {
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        Python::attach(|py| {
            let console_channel = Py::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                .expect("this should not happen");
            let print_redirector =
                PrintRedirector::py_new(py, console_channel.into_bound(py).into_any())
                    .expect("this should not happen");
            PRINT_REDIRECTION.store(Some(
                Bound::new(py, print_redirector)
                    .expect("this should not happen")
                    .unbind()
                    .into(),
            ));

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<ConsolePrintDispatcher>())
                .expect("could not add console_print dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let result = try_handle_console_print(py, "asdf");
            assert!(result.is_ok_and(|value| {
                value
                    .extract::<String>(py)
                    .is_ok_and(|str_value| str_value == "asdf")
            }));

            PRINT_REDIRECTION
                .load()
                .as_ref()
                .tap_some(|print_redirector| {
                    print_redirector
                        .bind(py)
                        .flush()
                        .expect("this should not happen")
                });
        });
        assert_eq!(console.printed(), ["asdf\n"]);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn try_handle_console_print_with_no_dispatcher(_pyshinqlx_setup: ()) {
        PRINT_REDIRECTION.store(None);

        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = try_handle_console_print(py, "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_console_print_with_empty_text(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = handle_console_print(py, "");
            assert!(result.is_none(py));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_console_print_with_no_dispatcher(_pyshinqlx_setup: ()) {
        PRINT_REDIRECTION.store(None);

        Python::attach(|py| {
            let event_dispatcher = EventDispatcherManager::default();
            EVENT_DISPATCHERS.store(Some(
                Py::new(py, event_dispatcher)
                    .expect("could not create event dispatcher manager in python")
                    .into(),
            ));

            let result = handle_console_print(py, "asdf");
            assert!(
                result
                    .bind(py)
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            );
        });
    }
}

/// A helper `ContextManager` for `redirect_print`.
#[pyclass(module = "_handlers", name = "PrintRedirector", frozen)]
pub(crate) struct PrintRedirector {
    channel: Py<PyAny>,
    print_buffer: parking_lot::RwLock<String>,
}

#[pymethods]
impl PrintRedirector {
    #[new]
    fn py_new(_py: Python<'_>, channel: Bound<'_, PyAny>) -> PyResult<PrintRedirector> {
        if !channel.is_instance_of::<AbstractChannel>() {
            cold_path();
            return Err(PyValueError::new_err(
                "The redirection channel must be an instance of shinqlx.AbstractChannel.",
            ));
        }

        Ok(PrintRedirector {
            channel: channel.unbind(),
            print_buffer: parking_lot::RwLock::new(String::with_capacity(MAX_MSG_LENGTH as usize)),
        })
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.channel)
    }

    #[pyo3(name = "__enter__")]
    fn context_manager_enter(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf.context_manager_enter()
    }

    #[pyo3(name = "__exit__")]
    fn context_manager_exit(
        slf: &Bound<'_, Self>,
        exc_type: Py<PyAny>,
        exc_value: Py<PyAny>,
        exc_traceback: Py<PyAny>,
    ) -> PyResult<()> {
        slf.context_manager_exit(exc_type, exc_value, exc_traceback)
    }

    /// Flushes the print queue.
    fn flush(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.flush()
    }

    fn append(slf: &Bound<'_, Self>, text: &str) {
        slf.append(text)
    }
}

pub(crate) trait PrintRedirectorMethods {
    fn context_manager_enter(self) -> Self;
    fn context_manager_exit(
        &self,
        exc_type: Py<PyAny>,
        exc_value: Py<PyAny>,
        exc_traceback: Py<PyAny>,
    ) -> PyResult<()>;
    fn flush(&self) -> PyResult<()>;
    fn append(&self, text: &str);
}

impl PrintRedirectorMethods for Bound<'_, PrintRedirector> {
    fn context_manager_enter(self) -> Self {
        PRINT_REDIRECTION.store(Some(Arc::new(self.to_owned().unbind())));
        self
    }

    #[allow(
        unused_variables,
        reason = "the parameters belong to the Python signature"
    )]
    fn context_manager_exit(
        &self,
        exc_type: Py<PyAny>,
        exc_value: Py<PyAny>,
        exc_traceback: Py<PyAny>,
    ) -> PyResult<()> {
        self.flush()?;
        PRINT_REDIRECTION.store(None);
        Ok(())
    }

    fn flush(&self) -> PyResult<()> {
        let print_buffer_contents = self.get().print_buffer.read().to_owned();
        self.get().print_buffer.write().clear();

        let _ = self
            .get()
            .channel
            .bind(self.py())
            .call_method1(intern!(self.py(), "reply"), (print_buffer_contents,))?;

        Ok(())
    }

    fn append(&self, text: &str) {
        self.get().print_buffer.write().push_str(text);
    }
}

#[cfg(test)]
mod print_redirector_tests {
    use pyo3::exceptions::PyValueError;
    use pyo3::intern;
    use rstest::rstest;

    use super::PrintRedirector;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::{ChatChannel, pyshinqlx_test_support};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn constructor_with_wrong_type(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = PrintRedirector::py_new(py, py.None().into_bound(py));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn constructor_with_subclass_of_abstract_channel(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let result = PrintRedirector::py_new(py, channel.into_any());
            assert!(result.is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn print_redirector_can_be_traversed_for_garbage_collector(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let print_redirector =
                PrintRedirector::py_new(py, channel.into_any()).expect("this should not happen");
            let _py_command = Py::new(py, print_redirector).expect("this should not happen");

            let result = py
                .import(intern!(py, "gc"))
                .and_then(|gc| gc.call_method0(intern!(py, "collect")));
            assert!(result.is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn python_context_manager_interaction(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let sample_module = PyModule::from_code(
                py,
                cr#"
from shinqlx import redirect_print


def test_function(channel):
    with redirect_print(channel) as redirect:
        redirect.append("this should be printed\n")
        redirect.append("second line should be printed\n")
                "#,
                c"print_redirector_sample.py",
                c"print_redirector_sample",
            )
            .expect("this should not happen");
            let channel = pyshinqlx_test_support::recording_channel(py);
            let result = sample_module.call_method1(intern!(py, "test_function"), (&channel,));
            assert!(result.as_ref().is_ok(), "{:?}", result.as_ref());
            assert_eq!(
                pyshinqlx_test_support::recorded_replies(&channel),
                ["this should be printed\nsecond line should be printed\n"]
            );
        });
    }
}

/// Redirects print output to a channel.
#[pyfunction]
pub(crate) fn redirect_print(
    py: Python<'_>,
    channel: Bound<'_, PyAny>,
) -> PyResult<PrintRedirector> {
    PrintRedirector::py_new(py, channel)
}

#[cfg(test)]
mod redirect_print_tests {
    use rstest::rstest;

    use super::redirect_print;
    use crate::python::ChatChannel;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn redirect_print_returns_print_redirector(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let result = redirect_print(py, channel.into_any());
            assert!(result.is_ok());
        });
    }
}

/// Registers the main handlers once the server has been initialized properly.
#[pyfunction]
pub(crate) fn register_handlers() {}

#[cfg(test)]
mod register_handlers_tests {
    use super::register_handlers;

    #[test]
    fn register_handlers_does_nothing() {
        register_handlers();
    }
}
