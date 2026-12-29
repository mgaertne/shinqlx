use crate::python::prelude::*;
use crate::python::{Player, clean_text};

pub(super) fn players_matching_name<'py>(
    players: Vec<Bound<'py, Player>>,
    name: &str,
) -> Vec<Bound<'py, Player>> {
    if name.is_empty() {
        return players;
    }

    let cleaned_text = clean_text(&name).to_lowercase();
    players
        .into_iter()
        .filter(|player| {
            clean_text(&*player.get().name.read())
                .to_lowercase()
                .contains(&cleaned_text)
        })
        .collect()
}

pub(in crate::python) enum TargetLookup<'py> {
    Found(Bound<'py, Player>),
    NotFound,
    Ambiguous(Vec<Bound<'py, Player>>),
}

fn client_id_of_target(target: &str) -> Option<i32> {
    let digits = target
        .strip_prefix("id:")
        .or_else(|| target.strip_prefix("id="))
        .unwrap_or(target);
    if !(1..=2).contains(&digits.len()) || !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|id| (0..64).contains(id))
}

pub(in crate::python) fn lookup_target<'py>(
    players: Vec<Bound<'py, Player>>,
    target: &str,
) -> TargetLookup<'py> {
    if let Some(found) = client_id_of_target(target)
        .and_then(|id| players.iter().find(|player| player.get().id == id))
    {
        return TargetLookup::Found(found.to_owned());
    }

    if let Some(found) = target.trim().parse::<i64>().ok().and_then(|steam_id| {
        players
            .iter()
            .find(|player| player.get().steam_id == steam_id)
    }) {
        return TargetLookup::Found(found.to_owned());
    }

    let mut matches = players_matching_name(players, target);
    match matches.len() {
        0 => TargetLookup::NotFound,
        1 => matches
            .pop()
            .map_or(TargetLookup::NotFound, TargetLookup::Found),
        _ => TargetLookup::Ambiguous(matches),
    }
}
