use core::hint::cold_path;

use pyo3::exceptions::PyValueError;

use crate::composition;
use crate::python::prelude::*;

/// Spawns an item at the given coordinates.
#[pyfunction]
#[pyo3(name = "spawn_item")]
pub(crate) fn pyshinqlx_spawn_item(
    py: Python<'_>,
    item_id: i32,
    x: i32,
    y: i32,
    z: i32,
) -> PyResult<bool> {
    py.detach(|| {
        let max_items = composition::entities().item_count();
        if !(1..max_items).contains(&item_id) {
            cold_path();
            return Err(PyValueError::new_err(format!(
                "item_id needs to be a number from 1 to {}.",
                max_items - 1
            )));
        }

        composition::entity_control().spawn_item(item_id, [x, y, z]);

        Ok(true)
    })
}

#[cfg(test)]
mod spawn_item_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyValueError;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_spawn_item;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn spawn_item_for_too_small_item_id(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default().with_items(&["item"]));

        Python::attach(|py| {
            let result = pyshinqlx_spawn_item(py, -1, 0, 0, 0);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn spawn_item_for_too_large_item_id(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default().with_items(&["item"; 64]));

        Python::attach(|py| {
            let result = pyshinqlx_spawn_item(py, 64, 0, 0, 0);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn spawn_item_spawns_item(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default().with_items(&["item"; 64]));
        let control = MemoryEntityControl::default();
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| pyshinqlx_spawn_item(py, 42, 1, 2, 3));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(control.calls(), [EntityCall::SpawnItem(42, [1, 2, 3])]);
    }
}
