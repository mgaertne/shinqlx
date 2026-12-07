use super::validate_client_id;
use crate::{composition, domain::player_control::PlayerChange, python::prelude::*};

/// Spawns a player.
#[pyfunction]
#[pyo3(name = "player_spawn")]
pub(crate) fn pyshinqlx_player_spawn(py: Python<'_>, client_id: i32) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control().apply(client_id, PlayerChange::Spawn))
    })
}

#[cfg(test)]
mod player_spawn_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        python::{embed::pyshinqlx_player_spawn, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_spawn_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_player_spawn(py, 21);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_spawn_for_client_id_too_small(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_player_spawn(py, -1);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_spawn_for_client_id_too_large(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_player_spawn(py, 666);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_spawn_for_existing_game_client(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| pyshinqlx_player_spawn(py, 2));
            assert_eq!(result.expect("result was not OK"), true);
        });

        assert_eq!(control.applied(), [(2, PlayerChange::Spawn)]);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn player_spawn_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| pyshinqlx_player_spawn(py, 2));
            assert_eq!(result.expect("result was not OK"), false);
        });

        assert_eq!(control.applied(), []);
    }
}
