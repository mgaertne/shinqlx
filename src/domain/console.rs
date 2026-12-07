//! Port for the console of the server.

use core::fmt;

/// Why a console operation could not be carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum ConsoleError {
    /// The engine behind the console is not available yet.
    EngineUnavailable,
}

impl fmt::Display for ConsoleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("main quake live engine not set"),
        }
    }
}

impl core::error::Error for ConsoleError {}

/// Runs commands on the console of the server.
pub(crate) trait Console: Send + Sync {
    /// Executes the command as if it was typed on the server console.
    fn execute(&self, command: &str) -> Result<(), ConsoleError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;

    use super::{Console, ConsoleError};

    /// A console that only remembers the commands, so tests need no engine.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_console`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryConsole {
        executed: Arc<Mutex<Vec<String>>>,
        expected: Arc<Mutex<Vec<String>>>,
    }

    impl MemoryConsole {
        /// Expects the command `times` more times; the guard of `replace_console` checks it on drop.
        pub(crate) fn expecting(self, command: impl Into<String>, times: usize) -> Self {
            let command = command.into();
            self.expected
                .lock()
                .extend(core::iter::repeat_n(command, times));
            self
        }

        /// Panics unless exactly the expected commands were executed, in any order.
        pub(crate) fn assert_expected(&self) {
            let mut expected = self.expected.lock().clone();
            let mut executed = self.executed.lock().clone();
            expected.sort();
            executed.sort();
            assert_eq!(executed, expected, "executed console commands");
        }

        /// The commands in the order they were executed.
        pub(crate) fn executed(&self) -> Vec<String> {
            self.executed.lock().clone()
        }
    }

    impl Console for MemoryConsole {
        fn execute(&self, command: &str) -> Result<(), ConsoleError> {
            self.executed.lock().push(command.to_owned());
            Ok(())
        }
    }
}

#[cfg(test)]
mod memory_console_tests {
    use pretty_assertions::assert_eq;

    use super::{Console, ConsoleError, memory::MemoryConsole};

    #[test]
    fn commands_are_remembered_in_order() {
        let console = MemoryConsole::default();

        console
            .execute("pause")
            .expect("memory console never fails");
        console
            .execute("unpause")
            .expect("memory console never fails");

        assert_eq!(console.executed(), ["pause", "unpause"]);
    }

    #[test]
    fn error_names_the_missing_engine() {
        assert_eq!(
            ConsoleError::EngineUnavailable.to_string(),
            "main quake live engine not set"
        );
    }
}
