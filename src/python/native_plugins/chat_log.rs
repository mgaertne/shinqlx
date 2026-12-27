use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};

use shinqlx_plugin_api as api;

use crate::python::Plugin;
use crate::python::prelude::*;
use crate::rust_plugins;

static REGISTERED: AtomicBool = AtomicBool::new(false);

/// Starts the chat log, which is a plugin in Rust, once, however often the plugin `log` is loaded.
fn register_once(registered: &AtomicBool, register: impl FnOnce(Arc<dyn api::Plugin>)) {
    if !registered.swap(true, Ordering::AcqRel) {
        register(Arc::new(shinqlx_chat_log::ChatLog::default()));
    }
}

/// The plugin `log` is the chat log of the server, written in Rust. It keeps its name and its place in
/// the list of the plugins, but it has no hooks in Python; the Rust plugin runs until the server
/// stops, whatever happens to this entry.
pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    register_once(&REGISTERED, rust_plugins::register_plugin);
    Bound::new(py, Plugin::py_new(py))
}

#[cfg(test)]
mod chat_log_tests {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::register_once;
    use crate::python::native_plugins::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[test]
    fn the_chat_log_is_registered_once_however_often_it_is_loaded() {
        let registered = AtomicBool::new(false);
        let names = Arc::new(Mutex::new(Vec::new()));

        for _ in 0..3 {
            let names = Arc::clone(&names);
            register_once(&registered, move |plugin| {
                names.lock().expect("lock").push(plugin.name().to_owned());
            });
        }

        assert_eq!(*names.lock().expect("lock"), ["chat_log"]);
        assert!(registered.load(Ordering::Acquire));
    }

    #[test]
    fn the_plugin_log_is_still_a_native_plugin() {
        assert!(has_native_plugin("log"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "log")
                .expect("log should be a native plugin")
                .expect("the entry should be made");

            assert_eq!(
                plugin
                    .getattr("hooks")
                    .and_then(|hooks| hooks.len())
                    .expect("could not read the hooks"),
                0
            );
        });
    }
}
