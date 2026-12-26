use core::hint::cold_path;

use pyo3::exceptions::PyValueError;

use crate::composition;
use crate::domain::entity_control::EntityChange;
use crate::engine::types::MAX_GENTITIES;
use crate::python::prelude::*;

fn determine_item_id(item: &Bound<PyAny>) -> PyResult<i32> {
    match item.extract::<i32>() {
        Ok(item_id) if (0..composition::entities().item_count()).contains(&item_id) => Ok(item_id),
        Ok(_) => {
            cold_path();
            Err(PyValueError::new_err(format!(
                "item2 needs to be between 0 and {}.",
                composition::entities().item_count() - 1
            )))
        }
        Err(_) => match item.extract::<String>() {
            Ok(item_classname) => item.py().detach(|| {
                let entities = composition::entities();
                (1..entities.item_count())
                    .filter(|&i| {
                        entities
                            .item_classname(i)
                            .is_some_and(|classname| classname == item_classname)
                    })
                    .take(1)
                    .next()
                    .ok_or_else(|| {
                        PyValueError::new_err(format!("invalid item classname: {item_classname}"))
                    })
            }),
            Err(_) => {
                cold_path();
                Err(PyValueError::new_err(
                    "item2 needs to be of type int or string.",
                ))
            }
        },
    }
}

/// Replaces the item of the target entities with another one.
#[pyfunction]
#[pyo3(name = "replace_items")]
pub(crate) fn pyshinqlx_replace_items(
    py: Python<'_>,
    item1: &Bound<'_, PyAny>,
    item2: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    let item2_id = determine_item_id(item2)?;
    // Note: if item_id == 0 and item_classname == NULL, then item will be removed

    match item1.extract::<i32>() {
        Ok(item1_id) if (0..MAX_GENTITIES as i32).contains(&item1_id) => py.detach(|| {
            if composition::entity_control()
                .apply(item1_id, EntityChange::ReplaceItem(item2_id))
                .is_ok()
            {
                Ok(true)
            } else {
                cold_path();
                Err(PyValueError::new_err(format!(
                    "entity #{item1_id} is not a valid game item"
                )))
            }
        }),
        Ok(_) => {
            cold_path();
            Err(PyValueError::new_err(format!(
                "item1 needs to be between 0 and {}.",
                MAX_GENTITIES - 1
            )))
        }
        Err(_) => match item1.extract::<String>() {
            Ok(item1_classname) => py.detach(|| {
                let entities = composition::entities();
                let control = composition::entity_control();
                let replaced = (0..entities.limit())
                    .filter_map(|i| entities.entity(i as i32))
                    .filter(|entity| {
                        entity.in_use && entity.is_item() && entity.classname == item1_classname
                    })
                    .filter(|entity| {
                        control
                            .apply(entity.id, EntityChange::ReplaceItem(item2_id))
                            .is_ok()
                    })
                    .count();

                Ok(replaced > 0)
            }),
            Err(_) => {
                cold_path();
                Err(PyValueError::new_err(
                    "item1 needs to be of type int or string.",
                ))
            }
        },
    }
}

#[cfg(test)]
mod replace_items_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyValueError;
    use pyo3::types::{PyInt, PyString, PyTuple};
    use rstest::rstest;

    use crate::domain::entities::ENTITY_TYPE_ITEM;
    use crate::engine::types::MAX_GENTITIES;
    use crate::python::embed::pyshinqlx_replace_items;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    fn item_names() -> Vec<&'static str> {
        let mut names = vec!["available_classname"; 42];
        names[2] = "weapon_bfg";
        names
    }

    fn entities_with_items() -> MemoryEntities {
        MemoryEntities::default().with_items(&item_names())
    }

    fn replace(item1: &Bound<'_, PyAny>, item2: &Bound<'_, PyAny>) -> PyResult<bool> {
        pyshinqlx_replace_items(item1.py(), item1, item2)
    }

    #[rstest]
    #[case(-1)]
    #[case(MAX_GENTITIES as i32)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_invalid_item1_id(_pyshinqlx_setup: (), #[case] item1: i32) {
        let _entities = replace_entities(entities_with_items());

        Python::attach(|py| {
            let result = replace(
                PyInt::new(py, item1).as_any(),
                PyInt::new(py, 1i32).as_any(),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[case(-1)]
    #[case(43)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_invalid_item2_id(_pyshinqlx_setup: (), #[case] item2: i32) {
        let _entities = replace_entities(entities_with_items());

        Python::attach(|py| {
            let result = replace(
                PyInt::new(py, 1i32).as_any(),
                PyInt::new(py, item2).as_any(),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_replaces_an_entity_with_an_id_beyond_the_item_count(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());
        let control = MemoryEntityControl::default().with_entity(500);
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| {
            replace(
                PyInt::new(py, 500i32).as_any(),
                PyInt::new(py, 2i32).as_any(),
            )
        });

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            control.calls(),
            [EntityCall::Change(500, EntityChange::ReplaceItem(2))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_item1_not_integer_nor_string(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());

        Python::attach(|py| {
            let result = replace(
                PyTuple::new(py, [1i32, 2i32])
                    .expect("this should not happen")
                    .as_ref(),
                PyInt::new(py, 1i32).as_any(),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_item2_not_integer_nor_string(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());

        Python::attach(|py| {
            let result = replace(
                PyInt::new(py, 1i32).as_any(),
                PyTuple::new(py, [1i32, 2i32])
                    .expect("this should not happen")
                    .as_ref(),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_item1_string_not_existing_classname(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items().with_entity(
            1,
            "available_classname",
            ENTITY_TYPE_ITEM,
            [0.0; 3],
            true,
        ));
        let control = MemoryEntityControl::default().with_entity(1);
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| {
            replace(
                PyString::intern(py, "not existing classname").as_ref(),
                PyInt::new(py, 1i32).as_any(),
            )
        });

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(control.calls(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_item2_string_not_existing_classname(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());

        Python::attach(|py| {
            let result = replace(
                PyInt::new(py, 1i32).as_any(),
                PyString::intern(py, "not existing classname").as_ref(),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_for_item1_id_the_control_rejects(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());
        let _control = replace_entity_control(MemoryEntityControl::default());

        Python::attach(|py| {
            let result = replace(PyInt::new(py, 1i32).as_any(), PyInt::new(py, 2i32).as_any());
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_replaces_item1_by_item2_id(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());
        let control = MemoryEntityControl::default().with_entity(1);
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| {
            replace(PyInt::new(py, 1i32).as_any(), PyInt::new(py, 2i32).as_any())
        });

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            control.calls(),
            [EntityCall::Change(1, EntityChange::ReplaceItem(2))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_replaces_item1_id_by_item2_clssname(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(entities_with_items());
        let control = MemoryEntityControl::default().with_entity(1);
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| {
            replace(
                PyInt::new(py, 1i32).as_any(),
                PyString::intern(py, "weapon_bfg").as_ref(),
            )
        });

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            control.calls(),
            [EntityCall::Change(1, EntityChange::ReplaceItem(2))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn replace_items_replaces_the_matching_items_by_item2_clssname(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(
            entities_with_items()
                .with_entity(1, "weapon_railgun", ENTITY_TYPE_ITEM, [0.0; 3], false)
                .with_entity(2, "weapon_railgun", 0, [0.0; 3], true)
                .with_entity(3, "weapon_shotgun", ENTITY_TYPE_ITEM, [0.0; 3], true)
                .with_entity(4, "weapon_railgun", ENTITY_TYPE_ITEM, [0.0; 3], true)
                .with_entity(42, "weapon_railgun", ENTITY_TYPE_ITEM, [0.0; 3], true),
        );
        let control = MemoryEntityControl::default()
            .with_entity(1)
            .with_entity(2)
            .with_entity(3)
            .with_entity(4)
            .with_entity(42);
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(|py| {
            replace(
                PyString::intern(py, "weapon_railgun").as_ref(),
                PyString::intern(py, "weapon_bfg").as_ref(),
            )
        });

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            control.calls(),
            [
                EntityCall::Change(4, EntityChange::ReplaceItem(2)),
                EntityCall::Change(42, EntityChange::ReplaceItem(2)),
            ]
        );
    }
}
