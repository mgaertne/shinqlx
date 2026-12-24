use alloc::collections::VecDeque;

use parking_lot::Mutex;

use super::target::Candidate;
use super::without_trailing_color_reset;
use crate::python;
use crate::python::prelude::*;
use crate::python::{Player, PlayerMethods};

const REMEMBERED_DEPARTURES: usize = 20;

/// The players who left lately, so that commands still find them by name.
#[derive(Default)]
pub(super) struct RecentDepartures(Mutex<VecDeque<(i64, String)>>);

impl RecentDepartures {
    pub(super) fn remember(&self, player: &Bound<'_, Player>) {
        let steam_id = player.get_steam_id();
        let name = without_trailing_color_reset(&player.get_name()).to_owned();
        let mut departed = self.0.lock();
        departed.retain(|(known, _)| *known != steam_id);
        departed.push_front((steam_id, name));
        departed.truncate(REMEMBERED_DEPARTURES);
    }

    /// Those whose name contains the text, ignoring case and colors, the latest first.
    pub(super) fn matching(&self, text: &str) -> Vec<Candidate> {
        let wanted = python::clean_text(&text).to_lowercase();
        if wanted.is_empty() {
            return vec![];
        }
        self.0
            .lock()
            .iter()
            .filter(|(_, name)| python::clean_text(name).to_lowercase().contains(&wanted))
            .map(|(steam_id, name)| Candidate {
                steam_id: *steam_id,
                name: name.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod departures_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{REMEMBERED_DEPARTURES, RecentDepartures};
    use crate::python::native_plugins::test_support;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    fn found(departures: &RecentDepartures, text: &str) -> Vec<(i64, String)> {
        departures
            .matching(text)
            .into_iter()
            .map(|candidate| (candidate.steam_id, candidate.name))
            .collect()
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn names_are_matched_without_case_and_colors_latest_first(_pyshinqlx_setup: ()) {
        pyo3::Python::attach(|py| {
            let departures = RecentDepartures::default();
            departures.remember(&test_support::real_player(py, 76_561, "^1Ma^2llory", ""));
            departures.remember(&test_support::real_player(py, 76_562, "Mallet", ""));
            departures.remember(&test_support::real_player(py, 76_563, "Eve", ""));

            assert_eq!(
                found(&departures, "MALL"),
                [
                    (76_562, "Mallet".to_owned()),
                    (76_561, "^1Ma^2llory".to_owned())
                ]
            );
            assert_eq!(found(&departures, "^3"), []);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn only_the_last_name_of_the_latest_departures_is_kept(_pyshinqlx_setup: ()) {
        pyo3::Python::attach(|py| {
            let departures = RecentDepartures::default();
            departures.remember(&test_support::real_player(py, 1000, "first", ""));
            departures.remember(&test_support::real_player(py, 1000, "renamed", ""));

            assert_eq!(found(&departures, "first"), []);

            for other in 0..REMEMBERED_DEPARTURES as i64 {
                departures.remember(&test_support::real_player(py, 2000 + other, "other", ""));
            }

            assert_eq!(found(&departures, "renamed"), []);
            assert_eq!(found(&departures, "other").len(), REMEMBERED_DEPARTURES);
        });
    }
}
