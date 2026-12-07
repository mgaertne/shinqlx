use core::hint::cold_path;

use pyo3::exceptions::PyValueError;
use tap::TryConv;

use super::validate_client_id;
use crate::{
    composition, domain::entity_control::EntityChange, engine::types::meansOfDeath_t,
    python::prelude::*,
};

/// Kills a player in the game with a means of death.
#[pyfunction]
#[pyo3(name = "slay_with_mod")]
pub(crate) fn pyshinqlx_slay_with_mod(
    py: Python<'_>,
    client_id: i32,
    mean_of_death: i32,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        mean_of_death.try_conv::<meansOfDeath_t>().map_or_else(
            |_| {
                cold_path();
                Err(PyValueError::new_err(
                    "means of death needs to be a valid enum value.",
                ))
            },
            |_| {
                Ok(composition::entity_control()
                    .apply(client_id, EntityChange::Slay(mean_of_death)))
            },
        )
    })
}

#[cfg(test)]
mod slay_with_mod_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        engine::types::meansOfDeath_t,
        python::{embed::pyshinqlx_slay_with_mod, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_slay_with_mod(py, 21, meansOfDeath_t::MOD_TRIGGER_HURT as i32);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_for_client_id_too_small(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result =
                    pyshinqlx_slay_with_mod(py, -1, meansOfDeath_t::MOD_TRIGGER_HURT as i32);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_for_client_id_too_large(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result =
                    pyshinqlx_slay_with_mod(py, 666, meansOfDeath_t::MOD_TRIGGER_HURT as i32);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_for_invalid_means_of_death(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_slay_with_mod(py, 2, 12345);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_slays_an_existing_game_client(_pyshinqlx_setup: ()) {
        let control = MemoryEntityControl::default().with_entity(2);
        let _control = replace_entity_control(control.clone());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| {
                pyshinqlx_slay_with_mod(py, 2, meansOfDeath_t::MOD_PROXIMITY_MINE as i32)
            });
            assert_eq!(result.expect("result was not OK"), true);
        });

        assert_eq!(
            control.calls(),
            [EntityCall::Change(
                2,
                EntityChange::Slay(meansOfDeath_t::MOD_PROXIMITY_MINE as i32)
            )]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn slay_with_mod_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let _control = replace_entity_control(MemoryEntityControl::default());

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| {
                pyshinqlx_slay_with_mod(py, 2, meansOfDeath_t::MOD_CRUSH as i32)
            });
            assert_eq!(result.expect("result was not OK"), false);
        });
    }
}
