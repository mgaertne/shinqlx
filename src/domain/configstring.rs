//! Port for the configstrings of the server.

use core::fmt;

/// Why a configstring operation could not be carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum ConfigstringError {
    /// The engine behind the store is not available yet.
    EngineUnavailable,
}

impl fmt::Display for ConfigstringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("main quake live engine not set"),
        }
    }
}

impl core::error::Error for ConfigstringError {}

/// Reads and writes the configstrings of the server.
///
/// `set` writes directly and does not run the `set_configstring` event.
pub(crate) trait ConfigstringStore: Send + Sync {
    /// The current value of the configstring, empty if it was never set.
    fn get(&self, index: u16) -> Result<String, ConfigstringError>;

    /// Replaces the value of the configstring and sends it to the clients.
    fn set(&self, index: u16, value: &str) -> Result<(), ConfigstringError>;

    /// Like `set`, but lets the `set_configstring` event of the plugins veto or change the value
    /// first, the way a configstring written by the game does.
    fn set_dispatched(&self, index: u16, value: &str) -> Result<(), ConfigstringError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;
    use std::collections::HashMap;

    use parking_lot::Mutex;

    use super::{ConfigstringError, ConfigstringStore};

    /// Configstrings in memory, so tests need no engine.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_configstrings`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryConfigstrings {
        values: Arc<Mutex<HashMap<u16, String>>>,
    }

    impl MemoryConfigstrings {
        pub(crate) fn with(self, index: u16, value: impl Into<String>) -> Self {
            self.values.lock().insert(index, value.into());
            self
        }
    }

    impl ConfigstringStore for MemoryConfigstrings {
        fn get(&self, index: u16) -> Result<String, ConfigstringError> {
            Ok(self.values.lock().get(&index).cloned().unwrap_or_default())
        }

        fn set(&self, index: u16, value: &str) -> Result<(), ConfigstringError> {
            self.values.lock().insert(index, value.into());
            Ok(())
        }

        fn set_dispatched(&self, index: u16, value: &str) -> Result<(), ConfigstringError> {
            self.set(index, value)
        }
    }
}

#[cfg(test)]
mod memory_configstrings_tests {
    use pretty_assertions::assert_eq;

    use super::{ConfigstringError, ConfigstringStore, memory::MemoryConfigstrings};

    #[test]
    fn unset_configstring_is_empty() {
        assert_eq!(MemoryConfigstrings::default().get(42), Ok(String::new()));
    }

    #[test]
    fn set_replaces_the_value() {
        let configstrings = MemoryConfigstrings::default().with(42, "old");

        configstrings
            .set(42, "new")
            .expect("memory configstrings never fail");

        assert_eq!(configstrings.get(42), Ok("new".into()));
    }

    #[test]
    fn set_dispatched_writes_like_set_without_plugins() {
        let configstrings = MemoryConfigstrings::default();

        configstrings
            .set_dispatched(42, "new")
            .expect("memory configstrings never fail");

        assert_eq!(configstrings.get(42), Ok("new".into()));
    }

    #[test]
    fn error_names_the_missing_engine() {
        assert_eq!(
            ConfigstringError::EngineUnavailable.to_string(),
            "main quake live engine not set"
        );
    }
}
