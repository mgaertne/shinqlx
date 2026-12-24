use super::validate_client_id;
use crate::composition;
use crate::python::PlayerState;
use crate::python::prelude::*;

/// Gets information about the player's state in the game.
#[pyfunction]
#[pyo3(name = "player_state")]
pub(crate) fn pyshinqlx_player_state(
    _py: Python<'_>,
    client_id: i32,
) -> PyResult<Option<PlayerState>> {
    {
        validate_client_id(client_id)?;

        Ok(composition::players()
            .state(client_id)
            .map(PlayerState::from))
    }
}

#[cfg(test)]
mod player_state_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_player_state;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_state_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_player_state(py, 21);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_state_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_player_state(py, -1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_state_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_player_state(py, 666);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_state_for_client_without_game_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_player_state(py, 2));
        assert_eq!(result.expect("result was not OK"), None);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_state_transforms_from_game_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(16)
                .with_state(2, pyshinqlx_test_support::default_player_state_view()),
        );
        let result = Python::attach(|py| pyshinqlx_player_state(py, 2));
        assert_eq!(
            result.expect("result was not OK"),
            Some(pyshinqlx_test_support::default_player_state())
        );
    }
}
