use super::validate_client_id;
use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::prelude::*;

/// Sets noclip for a player.
#[pyfunction]
#[pyo3(name = "noclip")]
pub(crate) fn pyshinqlx_noclip(py: Python<'_>, client_id: i32, activate: bool) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control()
            .apply(client_id, PlayerChange::Noclip(activate))
            .is_ok())
    })
}

#[cfg(test)]
mod noclip_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_noclip;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn noclip_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_noclip(py, 21, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn noclip_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_noclip(py, -1, false);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn noclip_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_noclip(py, 666, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn noclip_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_noclip(py, 2, true));
        assert_eq!(result.expect("result was not OK"), false);

        assert_eq!(control.applied(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn noclip_for_entity_with_change_applied(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_noclip(py, 2, false));
        assert_eq!(result.expect("result was not OK"), true);

        assert_eq!(control.applied(), [(2, PlayerChange::Noclip(false))]);
    }
}
