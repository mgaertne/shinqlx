use core::hint::cold_path;

use pyo3::exceptions::PyValueError;

use crate::composition;
use crate::engine::types::MAX_GENTITIES;
use crate::python::prelude::*;

/// Gets a list of the entities that target a given entity.
#[pyfunction]
#[pyo3(name = "get_targetting_entities")]
pub(crate) fn pyshinqlx_get_entity_targets(py: Python<'_>, entity_id: i32) -> PyResult<Vec<u32>> {
    py.detach(|| {
        if !(0..MAX_GENTITIES as i32).contains(&entity_id) {
            cold_path();
            return Err(PyValueError::new_err(format!(
                "entity_id need to be between 0 and {}.",
                MAX_GENTITIES - 1
            )));
        }

        Ok(composition::entities().targetting(entity_id))
    })
}

#[cfg(test)]
mod get_entity_targets_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyValueError;
    use rstest::rstest;

    use crate::engine::types::MAX_GENTITIES;
    use crate::python::embed::pyshinqlx_get_entity_targets;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_entity_targets_for_too_small_entity_id(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_entity_targets(py, -1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_entity_targets_for_too_large_entity_id(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_entity_targets(py, MAX_GENTITIES as i32);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_entity_targets_for_valid_entity_id_with_no_targetting_entities(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default());
        let result = Python::attach(|py| pyshinqlx_get_entity_targets(py, 2));
        assert_eq!(result.expect("result was not OK"), Vec::<u32>::new());
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_entity_targets_for_valid_entity_id_with_targetting_entities(_pyshinqlx_setup: ()) {
        let _entities =
            replace_entities(MemoryEntities::default().with_targetting(2, vec![42, 21, 1337]));
        let result = Python::attach(|py| pyshinqlx_get_entity_targets(py, 2));
        assert_eq!(result.expect("result was not OK"), vec![42, 21, 1337]);
    }
}
