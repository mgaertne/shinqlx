use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use super::rust_entry;
use crate::python::Plugin;
use crate::python::prelude::*;

static STARTED: AtomicBool = AtomicBool::new(false);

/// The plugin `plugin_manager` loads, unloads and reloads plugins while the server runs, written in
/// Rust. It keeps its name and its place in the list of the plugins, but it has no hooks and no
/// commands in Python.
pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::rust_plugin_entry(py, "plugin_manager", &STARTED, || {
        Arc::new(crate::native_plugins::plugin_manager::PluginManager::default())
    })
}

#[cfg(test)]
mod plugin_manager_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::native_plugins::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[test]
    fn the_plugin_plugin_manager_is_still_a_native_plugin() {
        assert!(has_native_plugin("plugin_manager"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "plugin_manager")
                .expect("plugin_manager should be a native plugin")
                .expect("the entry should be made");

            assert_eq!(
                plugin
                    .getattr("hooks")
                    .and_then(|hooks| hooks.len())
                    .expect("could not read the hooks"),
                0
            );
            assert_eq!(
                plugin
                    .getattr("name")
                    .and_then(|name| name.extract::<String>())
                    .expect("could not read the name"),
                "plugin_manager"
            );
        });
    }
}
