use derive_more::Display;

use super::string_enums::EntityType;
use crate::domain::entities::EntityView;
use crate::python::Vector3;
use crate::python::prelude::*;

/// A snapshot of an entity.
#[pyclass(
    module = "_shinqlx",
    name = "EntityInfo",
    frozen,
    get_all,
    str,
    from_py_object
)]
#[derive(Debug, PartialEq, Clone, Display)]
#[display(
    "EntityInfo(id={id}, classname={classname}, etype={etype}, type_id={type_id}, \
    position={position}, in_use={in_use})"
)]
pub(crate) struct EntityInfo {
    /// The number of the entity.
    pub(crate) id: i32,
    /// The classname of the entity, e.g. `"item_armor_body"`; empty for a slot that is not in use.
    pub(crate) classname: String,
    /// The type of the entity, which equals a member of `EntityTypes`.
    pub(crate) etype: String,
    /// The number of the type in the engine; for events `ET_EVENTS` (13) plus the number of the event.
    pub(crate) type_id: i32,
    /// The position of the entity.
    pub(crate) position: Vector3,
    /// Whether the entity is in use.
    pub(crate) in_use: bool,
}

#[pymethods]
impl EntityInfo {
    fn __repr__(&self) -> String {
        format!("{self}")
    }
}

impl From<EntityView> for EntityInfo {
    fn from(view: EntityView) -> Self {
        let [x, y, z] = view.origin;
        Self {
            id: view.id,
            classname: view.classname,
            etype: EntityType::from(view.entity_type).as_str().to_string(),
            type_id: view.entity_type,
            position: Vector3::from((x, y, z)),
            in_use: view.in_use,
        }
    }
}
