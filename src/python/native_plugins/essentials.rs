use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicI64};

use pyo3::intern;

use super::{
    create_cvar, create_cvar_limit, cvar_flag, register_client_command, register_command,
    register_hook, rust_entry, target, tell,
};
use crate::python;
use crate::python::commands::CommandPriorities;
use crate::python::events_enum::EventName;
use crate::python::handlers::PrintRedirectorMethods;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Game, Player, Plugin, handlers};

mod mappool;
mod reports;
mod sounds;
mod votes;

use self::mappool::Mappool;
use self::sounds::SOUNDS_FLAG;

type PlaySound =
    fn(&Bound<'_, pyo3::types::PyType>, &str, Option<Bound<'_, Player>>) -> PyResult<bool>;
type StopSound = fn(&Bound<'_, pyo3::types::PyType>, Option<Bound<'_, Player>>) -> PyResult<()>;

static STARTED: AtomicBool = AtomicBool::new(false);

const VOTE_RESOLUTION_DELAY: f64 = 29.0;

/// Everyday commands for the admins of a server, and the bookkeeping of players, ips and votes.
#[pyclass(name = "essentials", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Essentials {
    vote_count: AtomicI64,
    last_vote: AtomicI64,
    mappool: Option<Mappool>,
}

fn plugin_class(py: Python<'_>) -> Bound<'_, pyo3::types::PyType> {
    py.get_type::<Plugin>()
}

fn command_prefix() -> PyResult<String> {
    Ok(python::get_cvar("qlx_commandPrefix")?.unwrap_or_default())
}

fn connected_players(py: Python<'_>) -> PyResult<Vec<Bound<'_, Player>>> {
    Plugin::players(&plugin_class(py))?
        .into_iter()
        .map(|player| Bound::new(py, player))
        .collect()
}

fn players_in_teams(py: Python<'_>, teams: &[&str]) -> PyResult<usize> {
    Ok(Plugin::players(&plugin_class(py))?
        .iter()
        .filter(|player| {
            player
                .get_team(py)
                .is_ok_and(|team| teams.contains(&team.as_str()))
        })
        .count())
}

fn current_game(py: Python<'_>) -> PyResult<Option<Bound<'_, Game>>> {
    Game::py_new(py, true)
        .ok()
        .map(|game| Bound::new(py, game))
        .transpose()
}

#[pymethods]
impl Essentials {
    fn handle_vote_called(
        slf: &Bound<'_, Self>,
        caller: &Bound<'_, Player>,
        vote: &str,
        args: &str,
    ) -> PyResult<Option<i32>> {
        votes::check_called(slf, caller, vote, args)
    }

    fn force(slf: &Bound<'_, Self>, require: f64, vote_id: i64) -> PyResult<()> {
        votes::force(slf, require, vote_id)
    }

    fn cmd_db(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::database_value(slf, &msg, channel)
    }

    fn cmd_help(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::about(slf.py(), player)
    }

    fn cmd_rcon(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 2 {
            return target::usage();
        }
        let py = slf.py();
        let redirector = Bound::new(
            py,
            handlers::redirect_print(py, channel.clone().into_any())?,
        )?;
        let redirector = redirector.context_manager_enter();
        let result = python::console_command(&msg[1..].join(" "));
        redirector.context_manager_exit(py.None(), py.None(), py.None())?;
        result.map(|()| None)
    }

    fn cmd_enable_sounds(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let database = slf.as_super().get_db()?;
        let enabled = sounds::sounds_enabled(&database, player)?;
        database.call_method1(
            intern!(slf.py(), "set_flag"),
            (player, SOUNDS_FLAG, !enabled),
        )?;

        let (state, next) = if enabled {
            ("disabled", "enable")
        } else {
            ("enabled", "disable")
        };
        tell(
            player,
            &format!(
                "Sounds have been {state}. Use ^6{}sounds^7 to {next} them again.",
                command_prefix()?
            ),
        )?;
        target::stop_all()
    }

    fn cmd_sound(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        sounds::play_for_everybody(slf, player, &msg, Plugin::play_sound)
    }

    fn cmd_music(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        sounds::play_for_everybody(slf, player, &msg, Plugin::play_music)
    }

    fn cmd_stopsound(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        sounds::stop_playing(slf, player, Plugin::stop_sound)
    }

    fn cmd_stopmusic(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        sounds::stop_playing(slf, player, Plugin::stop_music)
    }

    fn cmd_yes(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        votes::decide(slf.py(), channel, true)
    }

    fn cmd_no(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        votes::decide(slf.py(), channel, false)
    }

    fn cmd_mappool(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        match &slf.get().mappool {
            Some(mappool) if cvar_flag("qlx_enforceMappool")? => {
                tell(player, &mappool::mappool_listing(mappool, 0))?;
            }
            _ => tell(
                player,
                "No map pool is being enforced. You are free to vote any map.",
            )?,
        }
        target::stop_all()
    }
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::start_plugin(&STARTED, || {
        Arc::new(crate::native_plugins::essentials::Essentials::default())
    });
    create_cvar(py, "qlx_votepass", "1")?;
    create_cvar_limit(py, "qlx_votepassThreshold", "0.33", "0", "1")?;
    create_cvar(py, "qlx_teamsizeMinimum", "1")?;
    create_cvar(py, "qlx_teamsizeMaximum", "8")?;
    create_cvar(py, "qlx_enforceMappool", "0")?;

    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Essentials {
            vote_count: AtomicI64::new(0),
            last_vote: AtomicI64::new(0),
            mappool: mappool::load_mappool()?,
        }),
    )?;

    register_hook(
        plugin.as_super(),
        EventName::VoteCalled,
        "handle_vote_called",
        CommandPriorities::PRI_NORMAL,
    )?;

    for (names, handler, permission, usage) in [
        (&["sound"][..], "cmd_sound", 1, "<path>"),
        (&["music"], "cmd_music", 1, "<path>"),
        (&["stopsound"], "cmd_stopsound", 1, ""),
        (&["stopmusic"], "cmd_stopmusic", 1, ""),
        (&["yes"], "cmd_yes", 2, ""),
        (&["no"], "cmd_no", 2, ""),
        (&["db"], "cmd_db", 5, "<key> [value]"),
        (&["help", "about", "version"], "cmd_help", 0, ""),
        (&["rcon"], "cmd_rcon", 5, ""),
    ] {
        register_command(plugin.as_super(), names, handler, permission, usage, None)?;
    }
    register_client_command(plugin.as_super(), &["sounds"], "cmd_enable_sounds", "<0/1>")?;
    register_client_command(
        plugin.as_super(),
        &["mappool", "maps", "maplist"],
        "cmd_mappool",
        "",
    )?;

    Ok(plugin.into_super())
}

#[cfg(test)]
mod creation_tests;
#[cfg(test)]
mod tests;
