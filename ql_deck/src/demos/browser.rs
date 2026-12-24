//! What the user looks at and has chosen, without any user interface.

use alloc::string::String;
use alloc::vec::Vec;

use ql_sqx::PrivateMessages;
use ql_sqx::sidecar::PlayerEntry;

use super::conversion::Choice;
use super::order::{Column, Order};
use super::selection::PlayerSelection;
use super::source::Recording;

/// Where the selection goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// To the recording above.
    Previous,
    /// To the recording below.
    Next,
    /// To the first recording.
    First,
    /// To the last recording.
    Last,
}

/// Whether every word is part of the name, the map, the game type or a player of the recording.
fn matches(recording: &Recording, search: &str) -> bool {
    if search.trim().is_empty() {
        return true;
    }
    let described = recording.sidecar().into_iter().flat_map(|sidecar| {
        let players = sidecar
            .players
            .iter()
            .map(|player| ql_sqx::without_colors(&player.name));
        [sidecar.map.clone(), sidecar.gametype.clone()]
            .into_iter()
            .chain(players)
    });
    let texts: Vec<String> = core::iter::once(recording.name.clone())
        .chain(described)
        .map(|text| text.to_lowercase())
        .collect();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| texts.iter().any(|text| text.contains(word)))
}

/// The list of recordings, its filter and what is chosen in it.
#[derive(Debug)]
pub struct Browser {
    recordings: Vec<Recording>,
    finished_only: bool,
    search: String,
    selected: Option<String>,
    chosen: PlayerSelection,
    private_messages: PrivateMessages,
    order: Order,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            recordings: Vec::new(),
            finished_only: true,
            search: String::new(),
            selected: None,
            chosen: PlayerSelection::default(),
            private_messages: PrivateMessages::Omit,
            order: Order::default(),
        }
    }
}

impl Browser {
    /// Replaces the list, keeping the selection as far as it still applies.
    pub fn show(&mut self, recordings: Vec<Recording>) {
        let players_before = self.players().to_vec();
        self.recordings = recordings;
        if self.players() != players_before {
            self.set_all_chosen(true);
        }
        self.forget_hidden_selection();
    }

    /// The recordings that pass the filter, in the chosen order.
    pub fn visible(&self) -> impl Iterator<Item = &Recording> {
        let mut visible: Vec<_> = self
            .recordings
            .iter()
            .filter(|recording| !self.finished_only || recording.is_finished())
            .filter(|recording| matches(recording, &self.search))
            .collect();
        visible.sort_by(|left, right| self.order.compare(left, right));
        visible.into_iter()
    }

    /// How the list is sorted.
    pub fn order(&self) -> Order {
        self.order
    }

    /// Sorts by a column; picking the same one again turns the order around.
    pub fn sort_by(&mut self, column: Column) {
        self.order = self.order.picking(column);
    }

    /// How many recordings are hidden because they are not finished.
    pub fn hidden(&self) -> usize {
        if !self.finished_only {
            return 0;
        }
        self.recordings
            .iter()
            .filter(|recording| !recording.is_finished())
            .count()
    }

    /// What the list is searched for.
    pub fn search(&self) -> &str {
        &self.search
    }

    /// Shows only recordings whose name, map, game type or players hold every word.
    pub fn set_search(&mut self, search: String) {
        self.search = search;
        self.forget_hidden_selection();
    }

    /// Whether only finished recordings are shown.
    pub fn finished_only(&self) -> bool {
        self.finished_only
    }

    /// Shows only finished recordings, or all of them.
    pub fn set_finished_only(&mut self, finished_only: bool) {
        self.finished_only = finished_only;
        self.forget_hidden_selection();
    }

    /// Selects a recording, with all its players chosen if it was not selected before.
    pub fn select(&mut self, name: &str) {
        if self.selected.as_deref() != Some(name) {
            self.selected = Some(name.into());
            self.set_all_chosen(true);
        }
    }

    /// The name of the visible recording a step leads to. Without a selection it starts at the nearer end.
    pub fn neighbor(&self, step: Step) -> Option<&str> {
        let names: Vec<_> = self
            .visible()
            .map(|recording| recording.name.as_str())
            .collect();
        let last = names.len().checked_sub(1)?;
        let current = names
            .iter()
            .position(|&name| Some(name) == self.selected.as_deref());
        let position = match (step, current) {
            (Step::First, _) | (Step::Next, None) => 0,
            (Step::Last, _) | (Step::Previous, None) => last,
            (Step::Previous, Some(current)) => current.saturating_sub(1),
            (Step::Next, Some(current)) => last.min(current + 1),
        };
        names.get(position).copied()
    }

    /// The selected recording.
    pub fn selected(&self) -> Option<&Recording> {
        let name = self.selected.as_deref()?;
        self.recordings
            .iter()
            .find(|recording| recording.name == name)
    }

    /// The players the selected recording lists.
    pub fn players(&self) -> &[PlayerEntry] {
        self.selected()
            .and_then(Recording::sidecar)
            .map_or(&[], |sidecar| &sidecar.players)
    }

    /// Whether the player at this position of [`Browser::players`] is chosen.
    pub fn is_chosen(&self, position: usize) -> bool {
        self.chosen.contains(position)
    }

    /// Chooses the player at this position, or takes the choice back.
    pub fn set_chosen(&mut self, position: usize, chosen: bool) {
        let listed = position < self.players().len();
        self.chosen.set(position, chosen && listed);
    }

    /// Chooses all listed players or none.
    pub fn set_all_chosen(&mut self, chosen: bool) {
        self.chosen = if chosen {
            PlayerSelection::all(self.players().len())
        } else {
            PlayerSelection::default()
        };
    }

    pub(super) fn chosen(&self) -> &PlayerSelection {
        &self.chosen
    }

    pub(super) fn set_selection(&mut self, chosen: PlayerSelection) {
        self.chosen = chosen;
    }

    /// Whether demos keep team chat and tells.
    pub fn private_messages(&self) -> PrivateMessages {
        self.private_messages
    }

    /// Keeps team chat and tells in the demos, or leaves them out.
    pub fn set_private_messages(&mut self, private_messages: PrivateMessages) {
        self.private_messages = private_messages;
    }

    /// Whose demos to write, `None` while there is nothing to convert. A recording that lists nobody is
    /// converted for everyone.
    pub fn choice(&self) -> Option<Choice> {
        self.selected()?;
        self.chosen.choice(self.players())
    }

    fn forget_hidden_selection(&mut self) {
        let is_visible = self
            .visible()
            .any(|recording| Some(recording.name.as_str()) == self.selected.as_deref());
        if !is_visible {
            self.selected = None;
            self.chosen = PlayerSelection::default();
        }
    }
}

#[cfg(test)]
mod browser_tests {
    use pretty_assertions::assert_eq;
    use ql_sqx::sidecar::Sidecar;
    use rstest::rstest;

    use super::*;
    use crate::demos::source::Description;

    fn player(client_id: u8) -> PlayerEntry {
        PlayerEntry {
            steam_id: u64::from(client_id),
            name: "Someone".into(),
            client_id,
        }
    }

    fn recording(name: &str, ended: Option<u64>, players: u8) -> Recording {
        Recording {
            name: name.into(),
            bytes: 1,
            description: Description::Known(Box::new(Sidecar {
                ended,
                players: (0..players).map(player).collect(),
                ..Sidecar::default()
            })),
        }
    }

    fn browser() -> Browser {
        let mut browser = Browser::default();
        browser.show(Vec::from([
            recording("running", None, 1),
            recording("match", Some(1), 2),
            recording("empty", Some(1), 0),
        ]));
        browser
    }

    fn names(browser: &Browser) -> Vec<&str> {
        browser
            .visible()
            .map(|recording| recording.name.as_str())
            .collect()
    }

    #[test]
    fn only_finished_recordings_are_shown_at_first() {
        let mut browser = browser();

        assert_eq!(names(&browser), ["match", "empty"]);
        assert_eq!(browser.hidden(), 1);
        browser.set_finished_only(false);
        assert_eq!(names(&browser), ["running", "match", "empty"]);
    }

    #[test]
    fn steps_follow_the_chosen_order() {
        let mut browser = browser();
        let mut later = recording("later", Some(9), 0);
        if let Description::Known(sidecar) = &mut later.description {
            sidecar.started = 5;
        }
        browser.show(Vec::from([recording("match", Some(1), 2), later]));
        assert_eq!(names(&browser), ["later", "match"]);

        browser.sort_by(Column::Start);

        assert_eq!(names(&browser), ["match", "later"]);
        assert_eq!(browser.neighbor(Step::First), Some("match"));
    }

    #[test]
    fn hiding_the_selected_recording_ends_the_selection() {
        let mut browser = browser();
        browser.set_finished_only(false);
        browser.select("running");

        browser.set_finished_only(true);

        assert_eq!(browser.selected(), None);
        assert_eq!(browser.choice(), None);
    }

    #[rstest]
    #[case::down_from_nothing(None, Step::Next, "match")]
    #[case::up_from_nothing(None, Step::Previous, "empty")]
    #[case::down(Some("match"), Step::Next, "empty")]
    #[case::down_at_the_end(Some("empty"), Step::Next, "empty")]
    #[case::up(Some("empty"), Step::Previous, "match")]
    #[case::up_at_the_start(Some("match"), Step::Previous, "match")]
    #[case::first(Some("empty"), Step::First, "match")]
    #[case::last(None, Step::Last, "empty")]
    fn steps_lead_through_the_visible_recordings(
        #[case] selected: Option<&str>,
        #[case] step: Step,
        #[case] expected: &str,
    ) {
        let mut browser = browser();
        if let Some(selected) = selected {
            browser.select(selected);
        }

        assert_eq!(browser.neighbor(step), Some(expected));
    }

    #[test]
    fn an_empty_list_has_no_neighbors() {
        assert_eq!(Browser::default().neighbor(Step::Next), None);
    }

    #[test]
    fn the_choice_follows_the_chosen_players() {
        let mut browser = browser();
        browser.select("match");
        assert_eq!(browser.choice(), Some(Choice::Everyone));
        browser.set_all_chosen(false);
        assert_eq!(browser.choice(), None);

        browser.set_chosen(1, true);
        browser.set_chosen(7, true);
        assert_eq!(
            browser.choice(),
            Some(Choice::Players {
                chosen: Vec::from([player(1)]),
                listed: Vec::from([player(0), player(1)]),
            })
        );

        browser.set_all_chosen(true);
        assert_eq!(browser.choice(), Some(Choice::Everyone));
        browser.set_all_chosen(false);
        assert_eq!(browser.choice(), None);
    }

    #[test]
    fn a_recording_that_lists_nobody_is_converted_for_everyone() {
        let mut browser = browser();

        browser.select("empty");

        assert_eq!(browser.choice(), Some(Choice::Everyone));
    }

    #[test]
    fn chosen_players_survive_a_refresh_only_while_the_list_stays_the_same() {
        let mut browser = browser();
        browser.select("match");
        browser.set_chosen(0, false);

        browser.show(Vec::from([recording("match", Some(1), 2)]));
        assert!(!browser.is_chosen(0));

        browser.show(Vec::from([recording("match", Some(1), 3)]));
        assert!(browser.is_chosen(0));

        browser.show(Vec::new());
        assert_eq!(browser.selected(), None);
    }

    #[rstest]
    #[case::nothing("", &["match", "empty"])]
    #[case::map("RAIL", &["match"])]
    #[case::player("some", &["match"])]
    #[case::both("some quarry", &[])]
    #[case::name("emp", &["empty"])]
    fn the_list_is_searched_for_maps_and_players(#[case] search: &str, #[case] expected: &[&str]) {
        let mut with_map = recording("match", Some(1), 2);
        if let Description::Known(sidecar) = &mut with_map.description {
            sidecar.map = "rail_yard".into();
        }
        let mut browser = Browser::default();
        browser.show(Vec::from([with_map, recording("empty", Some(1), 0)]));

        browser.set_search(search.into());

        assert_eq!(names(&browser), expected);
    }
}
