//! The votes of the essentials plugin: vetting a called vote and passing it after a delay.

use core::sync::atomic::Ordering;

use pyo3::intern;

use super::super::{cvar_flag, cvar_float, cvar_int, target, tell};
use super::{
    Essentials, VOTE_RESOLUTION_DELAY, current_game, mappool, players_in_teams, plugin_class,
};
use crate::python;
use crate::python::prelude::*;
use crate::python::string_enums::VoteType;
use crate::python::{AbstractChannel, GameMethods, Player, Plugin, embed};

pub(super) fn decide(
    py: Python<'_>,
    channel: &Bound<'_, AbstractChannel>,
    pass_it: bool,
) -> PyResult<Option<i32>> {
    if !python::is_vote_active() {
        return target::reply(channel, "There is no active vote!");
    }
    embed::pyshinqlx_force_vote(py, pass_it).map(|_| None)
}

pub(super) fn check_called(
    slf: &Bound<'_, Essentials>,
    caller: &Bound<'_, Player>,
    vote: &str,
    args: &str,
) -> PyResult<Option<i32>> {
    let py = slf.py();
    let vote = VoteType::from(vote.to_lowercase().as_str());

    if vote == VoteType::Teamsize {
        let Ok(size) = args.trim().parse::<i64>() else {
            return Ok(None);
        };
        if size > cvar_int("qlx_teamsizeMaximum")? {
            tell(
                caller,
                "The team size is larger than what the server allows.",
            )?;
            return target::stop_all();
        }
        if size < cvar_int("qlx_teamsizeMinimum")? {
            tell(
                caller,
                "The team size is smaller than what the server allows.",
            )?;
            return target::stop_all();
        }
    }

    if let Some(mappool) = &slf.get().mappool
        && vote == VoteType::Map
        && cvar_flag("qlx_enforceMappool")?
    {
        let mut split_args = args.split_whitespace();
        let Some(map_name) = split_args.next() else {
            tell(caller, "Available maps and factories:")?;
            tell(caller, &mappool::mappool_listing(mappool, 2))?;
            return target::stop_all();
        };

        let Some(factories) = mappool.get(&map_name.to_lowercase()) else {
            return mappool::mappool_error(caller, "This map is not allowed.");
        };
        let factory = match split_args.next() {
            Some(factory) => Some(factory.to_owned()),
            None => current_game(py)?
                .map(|game| game.get_factory())
                .transpose()?,
        };
        if factory.is_some_and(|factory| !factory.is_empty() && !factories.contains(&factory)) {
            return mappool::mappool_error(caller, "This factory is not allowed on that map.");
        }
    }

    if cvar_flag("qlx_votepass")? {
        let vote_id = slf.get().vote_count.fetch_add(1, Ordering::SeqCst);
        slf.get().last_vote.store(vote_id, Ordering::SeqCst);
        let threshold = cvar_float("qlx_votepassThreshold")?;
        python::defer_delay(
            &slf.getattr(intern!(py, "force"))?,
            VOTE_RESOLUTION_DELAY,
            (threshold, vote_id),
        )?;
    }
    Ok(None)
}

pub(super) fn force(slf: &Bound<'_, Essentials>, require: f64, vote_id: i64) -> PyResult<()> {
    let py = slf.py();
    if slf.get().last_vote.load(Ordering::SeqCst) != vote_id {
        return Ok(());
    }

    if !python::is_vote_active() {
        return Ok(());
    }
    let votes = Plugin::current_vote_count(&plugin_class(py))?;
    if votes.is_none() {
        return Ok(());
    }
    let (yes_votes, no_votes) = votes.extract::<(i64, i64)>()?;
    if yes_votes <= no_votes {
        return Ok(());
    }

    if require != 0.0 {
        let players = players_in_teams(py, &["red", "blue", "free"])?;
        if players == 0 || ((yes_votes + no_votes) as f64 / players as f64) < require {
            return Ok(());
        }
    }
    embed::pyshinqlx_force_vote(py, true).map(|_| ())
}
