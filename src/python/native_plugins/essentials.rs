use alloc::collections::VecDeque;
use core::sync::atomic::AtomicI64;

use parking_lot::Mutex;
use pyo3::gc::PyVisit;
use pyo3::{PyTraverseError, intern};
use rand::RngExt;

use super::{
    create_cvar, create_cvar_limit, cvar_flag, register_client_command, register_command,
    register_hook, target, tell, timed_entries,
};
use crate::python;
use crate::python::commands::CommandPriorities;
use crate::python::events_enum::EventName;
use crate::python::handlers::PrintRedirectorMethods;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::{
    AbstractChannel, Game, GameMethods, Player, PlayerMethods, Plugin, handlers, lock, plugin,
    unlock,
};

mod bookkeeping;
mod lookup;
mod mappool;
mod reports;
mod sounds;
mod votes;

use self::lookup::{Lookup, ReportTo};
use self::mappool::Mappool;
use self::sounds::SOUNDS_FLAG;

type PlaySound =
    fn(&Bound<'_, pyo3::types::PyType>, &str, Option<Bound<'_, Player>>) -> PyResult<bool>;
type StopSound = fn(&Bound<'_, pyo3::types::PyType>, Option<Bound<'_, Player>>) -> PyResult<()>;

const DATETIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";
const TIME_FORMAT: &str = "%H:%M:%S";
const RECENT_COMMANDS: usize = 11;
const RECENT_DISCONNECTS: usize = 10;
const VOTE_RESOLUTION_DELAY: f64 = 29.0;

/// Everyday commands for the admins of a server, and the bookkeeping of players, ips and votes.
#[pyclass(name = "essentials", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Essentials {
    vote_count: AtomicI64,
    last_vote: AtomicI64,
    recent_commands: Mutex<VecDeque<(Py<Player>, String)>>,
    recent_disconnects: Mutex<VecDeque<(Py<Player>, f64)>>,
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

fn game_state(py: Python<'_>) -> PyResult<Option<String>> {
    current_game(py)?.map(|game| game.get_state()).transpose()
}

impl Essentials {
    fn change_lock(
        player: &Bound<'_, Player>,
        msg: &[String],
        change: fn(Option<&str>) -> PyResult<()>,
    ) -> PyResult<Option<i32>> {
        let team = match msg.get(1) {
            None => None,
            Some(team) => match team
                .chars()
                .next()
                .map(|initial| initial.to_ascii_lowercase())
            {
                Some('s') => Some("spectator"),
                Some('r') => Some("red"),
                Some('b') => Some("blue"),
                _ => {
                    tell(player, "Invalid team.")?;
                    return target::stop_all();
                }
            },
        };
        change(team).map(|()| None)
    }
}

#[pymethods]
impl Essentials {
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        // The collector runs inside allocations, also while these locks are held, so it must not wait for them.
        if let Some(recent) = self.recent_commands.try_lock() {
            recent
                .iter()
                .try_for_each(|(player, _)| visit.call(player))?;
        }
        if let Some(recent) = self.recent_disconnects.try_lock() {
            recent
                .iter()
                .try_for_each(|(player, _)| visit.call(player))?;
        }
        Ok(())
    }

    fn handle_player_connect(slf: &Bound<'_, Self>, player: &Bound<'_, Player>) -> PyResult<()> {
        bookkeeping::update_player(&slf.as_super().get_db()?, player)
    }

    fn handle_player_disconnect(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _reason: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        {
            let mut recent = slf.get().recent_disconnects.lock();
            recent.push_front((player.clone().unbind(), timed_entries::now()));
            recent.truncate(RECENT_DISCONNECTS);
        }

        let key = format!("{}:last_seen", python::player_key(player.get_steam_id()));
        slf.as_super()
            .get_db()?
            .set_item(key, timed_entries::local_time(timed_entries::now())?)
    }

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

    fn handle_command(
        slf: &Bound<'_, Self>,
        caller: &Bound<'_, Player>,
        _command: &Bound<'_, PyAny>,
        args: &str,
    ) -> PyResult<()> {
        let mut recent = slf.get().recent_commands.lock();
        recent.push_front((caller.clone().unbind(), args.to_owned()));
        recent.truncate(RECENT_COMMANDS);
        Ok(())
    }

    fn cmd_id(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::player_ids(slf.py(), player, &msg)
    }

    fn cmd_players(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::player_table(slf.py(), player)
    }

    fn cmd_disconnects(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::recent_disconnects(slf, player)
    }

    fn cmd_commands(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::recent_commands(slf, player)
    }

    fn cmd_db(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::database_value(slf, &msg, channel)
    }

    fn cmd_seen(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::last_seen(slf, player, &msg, channel)
    }

    fn cmd_time(
        _slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::current_time(&msg, channel)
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

    fn cmd_shuffle(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        python::shuffle(slf.py()).map(|_| None)
    }

    fn cmd_pause(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        python::pause(slf.py()).map(|_| None)
    }

    fn cmd_unpause(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        python::unpause(slf.py()).map(|_| None)
    }

    fn cmd_slap(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(ident) = msg.get(1) else {
            return target::usage();
        };
        let Lookup::Found(target) =
            lookup::lookup_player(player, channel, ident, "Invalid ID.", ReportTo::Caller)?
        else {
            return target::stop_all();
        };

        let damage = match msg.get(2).map(|damage| damage.parse::<i32>()) {
            None => 0,
            Some(Ok(damage)) => damage,
            Some(Err(_)) => {
                tell(player, "Invalid damage value.")?;
                return target::stop_all();
            }
        };
        target.slap(damage)?;
        target::stop_all()
    }

    fn cmd_slay(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(ident) = msg.get(1) else {
            return target::usage();
        };
        let Lookup::Found(target) =
            lookup::lookup_player(player, channel, ident, "Invalid ID.", ReportTo::Caller)?
        else {
            return target::stop_all();
        };

        target.slay()?;
        target::stop_all()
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

    fn cmd_kick(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let reason = msg.get(2..).unwrap_or_default().join(" ");
        lookup::act_on_player(player, &msg, channel, |target| target.kick(&reason))
    }

    fn cmd_kickban(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.tempban())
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

    fn cmd_random(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(limit) = msg.get(1) else {
            return target::usage();
        };
        let Ok(limit @ 1..) = limit.parse::<i64>() else {
            tell(player, "Invalid upper limit. Use a positive integer.")?;
            return target::stop_all();
        };

        let number = rand::rng().random_range(1..=limit);
        target::reply(channel, &format!("^3Random number is: ^5{number}"))
    }

    fn cmd_switch(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let [_, first, second, ..] = msg.as_slice() else {
            return target::usage();
        };
        let Lookup::Found(first) = lookup::lookup_player(
            player,
            channel,
            first,
            "The first ID is invalid.",
            ReportTo::Channel,
        )?
        else {
            return Ok(None);
        };
        let Lookup::Found(second) = lookup::lookup_player(
            player,
            channel,
            second,
            "The second ID is invalid.",
            ReportTo::Channel,
        )?
        else {
            return Ok(None);
        };

        first.switch(&second).map(|()| None)
    }

    fn cmd_red(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.put("red"))
    }

    fn cmd_blue(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.put("blue"))
    }

    fn cmd_spectate(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.put("spectator"))
    }

    fn cmd_free(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.put("free"))
    }

    fn cmd_addmod(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.addmod())
    }

    fn cmd_addadmin(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.addadmin())
    }

    fn cmd_demote(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.demote())
    }

    fn cmd_mute(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(ident) = msg.get(1) else {
            return target::usage();
        };
        match lookup::lookup_player(player, channel, ident, "Invalid ID.", ReportTo::Channel)? {
            Lookup::Found(target) if target.as_any().eq(player)? => {
                target::reply(channel, "I refuse.")
            }
            Lookup::Found(target) => target.mute().map(|()| None),
            Lookup::Finished(code) => Ok(code),
        }
    }

    fn cmd_unmute(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        lookup::act_on_player(player, &msg, channel, |target| target.unmute())
    }

    fn cmd_lock(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        Self::change_lock(player, &msg, lock)
    }

    fn cmd_unlock(
        _slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        Self::change_lock(player, &msg, unlock)
    }

    fn cmd_allready(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        match game_state(slf.py())?.as_deref() {
            None => target::reply(channel, "There is no game running."),
            Some("warmup") => python::allready(slf.py()).map(|_| None),
            Some(_) => target::reply(
                channel,
                "But the game's already in progress, you silly goose!",
            ),
        }
    }

    fn cmd_abort(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        _msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        match game_state(slf.py())?.as_deref() {
            None => target::reply(channel, "There is no game running."),
            Some("warmup") => target::reply(channel, "But the game isn't even on, you doofus!"),
            Some(_) => python::abort(slf.py()).map(|_| None),
        }
    }

    fn cmd_map(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(map_name) = msg.get(1) else {
            return target::usage();
        };
        python::change_map(slf.py(), map_name, msg.get(2).map(String::as_str)).map(|_| None)
    }

    fn cmd_teamsize(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let Some(size) = msg.get(1) else {
            return target::usage();
        };
        let Ok(size) = size.parse::<i32>() else {
            return target::reply(channel, "^7Unintelligible size.");
        };

        let py = slf.py();
        let Some(game) = current_game(py)? else {
            return target::reply(channel, "There is no game running.");
        };
        game.set_teamsize(size)?;
        plugin::chat(
            py,
            &format!(
                "The teamsize has been set to ^6{size}^7 by {}.",
                player.str()?
            ),
            100,
            " ",
        )?;
        target::stop_all()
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
            recent_commands: Mutex::new(VecDeque::new()),
            recent_disconnects: Mutex::new(VecDeque::new()),
            mappool: mappool::load_mappool()?,
        }),
    )?;

    for (event, handler, priority) in [
        (
            EventName::PlayerConnect,
            "handle_player_connect",
            CommandPriorities::PRI_NORMAL,
        ),
        (
            EventName::PlayerDisconnect,
            "handle_player_disconnect",
            CommandPriorities::PRI_NORMAL,
        ),
        (
            EventName::VoteCalled,
            "handle_vote_called",
            CommandPriorities::PRI_NORMAL,
        ),
        (
            EventName::Command,
            "handle_command",
            CommandPriorities::PRI_LOW,
        ),
    ] {
        register_hook(plugin.as_super(), event, handler, priority)?;
    }

    for (names, handler, permission, usage) in [
        (&["id"][..], "cmd_id", 1, "[part_of_name] ..."),
        (&["players"], "cmd_players", 1, ""),
        (&["disconnects", "dcs"], "cmd_disconnects", 1, ""),
        (&["commands", "cmds"], "cmd_commands", 2, ""),
        (&["shuffle"], "cmd_shuffle", 1, ""),
        (&["pause", "timeout"], "cmd_pause", 1, ""),
        (&["unpause", "timein"], "cmd_unpause", 1, ""),
        (&["slap"], "cmd_slap", 2, "<id> [damage]"),
        (&["slay"], "cmd_slay", 2, "<id>"),
        (&["sound"], "cmd_sound", 1, "<path>"),
        (&["music"], "cmd_music", 1, "<path>"),
        (&["stopsound"], "cmd_stopsound", 1, ""),
        (&["stopmusic"], "cmd_stopmusic", 1, ""),
        (&["kick"], "cmd_kick", 2, "<id>"),
        (&["kickban", "tempban"], "cmd_kickban", 2, "<id>"),
        (&["yes"], "cmd_yes", 2, ""),
        (&["no"], "cmd_no", 2, ""),
        (&["random"], "cmd_random", 1, "<limit>"),
        (&["switch"], "cmd_switch", 1, "<id> <id>"),
        (&["red"], "cmd_red", 1, "<id>"),
        (&["blue"], "cmd_blue", 1, "<id>"),
        (
            &["spectate", "spec", "spectator"],
            "cmd_spectate",
            1,
            "<id>",
        ),
        (&["free"], "cmd_free", 1, "<id>"),
        (&["addmod"], "cmd_addmod", 5, "<id>"),
        (&["addadmin"], "cmd_addadmin", 5, "<id>"),
        (&["demote"], "cmd_demote", 5, "<id>"),
        (&["mute"], "cmd_mute", 1, "<id>"),
        (&["unmute"], "cmd_unmute", 1, "<id>"),
        (&["lock"], "cmd_lock", 1, "[team]"),
        (&["unlock"], "cmd_unlock", 1, "[team]"),
        (&["allready"], "cmd_allready", 2, ""),
        (&["abort"], "cmd_abort", 2, ""),
        (&["map", "changemap"], "cmd_map", 2, "<mapname> [factory]"),
        (&["teamsize", "ts"], "cmd_teamsize", 2, "<size>"),
        (&["db"], "cmd_db", 5, "<key> [value]"),
        (&["seen"], "cmd_seen", 0, "<steam_id>|<name>"),
        (&["time"], "cmd_time", 0, "[timezone_offset]"),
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
