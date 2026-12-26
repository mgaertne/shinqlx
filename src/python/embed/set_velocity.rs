use super::validate_client_id;
use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::{PyResult, Python, Vector3, pyfunction};

/// Sets a player's velocity vector.
#[pyfunction]
#[pyo3(name = "set_velocity")]
pub(crate) fn pyshinqlx_set_velocity(
    py: Python<'_>,
    client_id: i32,
    velocity: &Vector3,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control()
            .apply(
                client_id,
                PlayerChange::Velocity([velocity.0 as f32, velocity.1 as f32, velocity.2 as f32]),
            )
            .is_ok())
    })
}

#[cfg(test)]
mod set_velocity_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::Vector3;
    use crate::python::embed::pyshinqlx_set_velocity;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_velocity_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let vector = Vector3(1, 2, 3);

        Python::attach(|py| {
            let result = pyshinqlx_set_velocity(py, 21, &vector);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_velocity_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let vector = Vector3(1, 2, 3);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_velocity(py, -1, &vector);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_velocity_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let vector = Vector3(1, 2, 3);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_velocity(py, 666, &vector);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_velocity_for_existing_game_client(_pyshinqlx_setup: ()) {
        let vector = Vector3(1, 2, 3);
        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_velocity(py, 2, &vector));
        assert_eq!(result.expect("result was not OK"), true);

        assert_eq!(
            control.applied(),
            [(2, PlayerChange::Velocity([1.0, 2.0, 3.0]))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_velocity_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let vector = Vector3(1, 2, 3);
        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_velocity(py, 2, &vector));
        assert_eq!(result.expect("result was not OK"), false);

        assert_eq!(control.applied(), []);
    }
}
