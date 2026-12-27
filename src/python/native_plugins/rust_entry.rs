use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};

use shinqlx_plugin_api as api;

use crate::python::Plugin;
use crate::python::prelude::*;
#[cfg(not(test))]
use crate::rust_plugins::register_plugin;

/// Tests load the default plugins in the same process and share the registries of the server, so a
/// Rust plugin that registers commands would leak into the other tests.
#[cfg(test)]
fn register_plugin(_plugin: Arc<dyn api::Plugin>) {}

/// Starts the plugin once, however often its entry is loaded.
fn start_once(started: &AtomicBool, start: impl FnOnce()) {
    if !started.swap(true, Ordering::AcqRel) {
        start();
    }
}

/// Starts the plugin that is written in Rust the first time its entry is loaded. The Rust plugin runs
/// until the server stops, whatever happens to the entry.
pub(super) fn start_plugin(started: &AtomicBool, plugin: impl FnOnce() -> Arc<dyn api::Plugin>) {
    start_once(started, || register_plugin(plugin()));
}

/// The entry of a plugin that is written in Rust and linked into the server: the plugin starts the
/// first time the entry is loaded, and the entry itself has no hooks and no commands.
pub(super) fn rust_plugin_entry<'py>(
    py: Python<'py>,
    started: &AtomicBool,
    plugin: impl FnOnce() -> Arc<dyn api::Plugin>,
) -> PyResult<Bound<'py, Plugin>> {
    start_plugin(started, plugin);
    Bound::new(py, Plugin::py_new(py))
}

#[cfg(test)]
mod rust_entry_tests {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use pretty_assertions::assert_eq;

    use super::start_once;

    #[test]
    fn a_plugin_starts_once_however_often_its_entry_is_loaded() {
        let started = AtomicBool::new(false);
        let starts = Arc::new(AtomicUsize::new(0));

        for _ in 0..3 {
            let starts = Arc::clone(&starts);
            start_once(&started, move || {
                starts.fetch_add(1, Ordering::SeqCst);
            });
        }

        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(started.load(Ordering::Acquire));
    }
}
