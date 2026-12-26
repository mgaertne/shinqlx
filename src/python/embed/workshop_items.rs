use pyo3::types::PyTuple;

use crate::composition;
use crate::maps::model;
use crate::python::prelude::*;

/// The ids of the workshop items that the engine has mounted, in the order of its table.
#[pyfunction]
#[pyo3(name = "mounted_workshop_items")]
pub(crate) fn pyshinqlx_mounted_workshop_items(py: Python<'_>) -> PyResult<Bound<'_, PyTuple>> {
    PyTuple::new(py, composition::workshop_mounts().mounted())
}

/// Mounts a workshop item that is installed, which restarts the file system of the engine. Fails without a command
/// while all slots of the engine's table are taken, because the restart would not bring the item in either.
#[pyfunction]
#[pyo3(name = "mount_workshop_item", text_signature = "(item_id)")]
pub(crate) fn pyshinqlx_mount_workshop_item(py: Python<'_>, item_id: u64) -> bool {
    py.detach(|| mount_workshop_item(item_id))
}

pub(crate) fn mount_workshop_item(item_id: u64) -> bool {
    let mounts = composition::workshop_mounts();
    if mounts.mounted().contains(&item_id) {
        return true;
    }
    if mounts.free_slots() == 0 {
        return false;
    }
    composition::console()
        .execute(&format!("steam_downloadugc {item_id}"))
        .is_ok()
        && mounts.mounted().contains(&item_id)
}

/// Mounts the first item of the map that can be mounted, unless the engine can load the map already.
pub(crate) fn mount_map(map: &model::MapInfo) -> bool {
    if map.is_mounted(&composition::workshop_mounts().mounted()) {
        return true;
    }
    map.workshop_ids().into_iter().any(mount_workshop_item)
        && map.is_mounted(&composition::workshop_mounts().mounted())
}

/// Takes a workshop item out of the engine's table of mounted items.
#[pyfunction]
#[pyo3(name = "unmount_workshop_item", text_signature = "(item_id)")]
pub(crate) fn pyshinqlx_unmount_workshop_item(item_id: u64) -> bool {
    composition::workshop_mounts().unmount(item_id)
}

#[cfg(test)]
mod workshop_items_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::{
        pyshinqlx_mount_workshop_item, pyshinqlx_mounted_workshop_items,
        pyshinqlx_unmount_workshop_item,
    };
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounting_an_item_that_is_mounted_runs_no_command(_pyshinqlx_setup: ()) {
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[7]));
        let _console = replace_console(MemoryConsole::default());

        assert!(Python::attach(|py| pyshinqlx_mount_workshop_item(py, 7)));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounting_an_item_asks_the_engine_and_reports_that_it_did_not_appear(_pyshinqlx_setup: ()) {
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[7]));
        let console = MemoryConsole::default().expecting("steam_downloadugc 8", 1);
        let _console = replace_console(console);

        assert!(!Python::attach(|py| pyshinqlx_mount_workshop_item(py, 8)));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounting_into_a_full_table_fails_without_a_command(_pyshinqlx_setup: ()) {
        let ids = (1..=256).collect::<Vec<u64>>();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&ids));
        let _console = replace_console(MemoryConsole::default());

        assert!(!Python::attach(|py| pyshinqlx_mount_workshop_item(
            py, 1000
        )));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounting_an_item_that_is_mounted_works_in_a_full_table(_pyshinqlx_setup: ()) {
        let ids = (1..=256).collect::<Vec<u64>>();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&ids));
        let _console = replace_console(MemoryConsole::default());

        assert!(Python::attach(|py| pyshinqlx_mount_workshop_item(py, 256)));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounting_into_a_table_with_one_free_slot_asks_the_engine(_pyshinqlx_setup: ()) {
        let ids = (1..=255).collect::<Vec<u64>>();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&ids));
        let console = MemoryConsole::default().expecting("steam_downloadugc 1000", 1);
        let _console = replace_console(console);

        assert!(!Python::attach(|py| pyshinqlx_mount_workshop_item(
            py, 1000
        )));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mounted_workshop_items_lists_the_table_in_order(_pyshinqlx_setup: ()) {
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[30, 10, 20]));

        let items = Python::attach(|py| {
            pyshinqlx_mounted_workshop_items(py)
                .and_then(|items| items.extract::<(u64, u64, u64)>())
        });

        assert_eq!(items.expect("a tuple of three ids"), (30, 10, 20));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unmounting_an_item_takes_it_out_once(_pyshinqlx_setup: ()) {
        let mounts = MemoryWorkshopMounts::with_items(&[1, 2]);
        let _mounts = replace_workshop_mounts(mounts.clone());

        assert!(pyshinqlx_unmount_workshop_item(1));
        assert!(!pyshinqlx_unmount_workshop_item(1));

        let items = Python::attach(|py| {
            pyshinqlx_mounted_workshop_items(py).and_then(|items| items.extract::<(u64,)>())
        });
        assert_eq!(items.expect("a tuple of one id"), (2,));
    }
}
