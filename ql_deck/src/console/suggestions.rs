//! What the command line of a console offers while the user types.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use eframe::egui;
use ql_zmq::console::{Knowledge, SessionFiles};

/// A longer list is of no help and costs time in every frame.
const MOST: usize = 100;
const LONGEST_DESCRIPTION: usize = 90;

/// The knowledge about one server and what was last offered from it.
pub(super) struct Suggestions {
    sources: Vec<SessionFiles>,
    knowledge: Knowledge,
    offered: Option<(String, Vec<egui::Suggestion>)>,
}

impl Suggestions {
    /// Offers what the files of the `sources` hold, later ones win.
    pub(super) fn new(sources: Vec<SessionFiles>) -> Self {
        Self {
            knowledge: Knowledge::load(&sources),
            sources,
            offered: None,
        }
    }

    /// Reads the files again.
    pub(super) fn reload(&mut self) {
        self.knowledge = Knowledge::load(&self.sources);
        self.forget();
    }

    /// Makes the next offer anew, because the history changed.
    pub(super) fn forget(&mut self) {
        self.offered = None;
    }

    /// What may complete the last word of `typed`; `history` holds the earlier commands, the newest first.
    pub(super) fn offer<'a>(
        &mut self,
        typed: &str,
        history: impl Iterator<Item = &'a str>,
    ) -> Vec<egui::Suggestion> {
        if typed.is_empty() {
            return Vec::new();
        }
        if let Some((of, offered)) = &self.offered
            && of == typed
        {
            return offered.clone();
        }
        let completion = self.knowledge.complete(typed, history);
        let word = completion.word(typed);
        let says_nothing_new = matches!(
            completion.suggestions.as_slice(),
            [only] if only.value == word && only.display.is_none() && only.description.is_none()
        );
        let offered: Vec<egui::Suggestion> = completion
            .suggestions
            .into_iter()
            .take(if says_nothing_new { 0 } else { MOST })
            .map(|found| {
                let suggestion = egui::Suggestion::new(found.value);
                let suggestion = match found.display {
                    Some(display) => suggestion.content(display),
                    None => suggestion,
                };
                match found.description {
                    Some(description) => suggestion.description(shortened(&description)),
                    None => suggestion,
                }
            })
            .collect();
        self.offered = Some((typed.to_string(), offered.clone()));
        offered
    }
}

fn shortened(description: &str) -> String {
    match description.char_indices().nth(LONGEST_DESCRIPTION) {
        Some((end, _)) => format!("{}…", &description[..end]),
        None => description.to_string(),
    }
}

#[cfg(test)]
mod suggestions_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn offered(suggestions: &mut Suggestions, typed: &str) -> Vec<String> {
        suggestions
            .offer(typed, [].into_iter())
            .into_iter()
            .map(|suggestion| suggestion.insert)
            .collect()
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: describes the suggestions from the built-in help texts"
    )]
    fn the_names_that_quake_brings_are_offered() {
        let mut suggestions = Suggestions::new(Vec::new());

        assert!(
            offered(&mut suggestions, "sta")
                .iter()
                .any(|name| name == "status")
        );
        assert_eq!(offered(&mut suggestions, ""), Vec::<String>::new());
        assert_eq!(
            offered(&mut suggestions, "kick 3 now"),
            Vec::<String>::new()
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: describes the suggestions from the built-in help texts"
    )]
    fn a_long_list_is_cut() {
        let mut suggestions = Suggestions::new(Vec::new());

        assert_eq!(offered(&mut suggestions, "g_").len(), MOST);
    }

    #[test]
    fn long_descriptions_are_shortened() {
        let long = "ä".repeat(LONGEST_DESCRIPTION + 1);

        assert_eq!(shortened(&long).chars().count(), LONGEST_DESCRIPTION + 1);
        assert_eq!(shortened("short"), "short");
    }
}
