use core::hint::cold_path;

use pyo3::exceptions::PyValueError;

use crate::composition;
use crate::python::prelude::*;

/// Forces all weapons to a respawn time, overriding custom respawn times of the map.
#[pyfunction]
#[pyo3(name = "force_weapon_respawn_time")]
pub(crate) fn pyshinqlx_force_weapon_respawn_time(
    py: Python<'_>,
    respawn_time: i32,
) -> PyResult<bool> {
    py.detach(|| {
        if respawn_time < 0 {
            cold_path();
            return Err(PyValueError::new_err(
                "respawn time needs to be an integer 0 or greater",
            ));
        }

        composition::entity_control().set_weapon_respawn_time(respawn_time);

        Ok(true)
    })
}

#[cfg(test)]
mod force_weapon_respawn_time_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyValueError;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_force_weapon_respawn_time;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_weapon_respawn_time_with_too_small_respawn_time(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_force_weapon_respawn_time(py, -1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_weapon_respawn_time_hands_the_time_to_the_entity_control(_pyshinqlx_setup: ()) {
        let control = MemoryEntityControl::default();
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| pyshinqlx_force_weapon_respawn_time(py, 20));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(control.calls(), [EntityCall::SetWeaponRespawnTime(20)]);
    }
}
