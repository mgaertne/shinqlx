//! Which of the players a recording lists are to get demos.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use eframe::egui;
use ql_sqx::sidecar::PlayerEntry;

use super::conversion::Choice;

/// The chosen ones, by their positions in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PlayerSelection(BTreeSet<usize>);

impl PlayerSelection {
    /// All of this many players.
    pub(crate) fn all(count: usize) -> Self {
        Self((0..count).collect())
    }

    pub(crate) fn contains(&self, position: usize) -> bool {
        self.0.contains(&position)
    }

    pub(crate) fn set(&mut self, position: usize, chosen: bool) {
        if chosen {
            self.0.insert(position);
        } else {
            self.0.remove(&position);
        }
    }

    /// Whose demos to write, `None` while nobody is chosen. A recording that lists nobody is
    /// converted for everyone.
    pub(crate) fn choice(&self, listed: &[PlayerEntry]) -> Option<Choice> {
        if self.0.len() == listed.len() {
            return Some(Choice::Everyone);
        }
        (!self.0.is_empty()).then(|| Choice::Players {
            chosen: self
                .0
                .iter()
                .filter_map(|&position| listed.get(position).cloned())
                .collect(),
            listed: listed.to_vec(),
        })
    }
}

/// A check mark for every listed player, with buttons for all and none.
pub(crate) fn player_checkboxes(
    ui: &mut egui::Ui,
    listed: &[PlayerEntry],
    selection: &mut PlayerSelection,
) {
    if listed.is_empty() {
        ui.label("No players are listed, demos are written for everyone in the recording.");
        return;
    }
    ui.horizontal(|ui| {
        ui.strong("Players");
        if ui.button("All").clicked() {
            *selection = PlayerSelection::all(listed.len());
        }
        if ui.button("None").clicked() {
            *selection = PlayerSelection::default();
        }
    });
    for positions in grouped(listed) {
        let Some((&first, player)) = positions
            .first()
            .and_then(|first| Some((first, listed.get(*first)?)))
        else {
            continue;
        };
        let name = ql_sqx::without_colors(&player.name);
        let label = format!("{name} (client {})", player.client_id);
        let mut chosen = selection.contains(first);
        if ui.checkbox(&mut chosen, label).changed() {
            for position in positions {
                selection.set(position, chosen);
            }
        }
    }
}

/// The positions of entries that read alike: a player is listed once for every time of joining, and
/// a bot gets a new SteamID each time.
fn grouped(listed: &[PlayerEntry]) -> Vec<Vec<usize>> {
    let mut groups: Vec<((String, u8), Vec<usize>)> = Vec::new();
    for (position, player) in listed.iter().enumerate() {
        let who = (ql_sqx::without_colors(&player.name), player.client_id);
        match groups.iter_mut().find(|(known, _)| *known == who) {
            Some((_, positions)) => positions.push(position),
            None => groups.push((who, Vec::from([position]))),
        }
    }
    groups.into_iter().map(|(_, positions)| positions).collect()
}

#[cfg(test)]
mod selection_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_player_who_joined_again_is_offered_once() {
        let player = |steam_id, name: &str, client_id| PlayerEntry {
            steam_id,
            name: name.into(),
            client_id,
        };
        let listed = [
            player(7, "^1Bot", 0),
            player(8, "Other", 0),
            player(9, "Bot", 0),
            player(7, "Bot", 2),
        ];

        assert_eq!(grouped(&listed), [vec![0, 2], vec![1], vec![3]]);
    }
}
