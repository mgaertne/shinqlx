use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use super::rust_entry;
use crate::python::Plugin;
use crate::python::prelude::*;

static STARTED: AtomicBool = AtomicBool::new(false);

/// The plugin `essentials` is written in Rust: the everyday commands for the admins of a server,
/// and the bookkeeping of players, IP addresses and votes. It keeps its name and its place in the
/// list of the plugins, but it has no hooks and no commands in Python.
pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::rust_plugin_entry(py, "essentials", &STARTED, || {
        Arc::new(crate::native_plugins::essentials::Essentials::default())
    })
}

#[cfg(test)]
mod essentials_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::native_plugins::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[test]
    fn the_plugin_essentials_is_still_a_native_plugin() {
        assert!(has_native_plugin("essentials"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "essentials")
                .expect("essentials should be a native plugin")
                .expect("the entry should be made");

            for attribute in ["hooks", "commands"] {
                assert_eq!(
                    plugin
                        .getattr(attribute)
                        .and_then(|entries| entries.len())
                        .expect("could not read the entries"),
                    0,
                    "{attribute}"
                );
            }
        });
    }
}
