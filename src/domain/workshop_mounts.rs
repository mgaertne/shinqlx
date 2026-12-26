//! Port for the workshop items that the engine has mounted.

/// The workshop items of the engine's search path. The engine builds the search path from this table whenever it
/// restarts its file system, which it does with every mount.
pub(crate) trait WorkshopMounts: Send + Sync {
    /// Whether the table of the engine was found. Without it, an empty [`mounted`](Self::mounted) says nothing.
    fn available(&self) -> bool;

    /// The ids of the mounted items in the order of the engine's table, empty if the table is not available.
    fn mounted(&self) -> Vec<u64>;

    /// Takes every entry of an item out of the table, which can hold one twice. The item leaves the search path with
    /// the next restart of the file system. Whether the item was in the table is the result, `false` as well if the
    /// table is not available.
    fn unmount(&self, id: u64) -> bool;

    /// How many more items fit into the table of the engine. A mount into a full table fails, but restarts the file
    /// system all the same. `usize::MAX` if the table is not available, so that nothing is held back then.
    fn free_slots(&self) -> usize;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::WorkshopMounts;

    /// The slots of the engine's table.
    pub(crate) const SLOTS: usize = 256;

    /// A table of mounted items in memory, so tests need no engine structures. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryWorkshopMounts {
        items: Arc<Mutex<Vec<u64>>>,
    }

    impl MemoryWorkshopMounts {
        pub(crate) fn with_items(items: &[u64]) -> Self {
            Self {
                items: Arc::new(Mutex::new(items.to_vec())),
            }
        }
    }

    impl WorkshopMounts for MemoryWorkshopMounts {
        fn available(&self) -> bool {
            true
        }

        fn mounted(&self) -> Vec<u64> {
            self.items.lock().clone()
        }

        fn unmount(&self, id: u64) -> bool {
            let mut items = self.items.lock();
            let used = items.len();
            items.retain(|item| *item != id);
            items.len() < used
        }

        fn free_slots(&self) -> usize {
            SLOTS.saturating_sub(self.items.lock().len())
        }
    }
}

#[cfg(test)]
mod memory_workshop_mounts_tests {
    use pretty_assertions::assert_eq;

    use super::WorkshopMounts;
    use super::memory::MemoryWorkshopMounts;

    #[test]
    fn the_mounted_items_are_listed_in_order() {
        let mounts = MemoryWorkshopMounts::with_items(&[30, 10, 20]);

        assert_eq!(mounts.mounted(), [30, 10, 20]);
    }

    #[test]
    fn unmounting_removes_every_entry_of_the_item_like_the_engine_table() {
        let mounts = MemoryWorkshopMounts::with_items(&[2, 1, 2, 3, 2]);

        assert!(mounts.unmount(2));
        assert!(!mounts.unmount(2));
        assert_eq!(mounts.mounted(), [1, 3]);
    }
}
