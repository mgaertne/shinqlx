//! The entities of the game as the plugins see them: the items lying in the map, the triggers, the
//! movers and the rest.
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{EntityChange, EntityInfo, Host};
//!
//! let host = MemoryHost::default()
//!     .with_entity(EntityInfo::new(200, "item_armor_body", 2, [64.0, 0.0, 16.0], true));
//!
//! let items: Vec<_> = host
//!     .entities(true)
//!     .unwrap()
//!     .into_iter()
//!     .filter(EntityInfo::is_item)
//!     .collect();
//! assert_eq!(items[0].classname, "item_armor_body");
//!
//! host.change_entity(items[0].id, EntityChange::Free).unwrap();
//! ```

use crate::abi::entity_change as change;
use crate::codec::{FIELD, ITEM, clean};
use crate::host::HostError;

/// The raw number of the type of the items that lie in the map.
pub const ENTITY_TYPE_ITEM: i32 = 2;

/// An entity of the game.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct EntityInfo {
    /// The number of the entity.
    pub id: i32,
    /// The classname of the entity, `item_armor_body` for example; empty for a slot that is not in
    /// use.
    pub classname: String,
    /// The number of the type of the entity in the engine, [`ENTITY_TYPE_ITEM`] for an item.
    pub entity_type: i32,
    /// Where the entity is.
    pub position: [f32; 3],
    /// Whether the entity is in use.
    pub in_use: bool,
}

impl EntityInfo {
    /// An entity with the number, classname, type, position and state.
    #[must_use]
    pub fn new(
        id: i32,
        classname: impl Into<String>,
        entity_type: i32,
        position: [f32; 3],
        in_use: bool,
    ) -> Self {
        Self {
            id,
            classname: classname.into(),
            entity_type,
            position,
            in_use,
        }
    }

    /// Whether the entity is an item that lies in the map.
    #[must_use]
    pub fn is_item(&self) -> bool {
        self.entity_type == ENTITY_TYPE_ITEM
    }
}

/// What can be done to a single entity that is in use.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum EntityChange {
    /// Frees the entity, an item or a trigger for example.
    Free,
    /// Puts the entity at a standstill at the position.
    Move([f32; 3]),
    /// Turns an item into the item with the number; item `0` removes it.
    ReplaceItem(i32),
}

/// Checks the classname and the keys of an entity that a plugin wants to spawn: the classname is
/// not empty, no key is `classname`, and no text holds a control character, which the text across
/// the interface could not carry.
///
/// # Errors
///
/// [`HostError::InvalidArgument`] if one of that is not so.
pub fn check_spawn(classname: &str, keys: &[(&str, &str)]) -> Result<(), HostError> {
    let clean_text = |text: &str| !text.chars().any(char::is_control);
    let valid = !classname.is_empty()
        && clean_text(classname)
        && keys.iter().all(|(key, value)| {
            !key.is_empty() && *key != "classname" && clean_text(key) && clean_text(value)
        });
    if valid {
        Ok(())
    } else {
        Err(HostError::InvalidArgument)
    }
}

pub(crate) fn encode_entities(entities: &[EntityInfo]) -> String {
    entities
        .iter()
        .map(|entity| {
            let [x, y, z] = entity.position;
            format!(
                "{}{FIELD}{}{FIELD}{}{FIELD}{x}{ITEM}{y}{ITEM}{z}{FIELD}{}",
                entity.id,
                clean(&entity.classname),
                entity.entity_type,
                u8::from(entity.in_use)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode_entity(line: &str) -> Option<EntityInfo> {
    let mut fields = line.splitn(5, FIELD);
    let id = fields.next()?.parse().ok()?;
    let classname = fields.next()?;
    let entity_type = fields.next()?.parse().ok()?;
    let mut position = fields.next()?.split(ITEM).map(|number| number.parse().ok());
    let position = [position.next()??, position.next()??, position.next()??];
    let in_use = fields.next()? == "1";
    Some(EntityInfo::new(
        id,
        classname,
        entity_type,
        position,
        in_use,
    ))
}

pub(crate) fn decode_entities(text: &str) -> Vec<EntityInfo> {
    text.lines().filter_map(decode_entity).collect()
}

pub(crate) fn encode_keys(keys: &[(&str, &str)]) -> String {
    keys.iter()
        .map(|(key, value)| format!("{key}{FIELD}{value}"))
        .collect::<Vec<_>>()
        .join(&ITEM.to_string())
}

pub(crate) fn decode_keys(text: &str) -> Vec<(String, String)> {
    text.split(ITEM)
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (key, value) = pair.split_once(FIELD)?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

pub(crate) fn change_code(change: EntityChange) -> (i32, String) {
    match change {
        EntityChange::Free => (change::FREE, String::new()),
        EntityChange::Move([x, y, z]) => (change::MOVE, format!("{x} {y} {z}")),
        EntityChange::ReplaceItem(item_id) => (change::REPLACE_ITEM, item_id.to_string()),
    }
}

pub(crate) fn change_from_code(kind: i32, text: &str) -> Option<EntityChange> {
    match kind {
        change::FREE => Some(EntityChange::Free),
        change::MOVE => {
            let mut numbers = text.split(' ').map(|number| number.parse().ok());
            Some(EntityChange::Move([
                numbers.next()??,
                numbers.next()??,
                numbers.next()??,
            ]))
        }
        change::REPLACE_ITEM => text.parse().ok().map(EntityChange::ReplaceItem),
        _ => None,
    }
}

#[cfg(test)]
mod entities_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        EntityChange, EntityInfo, change_code, change_from_code, check_spawn, decode_entities,
        decode_keys, encode_entities, encode_keys,
    };
    use crate::host::HostError;

    #[test]
    fn the_entities_survive_the_text() {
        let entities = vec![
            EntityInfo::new(70, "item_armor_body", 2, [64.5, -8.0, 16.25], true),
            EntityInfo::new(71, "", 0, [0.0, 0.0, 0.0], false),
        ];

        assert_eq!(decode_entities(&encode_entities(&entities)), entities);
        assert_eq!(decode_entities(""), Vec::new());
        assert!(entities[0].is_item());
        assert!(!entities[1].is_item());
    }

    #[test]
    fn a_broken_line_is_left_out() {
        assert_eq!(
            decode_entities("x\tfoo\t2\t1\u{1f}2\u{1f}3\t1\n7\tbar\t2\t1\u{1f}2\t1"),
            Vec::new()
        );
    }

    #[test]
    fn the_keys_survive_the_text() {
        let keys = [("wait", "2"), ("target", "spot one")];

        assert_eq!(
            decode_keys(&encode_keys(&keys)),
            [
                ("wait".to_owned(), "2".to_owned()),
                ("target".to_owned(), "spot one".to_owned())
            ]
        );
        assert_eq!(decode_keys(&encode_keys(&[])), Vec::new());
    }

    #[rstest]
    #[case(EntityChange::Free)]
    #[case(EntityChange::Move([1.5, -2.0, 3.25]))]
    #[case(EntityChange::ReplaceItem(12))]
    fn a_change_survives_its_code(#[case] change: EntityChange) {
        let (kind, text) = change_code(change);

        assert_eq!(change_from_code(kind, &text), Some(change));
    }

    #[rstest]
    #[case(1, "1 2")]
    #[case(1, "1 2 x")]
    #[case(2, "item")]
    #[case(99, "")]
    fn a_code_that_does_not_fit_is_no_change(#[case] kind: i32, #[case] text: &str) {
        assert_eq!(change_from_code(kind, text), None);
    }

    #[rstest]
    #[case("func_door", &[("wait", "2")], true)]
    #[case("func_door", &[], true)]
    #[case("", &[], false)]
    #[case("func\tdoor", &[], false)]
    #[case("func_door", &[("classname", "x")], false)]
    #[case("func_door", &[("", "x")], false)]
    #[case("func_door", &[("wait", "2\n3")], false)]
    fn the_spawn_is_checked(
        #[case] classname: &str,
        #[case] keys: &[(&str, &str)],
        #[case] valid: bool,
    ) {
        assert_eq!(
            check_spawn(classname, keys),
            if valid {
                Ok(())
            } else {
                Err(HostError::InvalidArgument)
            }
        );
    }
}
