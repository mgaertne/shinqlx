#[cfg(feature = "bench-support")]
pub mod bench_support;
mod channels;
mod commands;
mod config_string;
mod database;
mod decorators;
mod deferred;
mod demos;
mod dispatchers;
pub(crate) mod embed;
mod engine_api;
pub(crate) mod entity_classes;
mod entity_info;
pub(crate) mod events;
mod events_enum;
mod flag_enums;
mod flight;
mod game;
mod game_enums;
#[cfg(test)]
mod gc_tests;
mod handlers;
mod holdable;
mod int_tuple;
mod logging;
mod map_info;
mod means_of_death;
mod module_registration;
mod native_plugins;
mod permission_levels;
mod permissions;
mod player;
mod player_info;
pub(crate) mod player_ref;
mod player_state;
mod player_stats;
mod plugin;
mod plugin_loader;
mod powerups;

mod stats_listener;
pub(crate) mod string_enums;
mod text;
mod vector3;
mod weapons;

use crate::engine::types::clientState_t;
use crate::python::events::NO_DEBUG_EVENTS_CVAR;

/// The Python types and traits that most of the crate works with; the pyo3 part follows its prelude.
pub(crate) mod prelude {
    pub(crate) use pyo3::types::{
        PyAny, PyAnyMethods, PyBoolMethods, PyDictMethods, PyListMethods, PyModule,
        PyModuleMethods, PySequenceMethods, PyStringMethods, PyTupleMethods, PyTypeMethods,
    };
    pub(crate) use pyo3::{
        Borrowed, Bound, FromPyObject, IntoPyObject, Py, PyClassInitializer, PyErr, PyRef,
        PyResult, Python, pyclass, pyfunction, pymethods, pymodule, wrap_pyfunction,
    };

    pub(crate) use super::events::{EventDispatcher, EventDispatcherMethods};
    pub(crate) use super::{EventName, Player, PlayerMethods, pyshinqlx_is_initialized};
}

use alloc::borrow::Cow;
use core::hint::cold_path;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use arc_swap::ArcSwapOption;
#[cfg(test)]
pub(crate) use channels::AbstractChannelMethods;
pub(crate) use channels::{
    AbstractChannel, ChatChannel, ClientCommandChannel, ConsoleChannel, MAX_MSG_LENGTH,
    TeamChatChannel, TellChannel,
};
pub(crate) use commands::{
    Command, CommandInvoker, CommandInvokerMethods, CommandNames, PluginCommandEntry,
    plugin_command_entries,
};
pub(crate) use config_string::ConfigString;
pub(crate) use database::{AbstractDatabase, Redis, player_key};
use decorators::{delay, later, next_frame, thread};
use deferred::{defer_delay, defer_next_frame};
pub(crate) use demos::{
    DemoFinding, DemoPlayer, DemoRequest, DemoResult, DemoScore, DemoStatus, ExportedDemo,
    Recording, pyshinqlx_demo_status, pyshinqlx_export_demo, pyshinqlx_recording,
    pyshinqlx_recordings, pyshinqlx_request_demo,
};
use derive_more::Display;
pub(crate) use engine_api::{
    abort, addadmin, addmod, addscore, addteamscore, allready, ban, change_map, console_command,
    console_word, demote, get_configstring, get_cvar, is_vote_active, lock, mute, opsay, pause,
    put, set_configstring, set_cvar, set_map_subtitles, set_teamsize, shuffle, tempban, unban,
    unlock, unmute, unpause, with_configstrings,
};
pub(crate) use entity_info::EntityInfo;
use events::EventDispatcherManager;
pub(crate) use events_enum::EventName;
pub(crate) use flag_enums::{CvarFlags, DamageFlags, VoteFlags};
pub(crate) use flight::Flight;
pub(crate) use game::{Game, NonexistentGameError};
pub(crate) use game_enums::{
    ConnectionState, GameState, MemberName, Priority, Privileges, ReturnCode, RoundState, Team,
    VoteState, Weapon,
};
pub(crate) use handlers::{
    handle_catalog_ready, handle_chat, handle_client_command_outcome, handle_console_print_outcome,
    handle_cvar_changed, handle_damage, handle_flag_status, handle_frame, handle_game_countdown,
    handle_item_pickup, handle_item_touch, handle_kamikaze_explode, handle_kamikaze_use,
    handle_map, handle_map_change_attempt, handle_medal, handle_new_game, handle_objective,
    handle_player_connect, handle_player_disconnect, handle_player_loaded, handle_player_spawn,
    handle_rcon, handle_round_countdown, handle_round_start, handle_server_command_outcome,
    handle_set_configstring_outcome, handle_team_switch_attempt, handle_userinfo_change,
    handle_vote, handle_vote_called, handle_vote_ended, handle_vote_started, handle_weapon_fired,
    register_handlers,
};
pub(crate) use holdable::Holdable;
use log::{debug, error};
pub(crate) use logging::{log_debug, log_exception, pyshinqlx_get_logger};
use logging::{
    pyshinqlx_configure_logger, pyshinqlx_handle_exception, pyshinqlx_handle_threading_exception,
    pyshinqlx_log_exception,
};
pub(crate) use map_info::{ArenaInfo, FactoryInfo, MapInfo, MapSource, WorkshopItem};
pub(crate) use means_of_death::MeansOfDeath;
use module_registration::{late_init, pyshinqlx_module};
pub(crate) use permission_levels::PythonPermissionLevels;
pub(crate) use permissions::Permission;
pub(crate) use player::{
    AbstractDummyPlayer, NonexistentPlayerError, Player, PlayerMethods, RconDummyPlayer,
};
pub(crate) use player_info::PlayerInfo;
pub(crate) use player_ref::{PlayerList, PlayerRef};
pub(crate) use player_state::PlayerState;
pub(crate) use player_stats::PlayerStats;
pub(crate) use plugin::Plugin;
use plugin_loader::load_preset_plugins;
pub(crate) use plugin_loader::{DEFAULT_PLUGINS, load_plugin, reload_plugin, unload_plugin};
pub(crate) use powerups::Powerups;
use prelude::*;
use pyo3::exceptions::{PyEnvironmentError, PyException, PyValueError};
use pyo3::ffi::Py_IsInitialized;
use pyo3::types::{PyBool, PyDict, PyString};
use pyo3::{append_to_inittab, create_exception, intern};
#[cfg(feature = "zmq-stats")]
pub(crate) use stats_listener::socket::StatsListener;
use tap::TapOptional;
use text::pyshinqlx_parse_variables;
pub(crate) use text::{clean_py_text, clean_text, parse_variables};
pub(crate) use vector3::Vector3;
pub(crate) use weapons::Weapons;
#[cfg(test)]
pub(crate) use {
    channels::{ChatChannelMethods, ClientCommandChannelMethods, TellChannelMethods},
    commands::CommandMethods,
};

use crate::engine::types::team_t;
use crate::{_INIT_TIME, composition};

const SHINQLX_THREADNAME: &str = "shinqlxthread";

pub(crate) static ALLOW_FREE_CLIENT: AtomicU64 = AtomicU64::new(0);

pub(crate) static CUSTOM_COMMAND_HANDLER: LazyLock<ArcSwapOption<Py<PyAny>>> =
    LazyLock::new(ArcSwapOption::empty);

pub(crate) static MODULES: LazyLock<ArcSwapOption<Py<PyDict>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static CHAT_CHANNEL: LazyLock<ArcSwapOption<Py<TeamChatChannel>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static RED_TEAM_CHAT_CHANNEL: LazyLock<ArcSwapOption<Py<TeamChatChannel>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static BLUE_TEAM_CHAT_CHANNEL: LazyLock<ArcSwapOption<Py<TeamChatChannel>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static FREE_CHAT_CHANNEL: LazyLock<ArcSwapOption<Py<TeamChatChannel>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static SPECTATOR_CHAT_CHANNEL: LazyLock<ArcSwapOption<Py<TeamChatChannel>>> =
    LazyLock::new(ArcSwapOption::empty);
pub(crate) static CONSOLE_CHANNEL: LazyLock<ArcSwapOption<Py<ConsoleChannel>>> =
    LazyLock::new(ArcSwapOption::empty);

pub(crate) static COMMANDS: LazyLock<ArcSwapOption<Py<CommandInvoker>>> =
    LazyLock::new(ArcSwapOption::empty);

pub(crate) static EVENT_DISPATCHERS: LazyLock<ArcSwapOption<Py<EventDispatcherManager>>> =
    LazyLock::new(ArcSwapOption::empty);

/// Whether the value is the Python `False`, which is how handlers cancel an event.
pub(crate) fn is_false(value: &Bound<'_, PyAny>) -> bool {
    value
        .cast::<PyBool>()
        .is_ok_and(|python_bool| !python_bool.is_true())
}

/// Returns the event dispatcher registered under the given event name, or an environment error
/// carrying `error_msg` if there is none.
pub(crate) fn event_dispatcher<'py>(
    py: Python<'py>,
    event: &Bound<'py, PyString>,
    error_msg: &'static str,
) -> PyResult<Bound<'py, PyAny>> {
    EVENT_DISPATCHERS
        .load()
        .as_ref()
        .and_then(|event_dispatchers| event_dispatchers.bind(py).get_item(event).ok())
        .ok_or_else(|| {
            cold_path();
            PyEnvironmentError::new_err(error_msg)
        })
}

/// Returns the dispatcher of the event, or an environment error if there is none.
pub(crate) fn dispatcher_of(py: Python<'_>, event: EventName) -> PyResult<Bound<'_, PyAny>> {
    EVENT_DISPATCHERS
        .load()
        .as_ref()
        .and_then(|event_dispatchers| {
            event_dispatchers
                .bind(py)
                .get_item(PyString::intern(py, event.as_str()))
                .ok()
        })
        .ok_or_else(|| {
            cold_path();
            PyEnvironmentError::new_err(format!(
                "could not get access to {} dispatcher",
                event.as_str().replace('_', " ")
            ))
        })
}

/// Return codes of Python handlers, defined here and added to the module using `PyModule_AddIntMacro()`.
#[allow(
    non_camel_case_types,
    reason = "the variants keep the RET_* names of minqlx"
)]
#[derive(PartialEq, Clone, Copy)]
pub(crate) enum PythonReturnCodes {
    RET_NONE,
    /// Stop execution of event handlers within Python.
    RET_STOP,
    /// Only stop the event, but let other handlers process it.
    RET_STOP_EVENT,
    /// Stop execution at an engine level. SCARY STUFF!
    RET_STOP_ALL,
    /// Used for commands. Replies to the channel with a command's usage.
    RET_USAGE,
}

impl FromPyObject<'_, '_> for PythonReturnCodes {
    type Error = PyErr;

    fn extract(item: Borrowed<'_, '_, PyAny>) -> Result<Self, Self::Error> {
        if item.is_none() {
            return Ok(PythonReturnCodes::RET_NONE);
        }
        if item.is_instance_of::<PyBool>() {
            cold_path();
            return Err(PyValueError::new_err("unsupported PythonReturnCode"));
        }
        match item.extract::<i32>() {
            Ok(ret_none) if ret_none == PythonReturnCodes::RET_NONE as i32 => {
                Ok(PythonReturnCodes::RET_NONE)
            }
            Ok(ret_stop) if ret_stop == PythonReturnCodes::RET_STOP as i32 => {
                Ok(PythonReturnCodes::RET_STOP)
            }
            Ok(ret_stop_all) if ret_stop_all == PythonReturnCodes::RET_STOP_ALL as i32 => {
                Ok(PythonReturnCodes::RET_STOP_ALL)
            }
            Ok(ret_stop_event) if ret_stop_event == PythonReturnCodes::RET_STOP_EVENT as i32 => {
                Ok(PythonReturnCodes::RET_STOP_EVENT)
            }
            Ok(ret_usage) if ret_usage == PythonReturnCodes::RET_USAGE as i32 => {
                Ok(PythonReturnCodes::RET_USAGE)
            }
            _ => {
                cold_path();
                Err(PyValueError::new_err("unsupported PythonReturnCode"))
            }
        }
    }
}

#[cfg(test)]
mod python_return_codes_tests {
    use pyo3::exceptions::PyValueError;
    use pyo3::types::{PyBool, PyString};
    use rstest::rstest;

    use super::PythonReturnCodes;
    use super::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_none(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(py.None().bind_borrowed(py))
                    .is_ok_and(|value| value == PythonReturnCodes::RET_NONE)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_bool_true(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(PyBool::new(py, true).as_any().as_borrowed())
                    .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_bool_false(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(PyBool::new(py, false).as_any().as_borrowed())
                    .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
            );
        });
    }

    #[rstest]
    #[case(0, PythonReturnCodes::RET_NONE)]
    #[case(1, PythonReturnCodes::RET_STOP)]
    #[case(2, PythonReturnCodes::RET_STOP_EVENT)]
    #[case(3, PythonReturnCodes::RET_STOP_ALL)]
    #[case(4, PythonReturnCodes::RET_USAGE)]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_ok_value(
        #[case] python_value: i32,
        #[case] expected_value: PythonReturnCodes,
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(
                    python_value
                        .into_pyobject(py)
                        .expect("this should not happen")
                        .as_any()
                        .as_borrowed()
                )
                .is_ok_and(|value| value == expected_value)
            );
        });
    }

    #[rstest]
    #[case(-1)]
    #[case(5)]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_invalid_value(#[case] wrong_value: i32, _pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(
                    wrong_value
                        .into_pyobject(py)
                        .expect("this should not happen")
                        .as_any()
                        .as_borrowed()
                )
                .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn extract_from_str(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(
                PythonReturnCodes::extract(PyString::intern(py, "asdf").as_any().as_borrowed())
                    .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
            );
        });
    }
}

pub(crate) use crate::gametypes::GameTypes;

#[derive(Copy, Clone, Display)]
#[repr(i32)]
enum Teams {
    #[display("free")]
    Free = team_t::TEAM_FREE.0,
    #[display("red")]
    Red = team_t::TEAM_RED.0,
    #[display("blue")]
    Blue = team_t::TEAM_BLUE.0,
    #[display("spectator")]
    Spectator = team_t::TEAM_SPECTATOR.0,
    #[display("invalid team")]
    Invalid = -1,
}

impl From<team_t> for Teams {
    fn from(value: team_t) -> Self {
        match value {
            team_t::TEAM_FREE => Teams::Free,
            team_t::TEAM_RED => Teams::Red,
            team_t::TEAM_BLUE => Teams::Blue,
            team_t::TEAM_SPECTATOR => Teams::Spectator,
            _ => Teams::Invalid,
        }
    }
}

impl From<i32> for Teams {
    fn from(value: i32) -> Self {
        match value {
            0 => Teams::Free,
            1 => Teams::Red,
            2 => Teams::Blue,
            3 => Teams::Spectator,
            _ => Teams::Invalid,
        }
    }
}

impl<'a> From<&'a str> for Teams {
    fn from(value: &'a str) -> Self {
        match value {
            "free" => Teams::Free,
            "red" => Teams::Red,
            "blue" => Teams::Blue,
            "spectator" => Teams::Spectator,
            _ => Teams::Invalid,
        }
    }
}

#[derive(Copy, Clone, Display)]
#[repr(i32)]
enum ConnectionStates {
    #[display("free")]
    Free = clientState_t::CS_FREE.0,
    #[display("zombie")]
    Zombie = clientState_t::CS_ZOMBIE.0,
    #[display("connected")]
    Connected = clientState_t::CS_CONNECTED.0,
    #[display("primed")]
    Primed = clientState_t::CS_PRIMED.0,
    #[display("active")]
    Active = clientState_t::CS_ACTIVE.0,
}

impl TryFrom<clientState_t> for ConnectionStates {
    type Error = &'static str;

    fn try_from(value: clientState_t) -> Result<Self, Self::Error> {
        match value {
            clientState_t::CS_FREE => Ok(ConnectionStates::Free),
            clientState_t::CS_ZOMBIE => Ok(ConnectionStates::Zombie),
            clientState_t::CS_CONNECTED => Ok(ConnectionStates::Connected),
            clientState_t::CS_PRIMED => Ok(ConnectionStates::Primed),
            clientState_t::CS_ACTIVE => Ok(ConnectionStates::Active),
            _ => Err("invalid clientState value"),
        }
    }
}

create_exception!(
    pyshinqlx_module,
    PluginLoadError,
    PyException,
    "A plugin could not be loaded."
);
create_exception!(
    pyshinqlx_module,
    PluginUnloadError,
    PyException,
    "A plugin could not be unloaded."
);

/// Returns the time since the initialization.
#[pyfunction]
fn uptime() -> Duration {
    _INIT_TIME.elapsed()
}

#[cfg(test)]
mod uptime_tests {
    use core::time::Duration;
    use std::sync::LazyLock;

    use super::uptime;
    use crate::_INIT_TIME;

    #[test]
    fn uptime_returns_time_since_initialization() {
        LazyLock::force(&_INIT_TIME);

        assert!(uptime() > Duration::ZERO);
    }
}

/// Returns the SteamID64 of the owner, as set in the config.
#[pyfunction(name = "owner")]
fn pyshinqlx_owner(_py: Python<'_>) -> PyResult<Option<i64>> {
    owner()
}

fn owner() -> PyResult<Option<i64>> {
    get_cvar("qlx_owner").map(|opt_value| {
        opt_value.and_then(|value| value.parse::<i64>().ok()).filter(|&int_value| int_value >= 0).tap_none(|| {
            cold_path();
            error!(target: "shinqlx", func = "owner"; "Failed to parse the Owner Steam ID. Make sure it's in SteamID64 format.");
        })
    })
}

#[cfg(test)]
mod owner_tests {

    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use super::pyshinqlx_owner;
    use super::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn owner_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_owner(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn owner_with_no_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default());
        Python::attach(|py| {
            let result = pyshinqlx_owner(py);
            assert!(result.is_ok_and(|opt_value| opt_value.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn owner_with_unparseable_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "asdf"));
        Python::attach(|py| {
            let result = pyshinqlx_owner(py);
            assert!(result.is_ok_and(|opt_value| opt_value.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn owner_with_negative_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "-42"));
        Python::attach(|py| {
            let result = pyshinqlx_owner(py);
            assert!(result.is_ok_and(|opt_value| opt_value.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn owner_with_parseable_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "1234567890"));
        Python::attach(|py| {
            let result = pyshinqlx_owner(py);
            assert!(
                result.is_ok_and(|opt_value| opt_value.is_some_and(|value| value == 1234567890))
            );
        });
    }
}

/// Returns the :class:`shinqlx.StatsListener` instance used to listen for stats.
#[cfg(feature = "zmq-stats")]
#[pyfunction(name = "stats_listener")]
#[pyo3(pass_module)]
fn get_stats_listener<'py>(module: &Bound<'py, PyModule>) -> PyResult<Bound<'py, PyAny>> {
    module.getattr(intern!(module.py(), "_stats"))
}

#[cfg(all(test, feature = "zmq-stats"))]
mod stats_listener_tests {

    use pyo3::intern;
    use rstest::rstest;

    use super::get_stats_listener;
    use super::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use super::stats_listener::socket::StatsListener;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_stats_listener_returns_none(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            shinqlx_module
                .setattr(intern!(py, "_stats"), py.None())
                .expect("this should not happen");

            let result = get_stats_listener(&shinqlx_module);
            assert!(result.is_ok_and(|value| value.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_stats_listener_returns_stats_listener(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "0"));
        Python::attach(|py| {
            let shinqlx_module = py
                .import(intern!(py, "shinqlx"))
                .expect("this should not happen");
            let stats_listener = StatsListener::py_new().expect("this should not happen");
            shinqlx_module
                .setattr(
                    intern!(py, "_stats"),
                    Bound::new(py, stats_listener).expect("this should not happen"),
                )
                .expect("this should not happen");

            let result = get_stats_listener(&shinqlx_module);
            assert!(result.is_ok_and(|value| value.is_instance_of::<StatsListener>()));
        });
    }
}

fn try_get_plugins_version(path: &str) -> Result<String, git2::Error> {
    git2::Repository::open(path).and_then(|repository| {
        let mut describe_options_binding = git2::DescribeOptions::default();
        let describe_options = describe_options_binding
            .describe_tags()
            .show_commit_oid_as_fallback(true);

        let plugins_version = repository.describe(describe_options).and_then(|describe| {
            let mut describe_format_options_binding = git2::DescribeFormatOptions::default();
            let desribe_format_options = describe_format_options_binding
                .abbreviated_size(8)
                .always_use_long_format(true)
                .dirty_suffix("-dirty")?;

            describe.format(Some(&*desribe_format_options))
        })?;

        repository
            .revparse_ext("HEAD")
            .ok()
            .and_then(|(_, branch_option)| branch_option)
            .map_or(Ok(plugins_version.to_owned()), |branch| {
                branch
                    .shorthand()
                    .map_or(Ok(plugins_version.to_owned()), |branch_name| {
                        let returned = format!("{}-{}", plugins_version, branch_name);
                        Ok(returned)
                    })
            })
    })
}

fn get_plugins_version(path: &str) -> String {
    try_get_plugins_version(path).unwrap_or_else(|_| "NOT_SET".to_string())
}

/// Gathers and sets `__plugins_version__` internally.
#[pyfunction(name = "set_plugins_version", pass_module)]
fn set_plugins_version(module: &Bound<'_, PyModule>, path: &str) {
    let plugins_version = module.py().detach(|| get_plugins_version(path));

    let _ = module.setattr(intern!(module.py(), "__plugins_version__"), plugins_version);
}

#[cfg(test)]
mod plugins_version_tests {
    use pretty_assertions::assert_eq;

    use super::get_plugins_version;

    #[test]
    #[cfg_attr(miri, ignore)]
    fn get_plugins_version_of_folder_not_in_version_control() {
        let tempdir = tempfile::Builder::new()
            .tempdir()
            .expect("this should not happen");

        let result = get_plugins_version(&tempdir.path().to_string_lossy());
        assert_eq!(result, "NOT_SET");
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn get_plugins_version_of_empty_folder_in_version_control() {
        let tempdir = tempfile::Builder::new()
            .tempdir()
            .expect("this should not happen");

        git2::Repository::init(&tempdir).expect("this should not happen");

        let result = get_plugins_version(&tempdir.path().to_string_lossy());
        assert_eq!(result, "NOT_SET");
    }

    fn create_initial_commit(repo: &git2::Repository) -> Result<(), git2::Error> {
        let signature = git2::Signature::now("testUser", "test@me.com")?;
        let oid = repo.index()?.write_tree()?;
        let tree = repo.find_tree(oid)?;
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            "Initial commit",
            &tree,
            &[],
        )
        .map(|_| ())
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn get_plugins_version_of_empty_folder_in_version_control_with_initial_commit_oid_fallback() {
        let tempdir = tempfile::Builder::new()
            .tempdir()
            .expect("this should not happen");

        git2::Repository::init(&tempdir)
            .and_then(|repository| create_initial_commit(&repository))
            .expect("this should not happen");

        let result = get_plugins_version(&tempdir.path().to_string_lossy());
        assert_eq!(result.len(), 15);
        assert!(result.ends_with("-master"));
    }
}

#[cfg(test)]
mod python_signature_tests {
    use pyo3::intern;
    use rstest::rstest;

    use crate::python::prelude::*;
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn all_text_signatures_are_valid_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let broken = PyModule::from_code(
                py,
                cr#"
import ast
import builtins
import inspect
import re

import shinqlx


def problem_of(text):
    text = re.sub(r"^\(\$", "(", text)
    try:
        arguments = ast.parse(f"def f{text}: pass").body[0].args
    except SyntaxError as error:
        return f"{error.msg} in {text}"
    defaults = [*arguments.defaults, *(d for d in arguments.kw_defaults if d is not None)]
    for default in defaults:
        for node in ast.walk(default):
            if isinstance(node, ast.Name) and not (
                hasattr(shinqlx, node.id) or hasattr(builtins, node.id)
            ):
                return f"unknown name {node.id} in {text}"
    return None


def broken_signatures():
    found = []
    for name in dir(shinqlx):
        obj = getattr(shinqlx, name)
        targets = [(name, obj)]
        if inspect.isclass(obj) and not issubclass(obj, str):
            targets += [
                (f"{name}.{attr}", getattr(obj, attr, None))
                for attr in dir(obj)
                if not attr.startswith("__") or attr in ("__init__", "__new__")
            ]
        for label, target in targets:
            text = getattr(target, "__text_signature__", None)
            if text is None:
                continue
            if type(target).__name__ == "method_descriptor" and not text.startswith("($self"):
                found.append(f"{label}: instance method without $self in {text}")
                continue
            problem = problem_of(text)
            if problem is not None:
                found.append(f"{label}: {problem}")
    return found
"#,
                c"",
                c"",
            )
            .and_then(|module| module.call_method0(intern!(py, "broken_signatures")))
            .and_then(|found| found.extract::<Vec<String>>())
            .expect("could not check the signatures");

            assert!(broken.is_empty(), "invalid signatures: {broken:#?}");
        });
    }
}

#[cfg(test)]
mod python_stub_tests {
    use pyo3::intern;
    use rstest::rstest;

    use crate::python::prelude::*;
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn everything_the_stubs_declare_exists_at_runtime(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let missing = PyModule::from_code(
                py,
                cr#"
import ast
import pathlib

import shinqlx

TYPING_ONLY = {"NamedTuple", "Protocol", "TypedDict"}


def resolve(class_name):
    for holder in (shinqlx, shinqlx.database):
        found = getattr(holder, class_name, None)
        if found is not None:
            return found
    return None


def missing_members(stub_directory):
    found = []
    for stub in sorted(pathlib.Path(stub_directory).glob("*.pyi")):
        tree = ast.parse(stub.read_text())
        for node in tree.body:
            if isinstance(node, ast.FunctionDef):
                if not hasattr(shinqlx, node.name):
                    found.append(f"{stub.name}: function {node.name}")
            elif isinstance(node, ast.ClassDef):
                if node.name.startswith("_") or TYPING_ONLY & {getattr(base, "id", None) for base in node.bases}:
                    continue
                runtime_class = resolve(node.name)
                if runtime_class is None:
                    found.append(f"{stub.name}: class {node.name}")
                    continue
                for member in node.body:
                    if not isinstance(member, (ast.FunctionDef, ast.AsyncFunctionDef)):
                        continue
                    if member.name.startswith("__") or hasattr(runtime_class, member.name):
                        continue
                    found.append(f"{stub.name}: {node.name}.{member.name}")
    return sorted(set(found))
"#,
                c"",
                c"",
            )
            .and_then(|module| {
                module.call_method1(
                    intern!(py, "missing_members"),
                    (concat!(env!("CARGO_MANIFEST_DIR"), "/python/shinqlx"),),
                )
            })
            .and_then(|found| found.extract::<Vec<String>>())
            .expect("could not compare the stubs with the runtime");

            assert!(missing.is_empty(), "declared but missing: {missing:#?}");
        });
    }
}

#[cfg(test)]
mod python_stub_hook_tests {
    use pyo3::intern;
    use rstest::rstest;

    use crate::python::prelude::*;
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_hook_stubs_match_the_event_dispatchers(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let differences = PyModule::from_code(
                py,
                cr#"
import ast
import inspect
import pathlib

import shinqlx

POSITIONAL = (inspect.Parameter.POSITIONAL_ONLY, inspect.Parameter.POSITIONAL_OR_KEYWORD)


def literal_event(function):
    for argument in function.args.args:
        if argument.arg == "event":
            annotation = argument.annotation
            if getattr(annotation.value, "id", None) == "Literal":
                name, member = annotation.slice.elts
                assert member.attr == name.value.upper(), f"{name.value} and {member.attr} differ"
                return name.value
    return None


def parameter_count(alias):
    return len(alias.slice.elts[0].elts)


def aliased(annotation, aliases):
    return aliases[getattr(annotation, "value", annotation).id]


def stub_events(stub):
    tree = ast.parse(pathlib.Path(stub).read_text())
    aliases = {
        node.target.id: node.value
        for node in tree.body
        if isinstance(node, ast.AnnAssign) and isinstance(node.value, ast.Subscript)
    }
    plugin = next(
        node for node in tree.body if isinstance(node, ast.ClassDef) and node.name == "Plugin"
    )

    families = {"add_hook": {}, "remove_hook": {}, "hook": {}}
    for function in plugin.body:
        if isinstance(function, ast.FunctionDef) and function.name in ("add_hook", "remove_hook"):
            handler = next(a for a in function.args.args if a.arg == "handler")
            families[function.name][literal_event(function)] = parameter_count(
                aliased(handler.annotation, aliases)
            )
    for function in tree.body:
        if isinstance(function, ast.FunctionDef) and function.name == "hook":
            decorator_argument = function.returns.slice.elts[0].elts[0]
            families["hook"][literal_event(function)] = (
                parameter_count(aliased(decorator_argument, aliases)) - 1
            )
    return families


def runtime_events():
    return {
        member
        for member in vars(shinqlx).values()
        if isinstance(member, type)
        and issubclass(member, shinqlx.EventDispatcher)
        and member is not shinqlx.EventDispatcher
    }


HOOK_ARITY = {"vote_started": 3, "vote_ended": 4}


def dispatcher_arity(event):
    if event in HOOK_ARITY:
        return HOOK_ARITY[event]
    parameters = inspect.signature(shinqlx.EVENT_DISPATCHERS[event].dispatch).parameters.values()
    if any(parameter.kind is inspect.Parameter.VAR_POSITIONAL for parameter in parameters):
        return None
    return len([parameter for parameter in parameters if parameter.kind in POSITIONAL])


def differences(stub):
    families = stub_events(stub)
    found = []
    declared = set(families["add_hook"])
    for family, events in families.items():
        if set(events) != declared:
            found.append(f"{family}: {sorted(set(events) ^ declared)} differs from add_hook")

    available = {
        member.name for member in runtime_events() if isinstance(getattr(member, "name", None), str)
    }
    for event in sorted(declared - available):
        found.append(f"{event}: declared in the stubs, but no dispatcher exists")
    for event in sorted(available - declared):
        found.append(f"{event}: dispatcher exists, but the stubs do not declare it")

    members = {member.value for member in shinqlx.Events}
    for event in sorted(members ^ available):
        found.append(f"{event}: differs between shinqlx.Events and the dispatchers")

    for event in sorted(declared & available):
        expected = dispatcher_arity(event)
        for family, events in families.items():
            if expected is not None and events.get(event) != expected:
                found.append(
                    f"{family}({event}): stub takes {events.get(event)}, dispatcher passes {expected}"
                )
    return found
"#,
                c"",
                c"",
            )
            .and_then(|module| {
                module.call_method1(
                    intern!(py, "differences"),
                    (concat!(env!("CARGO_MANIFEST_DIR"), "/python/shinqlx/_plugin.pyi"),),
                )
            })
            .and_then(|found| found.extract::<Vec<String>>())
            .expect("could not compare the hook stubs with the dispatchers");

            assert!(
                differences.is_empty(),
                "hook stubs and dispatchers differ: {differences:#?}"
            );
        });
    }
}

#[cfg(test)]
mod conversion_tests {
    use rstest::rstest;

    use super::{Teams, parse_variables};
    use crate::engine::types::team_t;

    #[rstest]
    #[case(team_t::TEAM_FREE, Teams::Free)]
    #[case(team_t::TEAM_RED, Teams::Red)]
    #[case(team_t::TEAM_BLUE, Teams::Blue)]
    #[case(team_t::TEAM_SPECTATOR, Teams::Spectator)]
    #[case(team_t::TEAM_NUM_TEAMS, Teams::Invalid)]
    fn teams_are_converted_from_the_engine_teams(#[case] team: team_t, #[case] expected: Teams) {
        assert_eq!(Teams::from(team) as i32, expected as i32);
    }

    #[rstest]
    fn parsed_variables_return_the_value_of_a_known_key() {
        let variables = parse_variables("\\map\\campgrounds\\g_gametype\\4");

        assert_eq!(variables.get("map"), Some("campgrounds".to_string()));
        assert_eq!(variables.get("g_gametype"), Some("4".to_string()));
        assert_eq!(variables.get("unknown"), None);
    }
}

#[cfg(test)]
mod callable_guard_tests {
    use pyo3::exceptions::PyValueError;
    use pyo3::types::PyInt;
    use rstest::rstest;

    use super::{next_frame, thread};
    use crate::python::prelude::*;
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn next_frame_rejects_an_object_that_is_not_callable(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = next_frame(PyInt::new(py, 1).as_any());

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string() == "func has to be a callable Python function")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn thread_rejects_an_object_that_is_not_callable(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = thread(PyInt::new(py, 1).as_any());

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string() == "func has to be a callable Python function")
            );
        });
    }
}

#[cfg(test)]
mod python_stub_signature_tests {
    use pyo3::intern;
    use rstest::rstest;

    use crate::python::prelude::*;
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn stub_signatures_match_the_runtime(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let differences = PyModule::from_code(
                py,
                cr#"
import ast
import inspect
import pathlib
import re
import types

import shinqlx

TYPING_ONLY = {"NamedTuple", "Protocol", "TypedDict"}
SELF_NAMES = {"self", "cls", "_cls", "type", "module"}


def resolve(class_name):
    for holder in (shinqlx, shinqlx.database):
        found = getattr(holder, class_name, None)
        if found is not None:
            return found
    return None


def shape(arguments, drop_first):
    positional = [a.arg for a in [*arguments.posonlyargs, *arguments.args]]
    first_default = len(positional) - len(arguments.defaults)
    positional = [(name, index >= first_default) for index, name in enumerate(positional)]
    if drop_first and positional:
        positional = positional[1:]
    return {
        "positional": positional,
        "keyword_only": {
            a.arg: d is not None for a, d in zip(arguments.kwonlyargs, arguments.kw_defaults)
        },
        "var_positional": arguments.vararg is not None,
        "var_keyword": arguments.kwarg is not None,
    }


def runtime_shape(target):
    text = getattr(target, "__text_signature__", None)
    if text is None:
        return None
    has_receiver = text.startswith("($")
    text = re.sub(r"^\(\$", "(", text)
    return shape(ast.parse(f"def f{text}: pass").body[0].args, has_receiver)


def decorator_names(node):
    names = set()
    for decorator in node.decorator_list:
        if isinstance(decorator, ast.Name):
            names.add(decorator.id)
        elif isinstance(decorator, ast.Attribute):
            names.add(decorator.attr)
    return names


def differences_of(label, stub_shape, runtime):
    if runtime is None:
        return [f"{label}: runtime has no signature"]
    found = []
    stub_positional, runtime_positional = stub_shape["positional"], runtime["positional"]
    if len(stub_positional) != len(runtime_positional):
        found.append(
            f"{label}: positional stub={[n for n, _ in stub_positional]}"
            f" runtime={[n for n, _ in runtime_positional]}"
        )
    else:
        for (stub_name, stub_default), (runtime_name, runtime_default) in zip(
            stub_positional, runtime_positional
        ):
            if not stub_name.startswith("_") and stub_name != runtime_name:
                found.append(f"{label}: parameter name stub={stub_name} runtime={runtime_name}")
            if stub_default != runtime_default:
                found.append(
                    f"{label}: parameter {stub_name or runtime_name}"
                    f" default stub={stub_default} runtime={runtime_default}"
                )
    for key in ("keyword_only", "var_positional", "var_keyword"):
        if stub_shape[key] != runtime[key]:
            found.append(f"{label}: {key} stub={stub_shape[key]} runtime={runtime[key]}")
    return found


def compare_class(stub_name, node, runtime_class):
    found = []
    members = {}
    for member in node.body:
        if isinstance(member, (ast.FunctionDef, ast.AsyncFunctionDef)):
            members.setdefault(member.name, []).append(member)
    for name, definitions in members.items():
        label = f"{stub_name}: {node.name}.{name}"
        if name.startswith("__") and name != "__init__":
            continue
        if name == "__init__":
            if len(definitions) == 1:
                found += differences_of(
                    label, shape(definitions[0].args, True), runtime_shape(runtime_class)
                )
            continue
        if not hasattr(runtime_class, name):
            continue
        static = inspect.getattr_static(runtime_class, name)
        decorators = set().union(*(decorator_names(d) for d in definitions))
        is_property = "property" in decorators
        runtime_is_property = isinstance(
            static, (property, types.GetSetDescriptorType, types.MemberDescriptorType)
        )
        if is_property != runtime_is_property:
            found.append(f"{label}: stub property={is_property} runtime property={runtime_is_property}")
            continue
        if is_property:
            continue
        runtime_is_class = isinstance(static, (classmethod, types.ClassMethodDescriptorType))
        runtime_is_static = isinstance(static, (staticmethod, types.BuiltinFunctionType))
        if ("classmethod" in decorators) != runtime_is_class:
            found.append(f"{label}: stub classmethod={'classmethod' in decorators} runtime={runtime_is_class}")
        if ("staticmethod" in decorators) != runtime_is_static:
            found.append(f"{label}: stub staticmethod={'staticmethod' in decorators} runtime={runtime_is_static}")
        if len(definitions) != 1:
            continue
        drop_first = "staticmethod" not in decorators
        found += differences_of(
            label,
            shape(definitions[0].args, drop_first),
            runtime_shape(getattr(runtime_class, name)),
        )
    return found


KEYWORD_OVERLOADS = {"command"}


def keyword_overload_differences(label, shapes, runtime):
    if runtime is None:
        return [f"{label}: runtime has no signature"]
    names = {name for stub in shapes for name in stub["keyword_only"]}
    merged = {
        name: any(name not in stub["keyword_only"] or stub["keyword_only"][name] for stub in shapes)
        for name in names
    }
    found = []
    if merged != runtime["keyword_only"]:
        found.append(f"{label}: keyword_only stub={merged} runtime={runtime['keyword_only']}")
    for stub in shapes:
        found += differences_of(label, {**stub, "keyword_only": runtime["keyword_only"]}, runtime)
    return found


def differences(stub_directory):
    found = []
    for stub in sorted(pathlib.Path(stub_directory).glob("*.pyi")):
        overloads = {}
        for node in ast.parse(stub.read_text()).body:
            if isinstance(node, ast.FunctionDef) and node.name in KEYWORD_OVERLOADS:
                overloads.setdefault(node.name, []).append(shape(node.args, False))
            elif isinstance(node, ast.FunctionDef) and hasattr(shinqlx, node.name):
                if inspect.isfunction(getattr(shinqlx, node.name)):
                    continue
                found += differences_of(
                    f"{stub.name}: {node.name}",
                    shape(node.args, False),
                    runtime_shape(getattr(shinqlx, node.name)),
                )
            elif isinstance(node, ast.ClassDef):
                if node.name.startswith("_") or TYPING_ONLY & {getattr(base, "id", None) for base in node.bases}:
                    continue
                runtime_class = resolve(node.name)
                if runtime_class is not None:
                    found += compare_class(stub.name, node, runtime_class)
        for name, shapes in overloads.items():
            found += keyword_overload_differences(
                f"{stub.name}: {name}", shapes, runtime_shape(getattr(shinqlx, name))
            )
    return sorted(set(found))
"#,
                c"",
                c"",
            )
            .and_then(|module| {
                module.call_method1(
                    intern!(py, "differences"),
                    (concat!(env!("CARGO_MANIFEST_DIR"), "/python/shinqlx"),),
                )
            })
            .and_then(|found| found.extract::<Vec<String>>())
            .expect("could not compare the stub signatures with the runtime");

            assert_eq!(
                differences, KNOWN_DIFFERENCES,
                "the differences between stubs and runtime changed"
            );
        });
    }

    const KNOWN_DIFFERENCES: [&str; 0] = [];
}

/// Initializes some default cvars, called internally after the server has been loaded.
#[pyfunction(name = "initialize_cvars")]
fn initialize_cvars(py: Python<'_>) -> PyResult<()> {
    let create = |name: &str, value: &str| embed::set_cvar_once(py, name, value, 0).map(|_| ());

    create("qlx_owner", "-1")?;
    create("qlx_plugins", &DEFAULT_PLUGINS.join(", "))?;
    create("qlx_pluginsPath", "shinqlx-plugins")?;
    create("qlx_database", "Redis")?;
    create("qlx_commandPrefix", "!")?;
    create("qlx_logs", "2")?;
    create("qlx_logsSize", "3000000")?;
    create(NO_DEBUG_EVENTS_CVAR, &events::default_no_debug_events())?;

    #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
    {
        use crate::fixes::query_rate_limiter::QueryLimits;

        let defaults = QueryLimits::DEFAULT;
        let rules_defaults = QueryLimits::RULES_DEFAULT;
        for (name, value) in [
            ("qlx_steamQueryRate", defaults.per_source_rate),
            ("qlx_steamQueryBurst", defaults.burst),
            ("qlx_steamQueryGlobalRate", defaults.global_rate),
            ("qlx_steamQueryRulesRate", rules_defaults.per_source_rate),
            ("qlx_steamQueryRulesBurst", rules_defaults.burst),
            ("qlx_steamQueryRulesGlobalRate", rules_defaults.global_rate),
        ] {
            create(name, &value.to_string())?;
        }
        create("qlx_steamQueryDropRules", "0")?;
    }

    create(crate::maps::store::SCAN_CVAR, "1")?;

    create("qlx_redisAddress", "127.0.0.1")?;
    create("qlx_redisDatabase", "0")?;
    create("qlx_redisUnixSocket", "0")?;
    create("qlx_redisPassword", "")
}

#[cfg(test)]
mod initialize_cvars_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::initialize_cvars;
    use crate::domain::cvar::CvarStore;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[case("qlx_owner", "-1")]
    #[case(
        "qlx_plugins",
        "plugin_manager, essentials, motd, permission, ban, silence, clan, names, log, workshop"
    )]
    #[case("qlx_pluginsPath", "shinqlx-plugins")]
    #[case("qlx_database", "Redis")]
    #[case("qlx_commandPrefix", "!")]
    #[case("qlx_logs", "2")]
    #[case("qlx_logsSize", "3000000")]
    #[case("qlx_steamQueryRate", "1")]
    #[case("qlx_steamQueryBurst", "10")]
    #[case("qlx_steamQueryGlobalRate", "10")]
    #[case("qlx_steamQueryRulesRate", "0.1")]
    #[case("qlx_steamQueryRulesBurst", "2")]
    #[case("qlx_steamQueryRulesGlobalRate", "10")]
    #[case("qlx_steamQueryDropRules", "0")]
    #[case("qlx_mapsScan", "1")]
    #[case("qlx_redisAddress", "127.0.0.1")]
    #[case("qlx_redisDatabase", "0")]
    #[case("qlx_redisUnixSocket", "0")]
    #[case("qlx_redisPassword", "")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn initialize_cvars_initializes_cvar_if_not_set(
        #[case] cvar_name: &'static str,
        #[case] cvar_value: &'static str,
        _pyshinqlx_setup: (),
    ) {
        let cvars = MemoryCvars::default();
        let _cvars = replace_cvars(cvars.clone());

        Python::attach(|py| {
            assert!(initialize_cvars(py).is_ok());
        });

        assert_eq!(cvars.get(cvar_name), Ok(Some(cvar_value.to_owned())));
        assert_eq!(cvars.flags_of(cvar_name), Some(0));
    }
}

/// Called internally when the server starts up.
#[pyfunction(name = "initialize")]
fn initialize(py: Python<'_>) {
    py.detach(register_handlers)
}

fn try_get_plugins_path() -> Result<PathBuf, &'static str> {
    let plugins_path_str = composition::cvars()
        .get("qlx_pluginsPath")
        .map_err(|_| {
            cold_path();
            "no main engine found"
        })?
        .ok_or_else(|| {
            cold_path();
            "qlx_pluginsPath cvar not found"
        })?;

    let plugins_path = Path::new(&plugins_path_str);
    if !plugins_path.is_dir() {
        cold_path();
        return Err("qlx_pluginsPath is not pointing to an existing directory");
    }

    plugins_path
        .canonicalize()
        .map_err(|_| "canonicalize returned an error")
}

#[cfg(test)]
mod try_get_plugins_path_tests {
    use alloc::ffi::CString;

    use super::try_get_plugins_path;
    use crate::test_prelude::*;

    static TEMP_DIR: std::sync::LazyLock<tempfile::TempDir> = std::sync::LazyLock::new(|| {
        tempfile::Builder::new()
            .tempdir()
            .expect("this should not happen")
    });

    #[test]
    #[serial]
    fn try_get_plugins_path_with_no_main_engine() {
        let result = try_get_plugins_path();
        assert!(result.is_err_and(|err| err == "no main engine found"));
    }

    #[test]
    #[serial]
    fn try_get_plugins_path_with_no_cvar_set() {
        let _cvars = replace_cvars(MemoryCvars::default());
        let result = try_get_plugins_path();
        assert!(result.is_err_and(|err| err == "qlx_pluginsPath cvar not found"));
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn try_get_plugins_path_with_cvar_pointing_to_non_existent_directory() {
        let _cvars =
            replace_cvars(MemoryCvars::default().with("qlx_pluginsPath", "non-existing-directory"));
        let result = try_get_plugins_path();
        assert!(result.is_err_and(
            |err| err == "qlx_pluginsPath is not pointing to an existing directory"
        ));
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn try_get_plugins_path_with_cvar_pointing_to_existing_directory() {
        let cvar_tempdir_str = CString::new(TEMP_DIR.path().to_string_lossy().to_string())
            .expect("this should not happen");
        let raw_cvar = cvar_tempdir_str.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_pluginsPath", raw_cvar));
        let result = try_get_plugins_path();
        assert!(result.is_ok_and(|path| {
            path == TEMP_DIR
                .as_ref()
                .canonicalize()
                .expect("this should not happen")
        }));
    }
}

pub(crate) static PYSHINQLX_INITIALIZED: AtomicBool = AtomicBool::new(false);

pub(crate) fn pyshinqlx_is_initialized() -> bool {
    PYSHINQLX_INITIALIZED.load(Ordering::Acquire)
}

/// Makes the scripting layer count as (not) initialized until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn python_initialized(initialized: bool) -> InitializedReset {
    InitializedReset(PYSHINQLX_INITIALIZED.swap(initialized, Ordering::AcqRel))
}

/// Restores whether the scripting layer counted as initialized.
#[cfg(test)]
pub(crate) struct InitializedReset(bool);

#[cfg(test)]
impl Drop for InitializedReset {
    fn drop(&mut self) {
        PYSHINQLX_INITIALIZED.store(self.0, Ordering::Release);
    }
}

#[cfg(feature = "demo-recording")]
use crate::demo_capture::catalog::RecordingInfo;
use crate::domain::game_events::{ChatScope, GameEvents, TeamChoice, UserinfoDecision, VoteResult};
use crate::domain::player_death::PlayerDeath;
pub(crate) use crate::domain::scripting::PythonInitializationError;
use crate::domain::scripting::Scripting;
use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};

pub(crate) fn pyshinqlx_initialize() -> Result<(), PythonInitializationError> {
    if pyshinqlx_is_initialized() {
        cold_path();
        error!(target: "shinqlx", func = "pyshinqlx_initialize"; "Python was initialized already");
        return Err(PythonInitializationError::AlreadyInitialized);
    }

    debug!(target: "shinqlx", func = "pyshinqlx_initialize"; "Initializing Python...");
    // SAFETY: Py_IsInitialized may be called before the interpreter exists.
    if unsafe { Py_IsInitialized() } == 0 {
        append_to_inittab!(pyshinqlx_module);
    }
    Python::initialize();
    Python::attach(|py| {
        py.import(intern!(py, "shinqlx")).and_then(|shinqlx_module| {
            shinqlx_module.call_method0(intern!(py, "initialize"))
        }).map_or_else(|err| {
            cold_path();
            error!(target: "shinqlx", func = "pyshinqlx_initialize"; "{err:?}");
            error!(target: "shinqlx", func = "pyshinqlx_initialize"; "loader sequence returned an error. Did you modify the loader?");
            Err(PythonInitializationError::MainScriptError)
        }, |_| {
                PYSHINQLX_INITIALIZED.store(true, Ordering::Release);
                debug!(target: "shinqlx", func = "pyshinqlx_initialize"; "Python initialized!");
                Ok(())
            })
    })
}

#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
pub(crate) fn pyshinqlx_reload() -> Result<(), PythonInitializationError> {
    if !pyshinqlx_is_initialized() {
        cold_path();
        error!(target: "shinqlx", func = "pyshinqlx_reload"; "Python was reloaded before it was initialized");
        return Err(PythonInitializationError::NotInitializedError);
    }

    CUSTOM_COMMAND_HANDLER.store(None);

    Python::attach(|py| {
        py.import(intern!(py, "importlib"))
            .and_then(|importlib_module| {
                let shinqlx_module = py.import(intern!(py, "shinqlx"))?;
                importlib_module
                    .call_method1(intern!(py, "reload"), (shinqlx_module,))?
                    .call_method0(intern!(py, "initialize"))
            })
            .map_or_else(
                |_| {
                    cold_path();
                    PYSHINQLX_INITIALIZED.store(false, Ordering::Release);
                    Err(PythonInitializationError::MainScriptError)
                },
                |_| {
                    PYSHINQLX_INITIALIZED.store(true, Ordering::Release);
                    Ok(())
                },
            )
    })
}

/// Adapter of the game events port: the Python plugins of this process.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PythonGameEvents;

impl GameEvents for PythonGameEvents {
    fn rcon(&self, command: &str) {
        dispatchers::rcon_dispatcher(command);
    }

    fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
        dispatchers::client_command_dispatcher(client_id, command)
    }

    fn server_command<'a>(&self, client_id: Option<i32>, command: &'a str) -> Option<Cow<'a, str>> {
        dispatchers::server_command_dispatcher(client_id, command)
    }

    fn client_loaded(&self, client_id: i32) {
        dispatchers::client_loaded_dispatcher(client_id);
    }

    fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
        dispatchers::set_configstring_dispatcher(index, value)
    }

    fn stats(&self, _kind: &str, message: &str) {
        dispatchers::stats_dispatcher(message);
    }

    fn game_start(&self, start: &GameStart) {
        dispatchers::game_start_dispatcher(start);
    }

    fn round_end(&self, round: &RoundEnd) {
        dispatchers::round_end_dispatcher(round);
    }

    fn game_end(&self, end: &GameEnd) {
        dispatchers::game_end_dispatcher(end);
    }

    fn player_death(&self, death: &PlayerDeath) {
        dispatchers::player_death_dispatcher(death);
    }

    fn team_switch(&self, switch: &TeamSwitch) {
        dispatchers::team_switch_dispatcher(switch);
    }

    fn chat(&self, client_id: i32, scope: ChatScope, message: &str) -> bool {
        dispatchers::chat_dispatcher(client_id, scope, message)
    }

    fn vote_called(&self, client_id: i32, vote: &str, args: &str) -> bool {
        dispatchers::vote_called_dispatcher(client_id, vote, args)
    }

    fn vote(&self, client_id: i32, yes: bool) -> bool {
        dispatchers::vote_dispatcher(client_id, yes)
    }

    fn team_switch_attempt(
        &self,
        client_id: i32,
        current: crate::domain::game_events::Team,
        target: TeamChoice,
    ) -> bool {
        dispatchers::team_switch_attempt_dispatcher(client_id, current, target)
    }

    fn userinfo(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
        dispatchers::userinfo_dispatcher(client_id, changed)
    }

    fn vote_started(&self, caller: Option<i32>, vote: &str, args: &str) {
        dispatchers::vote_started_dispatcher(caller, vote, args);
    }

    fn vote_ended(&self, result: &VoteResult) {
        dispatchers::vote_ended_dispatcher(result);
    }

    fn game_countdown(&self) {
        dispatchers::game_countdown_dispatcher();
    }

    fn round_countdown(&self, round: i32) {
        dispatchers::round_countdown_dispatcher(round);
    }

    fn round_start(&self, round: i32) {
        dispatchers::round_start_dispatcher(round);
    }

    fn map(&self, mapname: &str, factory: &str) {
        dispatchers::map_dispatcher(mapname, factory);
    }

    fn client_disconnect(&self, client_id: i32, reason: &str) {
        dispatchers::client_disconnect_dispatcher(client_id, reason);
    }

    fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        dispatchers::console_print_dispatcher(text)
    }

    fn new_game(&self, restart: bool) {
        dispatchers::new_game_dispatcher(restart);
    }

    fn frame(&self) {
        dispatchers::frame_dispatcher();
    }

    fn client_connect(&self, client_id: i32, is_bot: bool) -> Option<String> {
        dispatchers::client_connect_dispatcher(client_id, is_bot)
    }

    fn client_spawn(&self, client_id: i32) {
        dispatchers::client_spawn_dispatcher(client_id);
    }

    fn kamikaze_use(&self, client_id: i32) {
        dispatchers::kamikaze_use_dispatcher(client_id);
    }

    fn weapon_fired(&self, client_id: i32, weapon: i32) {
        dispatchers::weapon_fired_dispatcher(client_id, weapon);
    }

    fn objective(&self, client_id: i32, kind: &str, count: i32) {
        dispatchers::objective_dispatcher(client_id, kind, count);
    }

    fn medal(&self, client_id: i32, medal: &str, total: i32) {
        dispatchers::medal_dispatcher(client_id, medal, total);
    }

    fn flag_status(&self, team: i32, status: i32, carrier_id: Option<i32>) {
        dispatchers::flag_status_dispatcher(team, status, carrier_id);
    }

    fn cvar_changed(&self, name: &str, old_value: &str, new_value: &str) {
        dispatchers::cvar_changed_dispatcher(name, old_value, new_value);
    }

    fn item_pickup(&self, client_id: i32, entity_id: i32, classname: &str) {
        dispatchers::item_pickup_dispatcher(client_id, entity_id, classname);
    }

    fn item_touch(&self, client_id: i32, entity_id: i32, classname: &str) -> bool {
        dispatchers::item_touch_dispatcher(client_id, entity_id, classname)
    }

    fn kamikaze_explode(&self, client_id: i32, is_used_on_demand: bool) {
        dispatchers::kamikaze_explode_dispatcher(client_id, is_used_on_demand);
    }

    fn map_change_attempt(&self, mapname: &str, factory: Option<&str>) -> bool {
        dispatchers::map_change_attempt_dispatcher(mapname, factory)
    }

    fn catalog_ready(&self) {
        dispatchers::catalog_ready_dispatcher();
    }

    #[cfg(feature = "demo-recording")]
    fn demo_finished(&self, recording: &RecordingInfo) {
        demos::demo_finished_dispatcher(recording);
    }

    fn damage(
        &self,
        target_client_id: i32,
        attacker_client_id: Option<i32>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) {
        dispatchers::damage_dispatcher(
            target_client_id,
            attacker_client_id,
            damage,
            dflags,
            means_of_death,
        );
    }
}

/// Adapter of the scripting port: the Python interpreter of this process.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PythonScripting;

impl Scripting for PythonScripting {
    fn is_initialized(&self) -> bool {
        pyshinqlx_is_initialized()
    }

    fn initialize(&self) -> Result<(), PythonInitializationError> {
        pyshinqlx_initialize()
    }

    fn reload(&self) -> Result<(), PythonInitializationError> {
        pyshinqlx_reload()
    }
}

#[cfg(test)]
mod python_adapter_tests {
    use alloc::borrow::Cow;

    use pretty_assertions::assert_eq;

    use super::{PythonGameEvents, PythonInitializationError, PythonScripting};
    use crate::domain::game_events::GameEvents;
    use crate::domain::scripting::Scripting;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn the_scripting_reports_and_refuses_by_its_state() {
        {
            let _initialized = python_initialized(false);

            assert!(!PythonScripting.is_initialized());
            assert_eq!(
                PythonScripting.reload(),
                Err(PythonInitializationError::NotInitializedError)
            );
        }
        let _initialized = python_initialized(true);

        assert!(PythonScripting.is_initialized());
        assert_eq!(
            PythonScripting.initialize(),
            Err(PythonInitializationError::AlreadyInitialized)
        );
    }

    #[test]
    #[serial]
    fn the_game_events_pass_everything_on_while_python_is_not_initialized() {
        let _initialized = python_initialized(false);
        let events = PythonGameEvents;

        events.rcon("!version");
        events.client_loaded(7);
        events.client_disconnect(7, "ragequit");
        events.new_game(false);
        events.frame();
        events.client_spawn(7);
        events.kamikaze_use(7);
        events.weapon_fired(7, 5);
        events.objective(7, "capture", 1);
        events.medal(7, "IMPRESSIVE", 2);
        events.flag_status(1, 1, Some(7));
        events.cvar_changed("sv_hostname", "old", "new");
        events.item_pickup(7, 42, "item_armor_body");
        events.kamikaze_explode(7, true);
        events.damage(7, Some(42), 50, 4, 2);

        assert_eq!(
            events.client_command(7, "say hi"),
            Some(Cow::Borrowed("say hi"))
        );
        assert_eq!(
            events.server_command(Some(7), "cp hi"),
            Some(Cow::Borrowed("cp hi"))
        );
        assert_eq!(
            events.set_configstring(3, "value"),
            Some(Cow::Borrowed("value"))
        );
        assert_eq!(events.console_print("text"), Some(Cow::Borrowed("text")));
        assert_eq!(events.client_connect(7, false), None);
        assert!(events.item_touch(7, 42, "item_armor_body"));
    }

    #[cfg(feature = "demo-recording")]
    #[test]
    #[serial]
    fn finished_recordings_are_not_told_while_python_is_not_initialized() {
        use ql_sqx::sidecar::Sidecar;

        use crate::demo_capture::catalog::RecordingInfo;

        let _initialized = python_initialized(false);

        PythonGameEvents.demo_finished(&RecordingInfo {
            name: "finished".into(),
            path: "/nowhere/finished.dm_sqx".into(),
            size: 1,
            sidecar: Sidecar::default(),
        });
    }
}

#[cfg(test)]
mod pyshinqlx_tests {
    use core::sync::atomic::Ordering;

    use pretty_assertions::assert_eq;
    use pyo3::intern;
    use pyo3::types::PyDict;
    use rstest::rstest;

    use super::{
        PYSHINQLX_INITIALIZED, PythonInitializationError, pyshinqlx_initialize, pyshinqlx_reload,
    };
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn initialize_when_python_already_initialized() {
        PYSHINQLX_INITIALIZED.store(true, Ordering::Release);

        let result = pyshinqlx_initialize();

        assert!(result.is_err_and(|err| err == PythonInitializationError::AlreadyInitialized));
        assert_eq!(PYSHINQLX_INITIALIZED.load(Ordering::Acquire), true);
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn initialize_when_python_init_succeeds(_pyshinqlx_setup: ()) {
        PYSHINQLX_INITIALIZED.store(false, Ordering::Release);

        let _shinqlx_module = Python::attach(|py| {
            PyModule::from_code(
                py,
                cr#"""
def initialize():
    pass
"""#,
                c"shinqlx.py",
                c"shinqlx",
            )
            .expect("this should not happen")
            .unbind()
        });

        let result = pyshinqlx_initialize();

        assert!(result.is_ok());
        assert_eq!(PYSHINQLX_INITIALIZED.load(Ordering::Acquire), true);
    }

    #[test]
    #[serial]
    fn reload_when_python_not_initialized() {
        PYSHINQLX_INITIALIZED.store(false, Ordering::Release);

        let result = pyshinqlx_reload();

        assert!(result.is_err_and(|err| err == PythonInitializationError::NotInitializedError));
        assert_eq!(PYSHINQLX_INITIALIZED.load(Ordering::Acquire), false);
    }

    struct ReplacedShinqlxModule<'py> {
        modules: Bound<'py, PyDict>,
        original: Option<Bound<'py, PyAny>>,
    }

    impl<'py> ReplacedShinqlxModule<'py> {
        fn with(py: Python<'py>, replacement: &Bound<'py, PyAny>) -> Self {
            let modules = py
                .import(intern!(py, "sys"))
                .and_then(|sys| sys.getattr(intern!(py, "modules")))
                .and_then(|modules| Ok(modules.cast_into::<PyDict>()?))
                .expect("could not get sys.modules");
            let original = modules
                .get_item("shinqlx")
                .expect("could not look up the shinqlx module");
            modules
                .set_item("shinqlx", replacement)
                .expect("could not replace the shinqlx module");

            Self { modules, original }
        }
    }

    impl Drop for ReplacedShinqlxModule<'_> {
        fn drop(&mut self) {
            let _ = match &self.original {
                Some(original) => self.modules.set_item("shinqlx", original),
                None => self.modules.del_item("shinqlx"),
            };
        }
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn initialize_when_the_main_script_fails(_pyshinqlx_setup: ()) {
        PYSHINQLX_INITIALIZED.store(false, Ordering::Release);

        Python::attach(|py| {
            let failing_module = PyModule::from_code(
                py,
                cr#"""
import sys

_original = sys.modules["shinqlx"]


def __getattr__(name):
    return getattr(_original, name)


def initialize():
    raise RuntimeError("the loader sequence failed")
"""#,
                c"failing_shinqlx.py",
                c"failing_shinqlx",
            )
            .expect("this should not happen");
            let _replaced = ReplacedShinqlxModule::with(py, failing_module.as_any());

            let result = pyshinqlx_initialize();

            assert!(result.is_err_and(|err| err == PythonInitializationError::MainScriptError));
            assert_eq!(PYSHINQLX_INITIALIZED.load(Ordering::Acquire), false);
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn reload_when_the_shinqlx_module_cannot_be_reloaded(_pyshinqlx_setup: ()) {
        PYSHINQLX_INITIALIZED.store(true, Ordering::Release);

        Python::attach(|py| {
            let unreloadable_module = PyModule::from_code(
                py,
                cr#"""
import sys

_original = sys.modules["shinqlx"]


def __getattr__(name):
    return getattr(_original, name)
"""#,
                c"unreloadable_shinqlx.py",
                c"unreloadable_shinqlx",
            )
            .expect("this should not happen");
            let _replaced = ReplacedShinqlxModule::with(py, unreloadable_module.as_any());

            let result = pyshinqlx_reload();

            assert!(result.is_err_and(|err| err == PythonInitializationError::MainScriptError));
            assert_eq!(PYSHINQLX_INITIALIZED.load(Ordering::Acquire), false);
        });
    }
}

#[cfg(test)]
#[cfg(not(tarpaulin_include))]
pub(crate) mod pyshinqlx_test_support {
    use alloc::ffi::CString;
    use alloc::sync::Arc;
    use core::ffi::CStr;
    use core::fmt::Debug;

    use arc_swap::ArcSwapOption;
    use pyo3::intern;

    use super::{
        AbstractChannel, Command, CommandNames, Flight, Holdable, MemberName, Player, PlayerInfo,
        PlayerRef, PlayerState, Powerups, Vector3, Weapons,
    };
    use crate::domain::players::{
        CLIENT_ACTIVE, CLIENT_FREE, PlayerCondition, PlayerStateView, PlayerStatsView, Weapon,
    };
    use crate::engine::types::{clientState_t, privileges_t, team_t, weapon_t};
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    /// Cvars in memory that know the given `(name, value)` pairs.
    pub(crate) fn memory_cvars(cvars: &[(&'static str, &'static CStr)]) -> MemoryCvars {
        cvars
            .iter()
            .fold(MemoryCvars::default(), |memory, (name, value)| {
                memory.with(name, value.to_str().expect("test values are UTF-8"))
            })
    }

    /// Runs the test with the given cvars in place of the engine's.
    pub(crate) fn with_cvars<F>(cvars: MemoryCvars, test: F)
    where
        F: FnOnce(),
    {
        let _cvars = replace_cvars(cvars);
        test();
    }

    /// Runs the test with the given `(client id, name)` players connected.
    /// All other client slots up to the highest id are free.
    pub(crate) fn with_connected_players<F>(
        cvars: MemoryCvars,
        players: &[(i32, &'static str)],
        test: F,
    ) where
        F: FnOnce(),
    {
        let teamed = players
            .iter()
            .map(|(id, name)| (*id, *name, team_t::TEAM_RED))
            .collect::<Vec<_>>();
        with_connected_teamed_players(cvars, &teamed, test);
    }

    /// Like [`with_connected_players`], with every player on the given team.
    pub(crate) fn with_connected_teamed_players<F>(
        cvars: MemoryCvars,
        players: &[(i32, &'static str, team_t)],
        test: F,
    ) where
        F: FnOnce(),
    {
        let slots = players.iter().map(|(id, _, _)| id + 1).max().unwrap_or(0);

        let memory = (0..slots).fold(
            MemoryPlayers::default().with_max_clients(slots),
            |memory, id| {
                let connected = players.iter().any(|(player_id, _, _)| *player_id == id);
                let state = if connected {
                    CLIENT_ACTIVE
                } else {
                    CLIENT_FREE
                };
                memory.with_client(
                    id,
                    state,
                    "asdf",
                    1000 + u64::try_from(id).unwrap_or_default(),
                )
            },
        );
        let memory = players.iter().fold(memory, |memory, (id, name, team)| {
            memory.with_entity(*id, *name, team.0, privileges_t::PRIV_NONE.0)
        });

        let _cvars = replace_cvars(cvars);
        let _players = replace_players(memory);
        test();
    }

    const RECORDING_CHANNEL: &CStr = c"
import shinqlx


class RecordingChannel(shinqlx.AbstractChannel):
    def __init__(self, name='recording'):
        super().__init__(name)
        self.replies = []

    def reply(self, msg, limit=100, delimiter=' '):
        self.replies.append(msg)
";

    /// A channel that records what is replied to it, see [`recorded_replies`].
    pub(crate) fn recording_channel(py: Python<'_>) -> Bound<'_, AbstractChannel> {
        recording_channel_named(py, "recording")
    }

    /// A channel that records what is replied to it and has the name.
    pub(crate) fn recording_channel_named<'py>(
        py: Python<'py>,
        name: &str,
    ) -> Bound<'py, AbstractChannel> {
        PyModule::from_code(
            py,
            RECORDING_CHANNEL,
            c"recording_channel.py",
            c"recording_channel",
        )
        .and_then(|module| module.getattr("RecordingChannel"))
        .and_then(|class| class.call1((name,)))
        .and_then(|channel| Ok(channel.cast_into::<AbstractChannel>()?))
        .expect("could not create the recording channel")
    }

    /// The messages that were replied to a channel from [`recording_channel`].
    pub(crate) fn recorded_replies(channel: &Bound<'_, AbstractChannel>) -> Vec<String> {
        channel
            .getattr("replies")
            .and_then(|replies| replies.extract())
            .expect("could not get the replies")
    }

    pub(crate) struct RestoredAttribute<'py> {
        owner: Bound<'py, PyAny>,
        name: &'static str,
        original: Option<Bound<'py, PyAny>>,
    }

    impl<'py> RestoredAttribute<'py> {
        pub(crate) fn capture(owner: &Bound<'py, PyAny>, name: &'static str) -> Self {
            let original = owner
                .getattr(intern!(owner.py(), "__dict__"))
                .and_then(|attributes| attributes.get_item(name))
                .ok();
            Self {
                owner: owner.clone(),
                name,
                original,
            }
        }
    }

    impl Drop for RestoredAttribute<'_> {
        fn drop(&mut self) {
            let _ = match self.original.take() {
                Some(original) => self.owner.setattr(self.name, original),
                None => self.owner.delattr(self.name),
            };
        }
    }

    /// Replaces a process-wide value for a test and puts the previous one back on drop.
    pub(crate) struct ReplacedGlobal<T: 'static> {
        global: &'static ArcSwapOption<T>,
        previous: Option<Arc<T>>,
    }

    impl<T> ReplacedGlobal<T> {
        pub(crate) fn new(global: &'static ArcSwapOption<T>, value: Option<T>) -> Self {
            let previous = global.swap(value.map(Arc::new));
            Self { global, previous }
        }
    }

    impl<T> Drop for ReplacedGlobal<T> {
        fn drop(&mut self) {
            self.global.store(self.previous.take());
        }
    }

    pub(crate) fn run_all_frame_tasks(py: Python<'_>) -> PyResult<()> {
        py.run(
            cr#"
import shinqlx

while not shinqlx.next_frame_tasks.empty():
    func, args, kwargs = shinqlx.next_frame_tasks.get(block=False)
    func(*args, **kwargs)
"#,
            None,
            None,
        )?;
        Ok(())
    }

    /// Drops the tasks that are queued in the shared schedulers without running them.
    pub(crate) fn drop_pending_frame_tasks(py: Python<'_>) {
        py.run(
            cr#"
import shinqlx

for scheduler in (shinqlx.frame_tasks, shinqlx.next_frame_tasks):
    for entry in list(getattr(scheduler, "queue", [])):
        if hasattr(scheduler, "cancel"):
            scheduler.cancel(entry)
while not shinqlx.next_frame_tasks.empty():
    shinqlx.next_frame_tasks.get(block=False)
"#,
            None,
            None,
        )
        .expect("clearing the schedulers cannot fail");
    }

    pub(crate) fn default_test_player_info() -> PlayerInfo {
        PlayerInfo {
            client_id: 2,
            name: "".to_string(),
            connection_state: clientState_t::CS_CONNECTED.0,
            userinfo: "".to_string(),
            steam_id: 1234567890,
            team: team_t::TEAM_SPECTATOR.0,
            privileges: privileges_t::PRIV_NONE.0,
        }
    }

    /// What a database of the plugin API reads from `player`.
    pub(crate) fn database_player<'py>(
        player: &Bound<'py, PyAny>,
    ) -> super::database::DatabasePlayer<'py> {
        player.extract().expect("every object names a player")
    }

    /// What the plugin API reads from `name` where it asks for the names of a command.
    pub(crate) fn command_names(name: &Bound<'_, PyAny>) -> CommandNames {
        name.extract().expect("every object names commands")
    }

    /// What the plugin API reads from `name` where it asks for a team, privilege level or holdable.
    pub(crate) fn member_name(name: &Bound<'_, PyAny>) -> MemberName {
        name.extract().expect("the text names a member")
    }

    /// What the plugin API reads from `name` where it asks for a player.
    pub(crate) fn player_ref<'py>(name: &Bound<'py, PyAny>) -> PlayerRef<'py> {
        name.extract().expect("every object names a player")
    }

    pub(crate) fn default_test_player() -> Player {
        Player {
            valid: true.into(),
            id: 2,
            player_info: default_test_player_info().into(),
            user_info: "".to_string(),
            steam_id: 1234567890,
            name: "".to_string().into(),
        }
    }

    pub(crate) fn default_player_state() -> PlayerState {
        PlayerState {
            is_alive: true,
            position: Vector3(1, 2, 3),
            velocity: Vector3(4, 5, 6),
            health: 123,
            armor: 456,
            noclip: true,
            weapon: weapon_t::WP_NAILGUN.into(),
            weapons: Weapons(1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1),
            ammo: Weapons(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
            powerups: Powerups(12, 34, 56, 78, 90, 24),
            holdable: Holdable::Kamikaze,
            flight: Flight(12, 34, 56, 78),
            is_chatting: true,
            is_frozen: true,
        }
    }

    pub(crate) fn player_state_view_with(flag: PlayerCondition, on: bool) -> PlayerStateView {
        let mut view = default_player_state_view();
        view.condition.set(flag, on);
        view
    }

    pub(crate) fn default_player_state_view() -> PlayerStateView {
        PlayerStateView {
            condition: PlayerCondition::all(),
            position: (1.0, 2.0, 3.0),
            velocity: (4.0, 5.0, 6.0),
            health: 123,
            armor: 456,
            weapon: Some(Weapon::NailGun),
            weapons: [1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1],
            ammo: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
            powerups: [12, 34, 56, 78, 90, 24],
            holdable: Holdable::Kamikaze.into(),
            flight_fuel: 12,
            flight_max_fuel: 34,
            flight_thrust: 56,
            flight_refuel: 78,
        }
    }

    pub(crate) fn default_player_stats_view() -> PlayerStatsView {
        PlayerStatsView {
            score: 42,
            kills: 7,
            deaths: 9,
            damage_dealt: 5000,
            damage_taken: 4200,
            time_on_team: 123,
            ping: 9,
        }
    }

    pub(crate) fn default_command(py: Python<'_>) -> Command {
        let capturing_hook = capturing_hook(py);
        Command {
            plugin: test_plugin(py)
                .call0()
                .expect("this should not happen")
                .unbind(),
            name: vec!["cmd_name".into()],
            handler: capturing_hook
                .getattr(intern!(py, "hook"))
                .expect("could not get capturing hook")
                .unbind(),
            permission: 0,
            channels: vec![].into(),
            exclude_channels: vec![].into(),
            client_cmd_pass: false,
            client_cmd_perm: 0,
            prefix: true,
            usage: "".to_string(),
        }
    }

    pub(super) fn test_plugin(py: Python<'_>) -> Bound<'_, PyAny> {
        PyModule::from_code(
            py,
            cr#"
import shinqlx

class test_plugin(shinqlx.Plugin):
    pass
"#,
            c"",
            c"",
        )
        .expect("coult not create test plugin")
        .getattr(intern!(py, "test_plugin"))
        .expect("could not get test plugin")
    }

    pub(crate) fn capturing_hook(py: Python<'_>) -> Bound<'_, PyModule> {
        PyModule::from_code(
            py,
            cr#"
_args = []

def hook(*args):
    global _args
    _args.append(args)

def assert_called_with(*args):
    global _args
    assert(len(_args) > 0), f"{_args = }"

    called_with = _args.pop(0)
    assert len(args) == len(called_with), f"{args = } {len(args) = } == {called_with = } {len(called_with) = }"
    for (expected, actual) in zip(args, called_with):
        if expected == "_":
            continue
        assert expected == actual, f"{expected = } == {actual = }"
        "#,
            c"",
            c"",
        )
            .expect("could create test handler module")
    }

    pub(crate) fn python_function_returning<'py, T: Debug>(
        py: Python<'py>,
        returned: &T,
    ) -> Bound<'py, PyAny> {
        let module_definition = format!(
            r#"
def custom_return(*args, **kwargs):
    return {returned:?}
            "#,
        );
        PyModule::from_code(
            py,
            &CString::new(module_definition).expect("this should not happen"),
            c"",
            c"",
        )
        .expect("could not create returning string module")
        .getattr(intern!(py, "custom_return"))
        .expect("could not get returning_string function")
    }

    pub(crate) fn python_function_raising_exception(py: Python<'_>) -> Bound<'_, PyAny> {
        PyModule::from_code(
            py,
            cr#"
def raises_exception(*args, **kwargs):
    raise ValueError("asdf")
            "#,
            c"",
            c"",
        )
        .expect("this should not happen")
        .getattr(intern!(py, "raises_exception"))
        .expect("this should not happen")
    }
}

#[cfg(test)]
pub(crate) mod pyshinqlx_setup_fixture {
    use core::time::Duration;
    use std::io::Write;
    use std::thread;

    use pyo3::ffi::Py_IsInitialized;
    use pyo3::types::PyDict;
    use pyo3::{Python, append_to_inittab};
    use rstest::fixture;

    use super::pyshinqlx_module;
    use super::pyshinqlx_test_support::drop_pending_frame_tasks;
    use crate::python::prelude::*;

    const WATCHDOG_INTERVAL: Duration = Duration::from_secs(15);
    const TRACEBACKS_AFTER_SECONDS: u32 = 120;

    fn describe_cycles<T>(
        version: &str,
        cycles: &[Vec<T>],
        describe_thread: impl Fn(&T) -> String,
    ) -> Vec<String> {
        cycles
            .iter()
            .enumerate()
            .flat_map(|(cycle, threads)| threads.iter().map(move |thread| (cycle, thread)))
            .map(|(cycle, thread)| {
                format!("{version}: deadlock {cycle}, {}\n", describe_thread(thread))
            })
            .collect()
    }

    fn describe_deadlocks() -> Vec<String> {
        let mut report = describe_cycles(
            "parking_lot 0.13",
            &parking_lot::deadlock::check_deadlock(),
            |thread| format!("thread {:?}\n{:?}", thread.thread_id(), thread.backtrace()),
        );
        report.extend(describe_cycles(
            "parking_lot 0.12",
            &parking_lot_012::deadlock::check_deadlock(),
            |thread| format!("thread {:?}\n{:?}", thread.thread_id(), thread.backtrace()),
        ));
        report
    }

    fn start_watchdog() {
        let watchdog = thread::Builder::new()
            .name("deadlock-watchdog".to_owned())
            .spawn(|| {
                loop {
                    thread::sleep(WATCHDOG_INTERVAL);
                    let report = describe_deadlocks();
                    if !report.is_empty() {
                        let _ = std::io::stderr().write_all(report.concat().as_bytes());
                    }
                }
            });
        assert!(watchdog.is_ok(), "could not start the deadlock watchdog");
    }

    fn dump_python_tracebacks_when_stuck(py: Python<'_>) {
        let kwargs = PyDict::new(py);
        kwargs
            .set_item("repeat", true)
            .expect("a dict takes a string key");
        py.import("faulthandler")
            .and_then(|faulthandler| {
                faulthandler.call_method(
                    "dump_traceback_later",
                    (TRACEBACKS_AFTER_SECONDS,),
                    Some(&kwargs),
                )
            })
            .expect("faulthandler is part of the standard library");
    }

    #[fixture]
    #[once]
    pub(crate) fn pyshinqlx_setup() {
        // SAFETY: Py_IsInitialized may be called before the interpreter exists.
        if unsafe { Py_IsInitialized() } == 0 {
            append_to_inittab!(pyshinqlx_module);
            Python::initialize();
        }
        start_watchdog();
        Python::attach(|py| {
            py.import("shinqlx").expect("this should not happen");
            dump_python_tracebacks_when_stuck(py);
        });
    }

    /// Drops the tasks other tests left in the shared schedulers, for tests that count queued tasks.
    #[fixture]
    pub(crate) fn empty_frame_tasks(_pyshinqlx_setup: ()) {
        Python::attach(drop_pending_frame_tasks);
    }
}
