//! Loading, unloading and reloading the plugins of the server.

use alloc::string::String;
use core::fmt;

/// A plugin could not be loaded, unloaded or reloaded; the message tells why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub(crate) struct PluginFailure {
    pub(crate) message: String,
}

impl PluginFailure {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PluginFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl core::error::Error for PluginFailure {}

/// The plugins of the server, which the plugin loader keeps.
pub(crate) trait PluginControl: Send + Sync {
    /// Loads the plugin, which may be given with the source `p!` (Python) or `r!` (Rust).
    fn load(&self, plugin: &str) -> Result<(), PluginFailure>;

    fn unload(&self, plugin: &str) -> Result<(), PluginFailure>;

    fn reload(&self, plugin: &str) -> Result<(), PluginFailure>;

    /// Loads the plugins that the cvar `qlx_plugins` names.
    fn load_preset(&self) -> Result<(), PluginFailure>;

    /// The names of the loaded plugins.
    fn loaded(&self) -> Vec<String>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{PluginControl, PluginFailure};

    #[derive(Debug, Default)]
    struct State {
        loaded: Vec<String>,
        failing: Vec<(String, String)>,
        actions: Vec<String>,
    }

    /// The plugins in memory, so tests need no interpreter. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryPluginControl {
        state: Arc<Mutex<State>>,
    }

    impl MemoryPluginControl {
        /// The plugins that are loaded to begin with.
        pub(crate) fn with_loaded(self, plugins: &[&str]) -> Self {
            self.state.lock().loaded = plugins.iter().map(|&plugin| plugin.to_owned()).collect();
            self
        }

        /// Every action on the plugin fails with the message.
        pub(crate) fn failing(self, plugin: &str, message: &str) -> Self {
            self.state
                .lock()
                .failing
                .push((plugin.to_owned(), message.to_owned()));
            self
        }

        /// What was done, for example `load essentials` or `load_preset`, in order.
        pub(crate) fn actions(&self) -> Vec<String> {
            self.state.lock().actions.clone()
        }

        fn act(&self, action: &str, plugin: &str) -> Result<(), PluginFailure> {
            let mut state = self.state.lock();
            state.actions.push(format!("{action} {plugin}"));
            match state.failing.iter().find(|(name, _)| name == plugin) {
                Some((_, message)) => Err(PluginFailure::new(message.clone())),
                None => Ok(()),
            }
        }
    }

    impl PluginControl for MemoryPluginControl {
        fn load(&self, plugin: &str) -> Result<(), PluginFailure> {
            self.act("load", plugin)?;
            self.state.lock().loaded.push(plugin.to_owned());
            Ok(())
        }

        fn unload(&self, plugin: &str) -> Result<(), PluginFailure> {
            self.act("unload", plugin)?;
            self.state.lock().loaded.retain(|loaded| loaded != plugin);
            Ok(())
        }

        fn reload(&self, plugin: &str) -> Result<(), PluginFailure> {
            self.act("reload", plugin)
        }

        fn load_preset(&self) -> Result<(), PluginFailure> {
            self.act("load_preset", "")
        }

        fn loaded(&self) -> Vec<String> {
            self.state.lock().loaded.clone()
        }
    }
}

#[cfg(test)]
mod plugin_control_tests {
    use pretty_assertions::assert_eq;

    use super::memory::MemoryPluginControl;
    use super::{PluginControl, PluginFailure};

    #[test]
    fn a_failure_shows_its_message() {
        assert_eq!(
            PluginFailure::new("PluginLoadError - not found").to_string(),
            "PluginLoadError - not found"
        );
    }

    #[test]
    fn the_memory_control_loads_unloads_and_remembers_what_was_done() {
        let control = MemoryPluginControl::default().with_loaded(&["essentials"]);

        control.load("ban").expect("loads");
        control.unload("essentials").expect("unloads");
        control.reload("ban").expect("reloads");
        control.load_preset().expect("loads the preset");

        assert_eq!(control.loaded(), ["ban"]);
        assert_eq!(
            control.actions(),
            [
                "load ban",
                "unload essentials",
                "reload ban",
                "load_preset "
            ]
        );
    }

    #[test]
    fn a_failing_plugin_keeps_its_state_and_tells_why() {
        let control = MemoryPluginControl::default()
            .with_loaded(&["ban"])
            .failing("ban", "it is broken");

        assert_eq!(
            control.unload("ban"),
            Err(PluginFailure::new("it is broken"))
        );
        assert_eq!(control.loaded(), ["ban"]);
    }
}
