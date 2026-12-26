use super::validate_client_id;
use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::Powerups;
use crate::python::prelude::*;

/// Sets a player's powerups.
#[pyfunction]
#[pyo3(name = "set_powerups")]
pub(crate) fn pyshinqlx_set_powerups(
    py: Python<'_>,
    client_id: i32,
    powerups: &Powerups,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control()
            .apply(client_id, PlayerChange::Powerups((*powerups).into()))
            .is_ok())
    })
}

#[cfg(test)]
mod set_powerups_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::Powerups;
    use crate::python::embed::pyshinqlx_set_powerups;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_powerups_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let powerups = Powerups(0, 0, 0, 0, 0, 0);

        Python::attach(|py| {
            let result = pyshinqlx_set_powerups(py, 21, &powerups);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_powerups_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let powerups = Powerups(0, 0, 0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_powerups(py, -1, &powerups);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_powerups_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let powerups = Powerups(0, 0, 0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_powerups(py, 666, &powerups);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_powerups_for_existing_game_client(_pyshinqlx_setup: ()) {
        let powerups = Powerups(1, 2, 3, 4, 5, 6);

        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_powerups(py, 2, &powerups));
        assert_eq!(result.expect("result was not OK"), true);

        assert_eq!(
            control.applied(),
            [(2, PlayerChange::Powerups([1, 2, 3, 4, 5, 6]))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_powerups_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let powerups = Powerups(0, 0, 0, 0, 0, 0);

        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_powerups(py, 2, &powerups));
        assert_eq!(result.expect("result was not OK"), false);

        assert_eq!(control.applied(), []);
    }
}
