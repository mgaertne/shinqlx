//! Port for reading the entities of the game.

/// The raw entity type of items lying in the map.
pub(crate) const ENTITY_TYPE_ITEM: i32 = 2;

/// What the game knows about an entity.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntityView {
    pub(crate) id: i32,
    /// Empty for a slot that is not in use.
    pub(crate) classname: String,
    pub(crate) entity_type: i32,
    pub(crate) origin: [f32; 3],
    pub(crate) in_use: bool,
}

impl EntityView {
    pub(crate) fn is_item(&self) -> bool {
        self.entity_type == ENTITY_TYPE_ITEM
    }
}

/// Reads the entities of the game.
pub(crate) trait Entities: Send + Sync {
    /// One more than the highest entity number worth looking at.
    fn limit(&self) -> u32;

    /// The entity with the number, or `None` if the game has no such slot.
    fn entity(&self, entity_id: i32) -> Option<EntityView>;

    /// The numbers of the entities that target the entity.
    fn targetting(&self, entity_id: i32) -> Vec<u32>;

    /// The number of items the game knows, the item numbers go from 1 up to one below it.
    fn item_count(&self) -> i32;

    /// The classname of the item with the number.
    fn item_classname(&self, item_id: i32) -> Option<String>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::BTreeMap;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{Entities, EntityView};

    #[derive(Debug, Default)]
    struct State {
        entities: BTreeMap<i32, EntityView>,
        targetting: BTreeMap<i32, Vec<u32>>,
        items: Vec<String>,
    }

    /// Entities in memory, so tests need no engine structures.
    ///
    /// The limit is one above the highest entity given. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryEntities {
        state: Arc<Mutex<State>>,
    }

    impl MemoryEntities {
        pub(crate) fn with_entity(
            self,
            id: i32,
            classname: impl Into<String>,
            entity_type: i32,
            origin: [f32; 3],
            in_use: bool,
        ) -> Self {
            self.state.lock().entities.insert(
                id,
                EntityView {
                    id,
                    classname: classname.into(),
                    entity_type,
                    origin,
                    in_use,
                },
            );
            self
        }

        pub(crate) fn mark_in_use(&self, id: i32) {
            if let Some(view) = self.state.lock().entities.get_mut(&id) {
                view.in_use = true;
            }
        }

        /// The item classnames, item 0 being the first one given.
        pub(crate) fn with_items(self, classnames: &[&str]) -> Self {
            self.state.lock().items = classnames.iter().map(|name| (*name).to_owned()).collect();
            self
        }

        pub(crate) fn with_targetting(self, id: i32, targetting: Vec<u32>) -> Self {
            self.state.lock().targetting.insert(id, targetting);
            self
        }
    }

    impl Entities for MemoryEntities {
        fn limit(&self) -> u32 {
            self.state
                .lock()
                .entities
                .keys()
                .next_back()
                .map_or(0, |highest| u32::try_from(*highest).unwrap_or(0) + 1)
        }

        fn entity(&self, entity_id: i32) -> Option<EntityView> {
            self.state.lock().entities.get(&entity_id).cloned()
        }

        fn targetting(&self, entity_id: i32) -> Vec<u32> {
            self.state
                .lock()
                .targetting
                .get(&entity_id)
                .cloned()
                .unwrap_or_default()
        }

        fn item_count(&self) -> i32 {
            i32::try_from(self.state.lock().items.len()).unwrap_or(i32::MAX)
        }

        fn item_classname(&self, item_id: i32) -> Option<String> {
            let index = usize::try_from(item_id).ok()?;
            self.state.lock().items.get(index).cloned()
        }
    }
}

#[cfg(test)]
mod memory_entities_tests {
    use pretty_assertions::assert_eq;

    use super::memory::MemoryEntities;
    use super::{ENTITY_TYPE_ITEM, Entities};

    #[test]
    fn the_limit_is_one_above_the_highest_entity() {
        let entities = MemoryEntities::default()
            .with_entity(3, "info_player_start", 0, [0.0; 3], true)
            .with_entity(
                9,
                "item_armor_body",
                ENTITY_TYPE_ITEM,
                [1.0, 2.0, 3.0],
                true,
            );

        assert_eq!(entities.limit(), 10);
        assert_eq!(MemoryEntities::default().limit(), 0);
    }

    #[test]
    fn entities_and_their_targetters_are_returned() {
        let entities = MemoryEntities::default()
            .with_entity(
                9,
                "item_armor_body",
                ENTITY_TYPE_ITEM,
                [1.0, 2.0, 3.0],
                true,
            )
            .with_targetting(9, vec![4, 5]);

        let view = entities.entity(9).expect("entity 9 is set");
        assert!(view.is_item());
        assert_eq!(view.classname, "item_armor_body");
        assert_eq!(entities.entity(8), None);
        assert_eq!(entities.targetting(9), [4, 5]);
        assert_eq!(entities.targetting(8), Vec::<u32>::new());
    }
}
