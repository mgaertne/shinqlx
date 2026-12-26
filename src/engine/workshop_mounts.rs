use crate::domain::workshop_mounts::WorkshopMounts;
use crate::engine::qzeroded::fs::{WORKSHOP_SLOTS, WorkshopTable};

/// Adapter of the workshop mounts port: the table of the running engine, found once with a byte pattern.
///
/// The table is read and changed without a lock, so the callers must run on the main thread of the server.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineWorkshopMounts;

#[cfg(target_os = "linux")]
fn table() -> Option<WorkshopTable> {
    use std::sync::OnceLock;

    static TABLE: OnceLock<WorkshopTable> = OnceLock::new();

    if let Some(table) = TABLE.get() {
        return Some(*table);
    }
    // SAFETY: the byte pattern and the layout were made for the engine that this library is loaded into; a failed
    // search leaves no table.
    let table = unsafe { WorkshopTable::locate() }
        .inspect_err(|error| log::warn!("The workshop items cannot be managed: {error}."))
        .ok()?;
    Some(*TABLE.get_or_init(|| table))
}

#[cfg(not(target_os = "linux"))]
fn table() -> Option<WorkshopTable> {
    None
}

impl WorkshopMounts for EngineWorkshopMounts {
    fn available(&self) -> bool {
        table().is_some()
    }

    fn mounted(&self) -> Vec<u64> {
        // SAFETY: the table is the engine's, found by its pattern.
        table().map_or_else(Vec::new, |table| unsafe { table.items() })
    }

    fn unmount(&self, id: u64) -> bool {
        // SAFETY: the table is the engine's, found by its pattern.
        table().is_some_and(|table| unsafe { table.unmount(id) })
    }

    fn free_slots(&self) -> usize {
        table().map_or(usize::MAX, |table| {
            // SAFETY: the table is the engine's, found by its pattern.
            let mounted = unsafe { table.items() };
            WORKSHOP_SLOTS.saturating_sub(mounted.len())
        })
    }
}

#[cfg(test)]
mod engine_workshop_mounts_tests {
    use pretty_assertions::assert_eq;

    use super::{EngineWorkshopMounts, WorkshopMounts};

    #[test]
    fn without_the_engine_nothing_is_mounted_and_nothing_can_be_unmounted() {
        let mounts = EngineWorkshopMounts;

        assert!(!mounts.available());
        assert!(mounts.mounted().is_empty());
        assert!(!mounts.unmount(1001));
        assert_eq!(mounts.free_slots(), usize::MAX);
    }
}
