//! Port for the cvars of the server.

use core::fmt;

/// Why a cvar operation could not be carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum CvarError {
    /// The engine behind the store is not available yet.
    EngineUnavailable,
}

impl fmt::Display for CvarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("main quake live engine not set"),
        }
    }
}

impl core::error::Error for CvarError {}

/// Reads and writes the cvars of the server.
///
/// A missing cvar is `Ok(None)`, an unreachable server is an error.
pub(crate) trait CvarStore: Send + Sync {
    /// The current value of the cvar, `None` if no such cvar exists.
    fn get(&self, name: &str) -> Result<Option<String>, CvarError>;

    /// The current integer value of the cvar, `None` if no such cvar exists.
    fn get_integer(&self, name: &str) -> Result<Option<i32>, CvarError>;

    /// Creates the cvar with `default` if it does not exist yet. An existing cvar keeps its value.
    fn create(&self, name: &str, default: &str, flags: Option<i32>) -> Result<(), CvarError>;

    /// Sets the value of the cvar, `forced` also changes read-only cvars.
    fn set(&self, name: &str, value: &str, forced: bool) -> Result<(), CvarError>;

    /// Creates the cvar with `value` and the limits `minimum` and `maximum`.
    fn create_limited(
        &self,
        name: &str,
        value: &str,
        minimum: &str,
        maximum: &str,
        flags: Option<i32>,
    ) -> Result<(), CvarError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;
    use std::collections::HashMap;

    use parking_lot::Mutex;

    use super::{CvarError, CvarStore};

    #[derive(Debug, Default)]
    struct State {
        values: HashMap<String, String>,
        limits: HashMap<String, (String, String)>,
        flags: HashMap<String, Option<i32>>,
        forced: HashMap<String, bool>,
    }

    /// Cvars in memory, so tests of the domain and the adapters need no engine structures.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_cvars`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryCvars {
        state: Arc<Mutex<State>>,
    }

    impl MemoryCvars {
        pub(crate) fn with(self, name: &str, value: &str) -> Self {
            self.state.lock().values.insert(name.into(), value.into());
            self
        }

        /// The limits `create_limited` was called with.
        pub(crate) fn limits_of(&self, name: &str) -> Option<(String, String)> {
            self.state.lock().limits.get(name).cloned()
        }

        /// The flags the cvar was created with, `None` if it was not created or got no flags.
        pub(crate) fn flags_of(&self, name: &str) -> Option<i32> {
            self.state.lock().flags.get(name).copied().flatten()
        }

        /// Whether the last `set` of the cvar was forced, `None` if it was never set.
        pub(crate) fn was_forced(&self, name: &str) -> Option<bool> {
            self.state.lock().forced.get(name).copied()
        }
    }

    impl CvarStore for MemoryCvars {
        fn get(&self, name: &str) -> Result<Option<String>, CvarError> {
            Ok(self.state.lock().values.get(name).cloned())
        }

        fn get_integer(&self, name: &str) -> Result<Option<i32>, CvarError> {
            Ok(self
                .state
                .lock()
                .values
                .get(name)
                .map(|value| value.parse().unwrap_or_default()))
        }

        fn create(&self, name: &str, default: &str, flags: Option<i32>) -> Result<(), CvarError> {
            let mut state = self.state.lock();
            if !state.values.contains_key(name) {
                state.values.insert(name.into(), default.into());
                state.flags.insert(name.into(), flags);
            }
            Ok(())
        }

        fn set(&self, name: &str, value: &str, forced: bool) -> Result<(), CvarError> {
            let mut state = self.state.lock();
            state.values.insert(name.into(), value.into());
            state.forced.insert(name.into(), forced);
            Ok(())
        }

        fn create_limited(
            &self,
            name: &str,
            value: &str,
            minimum: &str,
            maximum: &str,
            flags: Option<i32>,
        ) -> Result<(), CvarError> {
            let mut state = self.state.lock();
            if !state.values.contains_key(name) {
                state.values.insert(name.into(), value.into());
                state.flags.insert(name.into(), flags);
            }
            state
                .limits
                .insert(name.into(), (minimum.into(), maximum.into()));
            Ok(())
        }
    }
}

#[cfg(test)]
mod memory_cvars_tests {
    use pretty_assertions::assert_eq;

    use super::{CvarError, CvarStore, memory::MemoryCvars};

    #[test]
    fn missing_cvar_is_none() {
        assert_eq!(MemoryCvars::default().get("sv_hostname"), Ok(None));
    }

    #[test]
    fn create_keeps_existing_value() {
        let cvars = MemoryCvars::default().with("sv_maxclients", "16");

        cvars
            .create("sv_maxclients", "8", None)
            .expect("memory cvars never fail");

        assert_eq!(cvars.get("sv_maxclients"), Ok(Some("16".into())));
    }

    #[test]
    fn set_replaces_value_and_integer_follows() {
        let cvars = MemoryCvars::default().with("timelimit", "10");

        cvars
            .set("timelimit", "15", false)
            .expect("memory cvars never fail");

        assert_eq!(cvars.get_integer("timelimit"), Ok(Some(15)));
    }

    #[test]
    fn create_limited_remembers_limits() {
        let cvars = MemoryCvars::default();

        cvars
            .create_limited("sv_maxclients", "16", "1", "64", None)
            .expect("memory cvars never fail");

        assert_eq!(
            cvars.limits_of("sv_maxclients"),
            Some(("1".into(), "64".into()))
        );
    }

    #[test]
    fn error_names_the_missing_engine() {
        assert_eq!(
            CvarError::EngineUnavailable.to_string(),
            "main quake live engine not set"
        );
    }
}
