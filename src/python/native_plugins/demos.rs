use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use super::rust_entry;
use crate::python::Plugin;
use crate::python::prelude::*;

static STARTED: AtomicBool = AtomicBool::new(false);

/// The plugin `demos` lets players ask to keep the recording of a match and admins see what is
/// recorded, written in Rust. It keeps its name and its place in the list of the plugins, but it
/// has no hooks and no commands in Python.
pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::rust_plugin_entry(py, "demos", &STARTED, || {
        Arc::new(crate::native_plugins::demos::Demos)
    })
}

#[cfg(test)]
mod demos_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::native_plugins::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[test]
    fn the_plugin_demos_is_still_a_native_plugin() {
        assert!(has_native_plugin("demos"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "demos")
                .expect("demos should be a native plugin")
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
                "demos"
            );
        });
    }
}
