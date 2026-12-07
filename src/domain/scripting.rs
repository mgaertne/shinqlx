//! Port for the scripting layer that runs the plugins.

use core::fmt;

/// Why the scripting layer could not be started or reloaded.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
#[must_use]
pub enum PythonInitializationError {
    MainScriptError,
    AlreadyInitialized,
    NotInitializedError,
}

impl fmt::Display for PythonInitializationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MainScriptError => f.write_str("the main script returned an error"),
            Self::AlreadyInitialized => f.write_str("the scripting layer is initialized already"),
            Self::NotInitializedError => f.write_str("the scripting layer is not initialized"),
        }
    }
}

impl core::error::Error for PythonInitializationError {}

/// Starts, reloads and asks for the state of the scripting layer.
pub(crate) trait Scripting: Send + Sync {
    /// Whether the scripting layer was started and not shut down since.
    fn is_initialized(&self) -> bool;

    /// Starts the scripting layer and loads the plugins.
    fn initialize(&self) -> Result<(), PythonInitializationError>;

    /// Stops the scripting layer and starts it again.
    fn reload(&self) -> Result<(), PythonInitializationError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{PythonInitializationError, Scripting};

    /// What a `MemoryScripting` was asked to do.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ScriptingCall {
        Initialize,
        Reload,
    }

    #[derive(Debug, Default)]
    struct State {
        initialized: bool,
        initialize_error: Option<PythonInitializationError>,
        reload_error: Option<PythonInitializationError>,
        calls: Vec<ScriptingCall>,
    }

    /// A scripting layer that only remembers what it was asked to do, so tests need no Python.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_scripting`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryScripting {
        state: Arc<Mutex<State>>,
    }

    impl MemoryScripting {
        pub(crate) fn initialized(self) -> Self {
            self.state.lock().initialized = true;
            self
        }

        pub(crate) fn failing_initialize(self, error: PythonInitializationError) -> Self {
            self.state.lock().initialize_error = Some(error);
            self
        }

        pub(crate) fn failing_reload(self, error: PythonInitializationError) -> Self {
            self.state.lock().reload_error = Some(error);
            self
        }

        pub(crate) fn calls(&self) -> Vec<ScriptingCall> {
            self.state.lock().calls.clone()
        }
    }

    impl Scripting for MemoryScripting {
        fn is_initialized(&self) -> bool {
            self.state.lock().initialized
        }

        fn initialize(&self) -> Result<(), PythonInitializationError> {
            let mut state = self.state.lock();
            state.calls.push(ScriptingCall::Initialize);
            match state.initialize_error {
                Some(error) => Err(error),
                None => {
                    state.initialized = true;
                    Ok(())
                }
            }
        }

        fn reload(&self) -> Result<(), PythonInitializationError> {
            let mut state = self.state.lock();
            state.calls.push(ScriptingCall::Reload);
            state.reload_error.map_or(Ok(()), Err)
        }
    }
}

#[cfg(test)]
mod memory_scripting_tests {
    use pretty_assertions::assert_eq;

    use super::{
        PythonInitializationError, Scripting,
        memory::{MemoryScripting, ScriptingCall},
    };

    #[test]
    fn initializing_marks_the_scripting_as_initialized() {
        let scripting = MemoryScripting::default();

        assert!(!scripting.is_initialized());
        assert_eq!(scripting.initialize(), Ok(()));

        assert!(scripting.is_initialized());
        assert_eq!(scripting.calls(), [ScriptingCall::Initialize]);
    }

    #[test]
    fn failures_are_reported_and_leave_the_state_alone() {
        let scripting = MemoryScripting::default()
            .failing_initialize(PythonInitializationError::MainScriptError)
            .failing_reload(PythonInitializationError::NotInitializedError);

        assert_eq!(
            scripting.initialize(),
            Err(PythonInitializationError::MainScriptError)
        );
        assert_eq!(
            scripting.reload(),
            Err(PythonInitializationError::NotInitializedError)
        );

        assert!(!scripting.is_initialized());
        assert_eq!(
            scripting.calls(),
            [ScriptingCall::Initialize, ScriptingCall::Reload]
        );
    }

    #[test]
    fn errors_name_what_went_wrong() {
        assert_eq!(
            PythonInitializationError::AlreadyInitialized.to_string(),
            "the scripting layer is initialized already"
        );
    }
}
