use super::validate_client_id;
use crate::{
    composition,
    domain::player_control::PlayerChange,
    python::{Holdable, prelude::*},
};

/// Sets a player's holdable item.
#[pyfunction]
#[pyo3(name = "set_holdable")]
pub(crate) fn pyshinqlx_set_holdable(
    py: Python<'_>,
    client_id: i32,
    holdable: i32,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control().apply(
            client_id,
            PlayerChange::Holdable(Holdable::from(holdable).into()),
        ))
    })
}

#[cfg(test)]
mod set_holdable_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        prelude::*,
        python::{Holdable, embed::pyshinqlx_set_holdable, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_holdable(py, 21, Holdable::Kamikaze as i32);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_for_client_id_too_small(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_set_holdable(py, -1, Holdable::Invulnerability as i32);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_for_client_id_too_large(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_set_holdable(py, 666, Holdable::Teleporter as i32);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_for_existing_game_client(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result =
                Python::attach(|py| pyshinqlx_set_holdable(py, 2, Holdable::Kamikaze as i32));
            assert_eq!(result.expect("result was not OK"), true);
        });

        assert_eq!(
            control.applied(),
            [(2, PlayerChange::Holdable(Holdable::Kamikaze as i32))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_turns_unknown_values_into_no_holdable(_pyshinqlx_setup: ()) {
        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| pyshinqlx_set_holdable(py, 2, 666));
            assert_eq!(result.expect("result was not OK"), true);
        });

        assert_eq!(control.applied(), [(2, PlayerChange::Holdable(0))]);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_holdable_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        MockGameEntityBuilder::default()
            .with_game_client(|| Err(QuakeLiveEngineError::MainEngineNotInitialized))
            .run(predicate::always(), || {
                MockEngineBuilder::default().with_max_clients(16).run(|| {
                    let result = Python::attach(|py| {
                        pyshinqlx_set_holdable(py, 2, Holdable::Invulnerability as i32)
                    });
                    assert_eq!(result.expect("result was not OK"), false);
                });
            });
    }
}
