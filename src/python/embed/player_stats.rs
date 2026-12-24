use super::validate_client_id;
use crate::composition;
use crate::python::PlayerStats;
use crate::python::prelude::*;

/// Gets the score and some basic stats of a player.
#[pyfunction]
#[pyo3(name = "player_stats")]
pub(crate) fn pyshinqlx_player_stats(
    _py: Python<'_>,
    client_id: i32,
) -> PyResult<Option<PlayerStats>> {
    {
        validate_client_id(client_id)?;

        Ok(composition::players()
            .stats(client_id)
            .map(PlayerStats::from))
    }
}

#[cfg(test)]
mod player_stats_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_player_stats;
    use crate::python::prelude::*;
    use crate::python::{PlayerStats, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_stats_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_player_stats(py, 21);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_stats_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_player_stats(py, -1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_stats_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_player_stats(py, 666);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_stats_for_game_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(16)
                .with_stats(2, pyshinqlx_test_support::default_player_stats_view()),
        );
        let result = Python::attach(|py| pyshinqlx_player_stats(py, 2));

        assert_eq!(
            result
                .expect("result was not OK")
                .expect("result was not Some"),
            PlayerStats {
                score: 42,
                kills: 7,
                deaths: 9,
                damage_dealt: 5000,
                damage_taken: 4200,
                time: 123,
                ping: 9,
            }
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_stats_for_game_entiy_with_no_game_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_player_stats(py, 2));

        assert_eq!(result.expect("result was not OK"), None);
    }
}
