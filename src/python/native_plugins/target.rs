use pyo3::intern;

use super::{departures::RecentDepartures, tell, without_trailing_color_reset};
use crate::python::{
    AbstractChannel, Player, PlayerMethods, Plugin, PythonReturnCodes, plugin,
    plugin::TargetLookup, prelude::*,
};

pub(super) const INVALID_CLIENT_ID: &str =
    "Invalid client ID. Use either a client ID or a SteamID64.";

pub(super) enum Target<'py> {
    Id(i64),
    Player(i64, Bound<'py, Player>),
    /// Someone who is not connected, found by name.
    Offline(i64, String),
}

impl Target<'_> {
    pub(super) fn steam_id(&self) -> i64 {
        match self {
            Target::Id(steam_id) | Target::Player(steam_id, _) | Target::Offline(steam_id, _) => {
                *steam_id
            }
        }
    }

    pub(super) fn player(&self) -> Option<&Bound<'_, Player>> {
        match self {
            Target::Id(_) | Target::Offline(..) => None,
            Target::Player(_, player) => Some(player),
        }
    }
}

pub(super) fn reply(channel: &Bound<'_, AbstractChannel>, message: &str) -> PyResult<Option<i32>> {
    channel
        .call_method1(intern!(channel.py(), "reply"), (message,))
        .map(|_| None)
}

/// Ends the processing of the command when the target has already been reported to the caller.
pub(super) fn stop_all() -> PyResult<Option<i32>> {
    Ok(Some(PythonReturnCodes::RET_STOP_ALL as i32))
}

pub(super) fn usage() -> PyResult<Option<i32>> {
    Ok(Some(PythonReturnCodes::RET_USAGE as i32))
}

pub(super) fn find_player<'py>(
    py: Python<'py>,
    ident: i64,
) -> PyResult<Option<Bound<'py, Player>>> {
    Plugin::players(&py.get_type::<Plugin>())?
        .into_iter()
        .find(|player| i64::from(player.id) == ident || player.steam_id == ident)
        .map(|player| Bound::new(py, player))
        .transpose()
}

pub(super) fn resolve_target<'py>(py: Python<'py>, ident: i64) -> PyResult<Option<Target<'py>>> {
    if !(0..64).contains(&ident) {
        return Ok(Some(Target::Id(ident)));
    }

    let Some(player) = find_player(py, ident)? else {
        return Ok(None);
    };
    Ok(Some(Target::Player(player.get_steam_id(), player)))
}

pub(super) enum Resolution<'py> {
    Target(Target<'py>),
    UnknownClientId,
    Reported,
}

pub(super) fn resolve_text<'py>(
    py: Python<'py>,
    caller: &Bound<'py, Player>,
    text: &str,
) -> PyResult<Resolution<'py>> {
    let text = text.trim();
    if let Ok(ident) = text.parse::<i64>() {
        return Ok(
            resolve_target(py, ident)?.map_or(Resolution::UnknownClientId, Resolution::Target)
        );
    }

    let Some(found) =
        Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), caller.as_any(), text, None)?
    else {
        return Ok(Resolution::Reported);
    };
    Ok(Resolution::Target(Target::Player(
        found.get_steam_id(),
        found,
    )))
}

const LISTED_CANDIDATES: usize = 10;

/// Someone found by name who is not in the list of players.
pub(super) struct Candidate {
    pub(super) steam_id: i64,
    pub(super) name: String,
}

pub(super) fn tell_candidates(
    caller: &Bound<'_, Player>,
    text: &str,
    candidates: &[Candidate],
) -> PyResult<()> {
    tell(
        caller,
        &format!(
            "A total of ^6{}^7 players matched for {text}:",
            candidates.len()
        ),
    )?;
    let mut lines = candidates
        .iter()
        .take(LISTED_CANDIDATES)
        .map(|found| format!("  {}^6:^7 {}", found.steam_id, found.name))
        .collect::<Vec<_>>();
    if let Some(more @ 1..) = candidates.len().checked_sub(LISTED_CANDIDATES) {
        lines.push(format!("  and ^6{more}^7 more, please be more precise."));
    }
    tell(caller, &lines.join("\n"))
}

/// Like [`resolve_text`], but a name that no connected player has also stands for someone who left
/// lately.
pub(super) fn resolve_with_departures<'py>(
    py: Python<'py>,
    caller: &Bound<'py, Player>,
    text: &str,
    departures: &RecentDepartures,
) -> PyResult<Resolution<'py>> {
    let text = text.trim();
    if !matches_no_connected_player(py, text)? {
        return resolve_text(py, caller, text);
    }

    let mut departed = departures.matching(text);
    if departed.len() > 1 {
        return tell_candidates(caller, text, &departed).map(|()| Resolution::Reported);
    }
    match departed.pop() {
        Some(found) => absent_target(py, found).map(Resolution::Target),
        None => resolve_text(py, caller, text),
    }
}

/// Whether the text is a name, rather than a number, that nobody on the server has.
pub(super) fn matches_no_connected_player(py: Python<'_>, text: &str) -> PyResult<bool> {
    if text.parse::<i64>().is_ok() {
        return Ok(false);
    }
    let players = Plugin::players(&py.get_type::<Plugin>())?
        .into_iter()
        .map(|player| Bound::new(py, player))
        .collect::<PyResult<_>>()?;
    Ok(matches!(
        plugin::lookup_target(players, text),
        TargetLookup::NotFound
    ))
}

/// The target for someone found by name away from the list of players, who may be back by now.
pub(super) fn absent_target<'py>(py: Python<'py>, found: Candidate) -> PyResult<Target<'py>> {
    Ok(match find_player(py, found.steam_id)? {
        Some(player) => Target::Player(found.steam_id, player),
        None => Target::Offline(found.steam_id, found.name),
    })
}

pub(super) fn display_name(target: &Target<'_>) -> PyResult<String> {
    match target {
        Target::Id(steam_id) => Ok(steam_id.to_string()),
        Target::Offline(steam_id, name) => Ok(format!("{name}^7 (^6{steam_id}^7)")),
        Target::Player(_, player) => {
            Ok(without_trailing_color_reset(&player.get_name()).to_owned())
        }
    }
}
