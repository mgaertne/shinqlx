//! The commands of the essentials plugin that tell something about players, commands, the database and time.

use core::hint::cold_path;

use jiff::fmt::strtime;
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};
use pyo3::exceptions::PyValueError;
use pyo3::intern;
use pyo3::types::IntoPyDict;

use super::super::target::Target;
use super::super::{name_search, target, tell, timed_entries};
use super::{DATETIME_FORMAT, Essentials, TIME_FORMAT, connected_players, plugin_class};
use crate::python;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player, PlayerMethods, Plugin};

fn report_last_seen(
    database: &Bound<'_, PyAny>,
    channel: &Bound<'_, AbstractChannel>,
    target: &Target<'_>,
) -> PyResult<Option<i32>> {
    if let Some(online) = target.player() {
        return target::reply(
            channel,
            &format!(
                "That would be {}^7, who is currently on this very server!",
                online.str()?
            ),
        );
    }

    let steam_id = target.steam_id();
    let name = if python::pyshinqlx_owner(database.py())? == Some(steam_id) {
        "my ^6master^7".to_owned()
    } else if matches!(target, Target::Offline(..)) {
        target::display_name(target)
    } else {
        "that player".to_owned()
    };

    let key = format!("{}:last_seen", python::player_key(steam_id));
    if !database.contains(&key)? {
        return target::reply(channel, &format!("^7I have never seen {name} before."));
    }

    let last_seen = database.get_item(&key)?.extract::<String>()?;
    let then = strtime::parse(DATETIME_FORMAT, &last_seen)
        .and_then(|parsed| parsed.to_datetime())
        .map_err(|_| {
            PyValueError::new_err(format!(
                "time data '{last_seen}' does not match format '{DATETIME_FORMAT}'"
            ))
        })?;
    let elapsed = ZonedDateTime::now()
        .datetime()
        .duration_since(then)
        .as_secs();
    let days = elapsed / 86_400;
    let seconds = elapsed - days * 86_400;
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);

    let days = if days == 0 {
        String::new()
    } else {
        format!("^6{days}^7 day(s), ")
    };
    target::reply(
        channel,
        &format!("^7I saw {name} {days}^6{hours}^7 hour(s) and ^6{minutes}^7 minute(s) ago."),
    )
}

pub(super) fn player_ids(
    py: Python<'_>,
    player: &Bound<'_, Player>,
    msg: &[String],
) -> PyResult<Option<i32>> {
    let class = plugin_class(py);
    let connected = connected_players(py)?;

    let list_alternatives = |players: &[Bound<'_, Player>]| -> PyResult<()> {
        let lines = players
            .iter()
            .map(|candidate| format!("  {}^6:^7 {}", candidate.get_id(), candidate.get_name()))
            .collect::<Vec<_>>();
        tell(player, &lines.join("\n"))
    };

    if connected.is_empty() {
        tell(player, "There are no players connected at the moment.")?;
    } else if msg.len() == 1 {
        tell(player, "All connected players:")?;
        list_alternatives(&connected)?;
    } else {
        let mut found: Vec<Bound<'_, Player>> = vec![];
        for name in &msg[1..] {
            for candidate in Plugin::find_player(&class, name, None) {
                let steam_id = candidate.get_steam_id();
                if !found.iter().any(|known| known.get_steam_id() == steam_id) {
                    found.push(candidate);
                }
            }
        }

        if found.is_empty() {
            tell(player, "Sorry, but no players matched your tokens.")?;
        } else {
            tell(
                player,
                &format!("A total of ^6{}^7 players matched:", found.len()),
            )?;
            list_alternatives(&found)?;
        }
    }
    target::stop_all()
}

pub(super) fn player_table(py: Python<'_>, player: &Bound<'_, Player>) -> PyResult<Option<i32>> {
    let connected = connected_players(py)?;
    if connected.is_empty() {
        tell(player, "There are no players connected at the moment.")?;
        return target::stop_all();
    }

    let mut table = format!(
        "{:^2} | {:^17} | {:^15} | Name\n",
        "ID", "SteamID64", "IP Address"
    );
    for candidate in &connected {
        table.push_str(&format!(
            "{:>2} | {:>17} | {:<15} | {}\n",
            candidate.get_id(),
            candidate.get_steam_id(),
            candidate.get_ip(),
            candidate.str()?
        ));
    }
    tell(player, &table)?;
    target::stop_all()
}

pub(super) fn recent_disconnects(
    slf: &Bound<'_, Essentials>,
    player: &Bound<'_, Player>,
) -> PyResult<Option<i32>> {
    let py = slf.py();
    let recent = slf
        .get()
        .recent_disconnects
        .lock()
        .iter()
        .map(|(disconnected, at)| (disconnected.clone_ref(py), *at))
        .collect::<Vec<_>>();
    if recent.is_empty() {
        tell(player, "No players have disconnected yet.")?;
    } else {
        tell(
            player,
            &format!("The most recent ^6{}^7 player disconnects:", recent.len()),
        )?;
        for (disconnected, at) in &recent {
            let disconnected = disconnected.bind(py);
            tell(
                player,
                &format!(
                    "  {} ({}): ^6{}^7 seconds ago",
                    disconnected.get_name(),
                    disconnected.get_steam_id(),
                    (timed_entries::now() - at).round()
                ),
            )?;
        }
    }
    target::stop_all()
}

pub(super) fn recent_commands(
    slf: &Bound<'_, Essentials>,
    player: &Bound<'_, Player>,
) -> PyResult<Option<i32>> {
    let py = slf.py();
    let earlier = slf
        .get()
        .recent_commands
        .lock()
        .iter()
        .skip(1)
        .map(|(caller, args)| (caller.clone_ref(py), args.clone()))
        .collect::<Vec<_>>();
    if earlier.is_empty() {
        tell(player, "No commands have been recorded yet.")?;
    } else {
        tell(
            player,
            &format!("The most recent ^6{}^7 commands executed:", earlier.len()),
        )?;
        for (caller, args) in &earlier {
            tell(
                player,
                &format!("  {} executed: {args}", caller.bind(py).get_name()),
            )?;
        }
    }
    target::stop_all()
}

pub(super) fn database_value(
    slf: &Bound<'_, Essentials>,
    msg: &[String],
    channel: &Bound<'_, AbstractChannel>,
) -> PyResult<Option<i32>> {
    let Some(key) = msg.get(1) else {
        return target::usage();
    };
    let py = slf.py();
    let database = slf.as_super().get_db()?;

    let lookup = || -> PyResult<Option<String>> {
        if !database.contains(key)? {
            return Ok(None);
        }
        let kind = database
            .call_method1(intern!(py, "type"), (key,))?
            .str()?
            .to_string();
        let value = match kind.as_str() {
            "string" => database.get_item(key)?,
            "list" => database.call_method1(intern!(py, "lrange"), (key, 0, -1))?,
            "set" => database.call_method1(intern!(py, "smembers"), (key,))?,
            "zset" => database.call_method(
                intern!(py, "zrange"),
                (key, 0, -1),
                Some(&[("withscores", true)].into_py_dict(py)?),
            )?,
            _ => database.call_method1(intern!(py, "hgetall"), (key,))?,
        };
        Ok(Some(value.str()?.to_string()))
    };

    match lookup() {
        Ok(Some(value)) => target::reply(channel, &value),
        Ok(None) => target::reply(channel, "The key is not present in the database."),
        Err(err) => {
            let name = err
                .get_type(py)
                .name()
                .map_or_else(|_| "Exception".to_owned(), |name| name.to_string());
            target::reply(channel, &format!("^1{name}^7: {}", err.value(py)))?;
            Err(err)
        }
    }
}

pub(super) fn last_seen(
    slf: &Bound<'_, Essentials>,
    player: &Bound<'_, Player>,
    msg: &[String],
    channel: &Bound<'_, AbstractChannel>,
) -> PyResult<Option<i32>> {
    let Some(ident) = msg.get(1) else {
        return target::usage();
    };
    let py = slf.py();

    let Ok(steam_id) = ident.parse::<i64>() else {
        let database = slf.as_super().get_db()?;
        return name_search::with_known_player(player, channel, database, ident, report_last_seen);
    };
    if steam_id < 64 {
        return target::reply(channel, "Invalid SteamID64.");
    }

    let target = target::find_player(py, steam_id)?.map_or(Target::Id(steam_id), |online| {
        Target::Player(steam_id, online)
    });
    report_last_seen(&slf.as_super().get_db()?, channel, &target)
}

pub(super) fn current_time(
    msg: &[String],
    channel: &Bound<'_, AbstractChannel>,
) -> PyResult<Option<i32>> {
    let mut offset = i64::from(ZonedDateTime::now().offset().seconds()).div_euclid(3600);

    if let Some(requested) = msg.get(1) {
        match requested.parse::<i64>() {
            Ok(requested) if requested.abs() < 24 => offset = requested,
            _ => return target::reply(channel, "Unintelligible time zone offset."),
        }
    }

    let zone = i32::try_from(offset * 3600)
        .ok()
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .ok_or_else(|| {
            cold_path();
            PyValueError::new_err("time zone offset out of range")
        })?;
    let current = Timestamp::now()
        .to_zoned_datetime(TimeZone::fixed(zone))
        .strftime(TIME_FORMAT);

    let message = match offset {
        0 => format!("The current time is: ^6{current} UTC"),
        offset if offset > 0 => format!("The current time is: ^6{current} UTC+{offset}"),
        offset => format!("The current time is: ^6{current} UTC{offset}"),
    };
    target::reply(channel, &message)
}

pub(super) fn about(py: Python<'_>, player: &Bound<'_, Player>) -> PyResult<Option<i32>> {
    let shinqlx = py.import(intern!(py, "shinqlx"))?;
    tell(
        player,
        &format!(
            "shinqlx: ^6{}^7 - Plugins: ^6{}",
            env!("SHINQLX_VERSION"),
            shinqlx.getattr(intern!(py, "__plugins_version__"))?
        ),
    )?;
    tell(
        player,
        "See ^6github.com/mgaertne/shinqlx^7 for more info about the mod and its commands.",
    )?;
    target::stop_all()
}
