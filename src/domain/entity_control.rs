//! Port for changing the entities of the game.

use crate::domain::entities::{Entities, EntityView};

/// What can be done to a single entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum EntityChange {
    /// Frees an entity that is in use.
    Free,
    /// Puts an entity that is in use at a standstill at the position.
    Move([f32; 3]),
    /// Turns an item that is in use into the item with the number.
    ReplaceItem(i32),
    /// Kills the player behind the entity with the means of death, if the player is alive.
    Slay(i32),
}

/// Why a change of an entity did not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum EntityChangeError {
    /// There is no such entity, or it is not in use.
    NoSuchEntity,
    /// Replacing wants an item, and the entity is none.
    NotAnItem,
    /// Slaying wants a player, and the entity is none.
    NotAPlayer,
    /// The moved entity could not be linked into the world again.
    NotLinked,
}

/// Changes the entities of the game.
pub(crate) trait EntityControl: Send + Sync {
    /// Applies the change to the entity.
    ///
    /// # Errors
    ///
    /// [`EntityChangeError`] says why nothing was changed.
    fn apply(&self, entity_id: i32, change: EntityChange) -> Result<(), EntityChangeError>;

    /// Frees all items that players dropped.
    fn remove_dropped_items(&self);

    /// Removes the kamikaze flag of the dead and frees the timers of the kamikazes.
    fn destroy_kamikaze_timers(&self);

    /// Sets the respawn time of all weapons that are waiting to respawn.
    fn set_weapon_respawn_time(&self, respawn_time: i32);

    /// Spawns an entity from the keys and values of a map entity string.
    fn spawn(&self, vars: &[(String, String)]) -> bool;

    /// Spawns the item with the number at the position.
    fn spawn_item(&self, item_id: i32, position: [i32; 3]);
}

fn entity_ids_in_use(entities: &dyn Entities) -> Vec<i32> {
    (0..i32::try_from(entities.limit()).unwrap_or(i32::MAX))
        .filter(|&entity_id| entities.entity(entity_id).is_some_and(|view| view.in_use))
        .collect()
}

/// Spawns an entity from the keys and values of a map entity string and finds it again: the first
/// entity that is in use now and was not before, and has the classname. `None` if the game did
/// not spawn it.
pub(crate) fn spawn_and_find(
    entities: &dyn Entities,
    control: &dyn EntityControl,
    classname: &str,
    vars: &[(String, String)],
) -> Option<EntityView> {
    let before = entity_ids_in_use(entities);
    if !control.spawn(vars) {
        return None;
    }
    entity_ids_in_use(entities)
        .into_iter()
        .filter(|entity_id| !before.contains(entity_id))
        .filter_map(|entity_id| entities.entity(entity_id))
        .find(|view| view.classname == classname)
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::BTreeSet;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{EntityChange, EntityChangeError, EntityControl};
    use crate::domain::entities::memory::MemoryEntities;

    /// A call that was made on the entity control.
    #[derive(Debug, Clone, PartialEq)]
    pub(crate) enum EntityCall {
        Change(i32, EntityChange),
        RemoveDroppedItems,
        DestroyKamikazeTimers,
        SetWeaponRespawnTime(i32),
        Spawn(Vec<(String, String)>),
        SpawnItem(i32, [i32; 3]),
    }

    #[derive(Debug)]
    struct State {
        entities: BTreeSet<i32>,
        spawn_succeeds: bool,
        spawned: Option<(MemoryEntities, i32)>,
        calls: Vec<EntityCall>,
    }

    impl Default for State {
        fn default() -> Self {
            Self {
                entities: BTreeSet::new(),
                spawn_succeeds: true,
                spawned: None,
                calls: Vec::new(),
            }
        }
    }

    /// Entity control that remembers the calls, so tests need no engine structures.
    ///
    /// Only the entities given to `with_entity` take changes. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryEntityControl {
        state: Arc<Mutex<State>>,
    }

    impl MemoryEntityControl {
        pub(crate) fn with_entity(self, entity_id: i32) -> Self {
            self.state.lock().entities.insert(entity_id);
            self
        }

        pub(crate) fn failing_spawns(self) -> Self {
            self.state.lock().spawn_succeeds = false;
            self
        }

        /// A successful spawn puts the entity with that id in use in the given entities.
        pub(crate) fn spawning_into(self, entities: MemoryEntities, entity_id: i32) -> Self {
            self.state.lock().spawned = Some((entities, entity_id));
            self
        }

        /// The calls in the order they were made; changes only for existing entities.
        pub(crate) fn calls(&self) -> Vec<EntityCall> {
            self.state.lock().calls.clone()
        }
    }

    impl EntityControl for MemoryEntityControl {
        fn apply(&self, entity_id: i32, change: EntityChange) -> Result<(), EntityChangeError> {
            let mut state = self.state.lock();
            if !state.entities.contains(&entity_id) {
                return Err(EntityChangeError::NoSuchEntity);
            }
            state.calls.push(EntityCall::Change(entity_id, change));
            Ok(())
        }

        fn remove_dropped_items(&self) {
            self.state.lock().calls.push(EntityCall::RemoveDroppedItems);
        }

        fn destroy_kamikaze_timers(&self) {
            self.state
                .lock()
                .calls
                .push(EntityCall::DestroyKamikazeTimers);
        }

        fn set_weapon_respawn_time(&self, respawn_time: i32) {
            self.state
                .lock()
                .calls
                .push(EntityCall::SetWeaponRespawnTime(respawn_time));
        }

        fn spawn(&self, vars: &[(String, String)]) -> bool {
            let mut state = self.state.lock();
            state.calls.push(EntityCall::Spawn(vars.to_vec()));
            if let (true, Some((entities, entity_id))) = (state.spawn_succeeds, &state.spawned) {
                entities.mark_in_use(*entity_id);
            }
            state.spawn_succeeds
        }

        fn spawn_item(&self, item_id: i32, position: [i32; 3]) {
            self.state
                .lock()
                .calls
                .push(EntityCall::SpawnItem(item_id, position));
        }
    }
}

#[cfg(test)]
mod memory_entity_control_tests {
    use pretty_assertions::assert_eq;

    use super::memory::{EntityCall, MemoryEntityControl};
    use super::{EntityChange, EntityChangeError, EntityControl};

    #[test]
    fn changes_of_existing_entities_are_remembered_in_order() {
        let control = MemoryEntityControl::default().with_entity(100);

        assert_eq!(control.apply(100, EntityChange::Free), Ok(()));
        assert_eq!(
            control.apply(101, EntityChange::Free),
            Err(EntityChangeError::NoSuchEntity)
        );
        control.remove_dropped_items();

        assert_eq!(
            control.calls(),
            [
                EntityCall::Change(100, EntityChange::Free),
                EntityCall::RemoveDroppedItems
            ]
        );
    }

    #[test]
    fn spawns_succeed_unless_told_otherwise() {
        let vars = [("classname".to_owned(), "item_armor_body".to_owned())];

        assert!(MemoryEntityControl::default().spawn(&vars));
        assert!(!MemoryEntityControl::default().failing_spawns().spawn(&vars));
    }
}
