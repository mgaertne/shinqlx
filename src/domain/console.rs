//! Port for the console of the server.

use super::EngineUnavailable;

/// Runs commands on the console of the server.
pub(crate) trait Console: Send + Sync {
    /// Executes the command as if it was typed on the server console.
    fn execute(&self, command: &str) -> Result<(), EngineUnavailable>;

    /// Registers a console command whose handling is passed on to the Python plugins.
    fn add_python_command(&self, name: &str) -> Result<(), EngineUnavailable>;

    /// Sends the server command to all clients.
    fn broadcast(&self, command: &str) -> Result<(), EngineUnavailable>;

    /// Prints the text on the server console.
    fn print(&self, text: &str) -> Result<(), EngineUnavailable>;

    /// Prints the text like the game does: the `console_print` event of the plugins may veto or
    /// change it first.
    fn print_dispatched(&self, text: &str) -> Result<(), EngineUnavailable>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;

    use super::{Console, EngineUnavailable};
    use crate::domain::console_capture::ConsoleCapture;

    /// A console that only remembers the commands, so tests need no engine.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_console`.
    /// The capture that a command prints into, and the text it prints.
    type Printed = (Arc<ConsoleCapture>, String);

    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryConsole {
        executed: Arc<Mutex<Vec<String>>>,
        expected: Arc<Mutex<Vec<String>>>,
        python_commands: Arc<Mutex<Vec<String>>>,
        broadcasts: Arc<Mutex<Vec<String>>>,
        printed: Arc<Mutex<Vec<String>>>,
        output: Arc<Mutex<Option<Printed>>>,
    }

    impl MemoryConsole {
        /// Lets every command print `text` into the capture, as the hub does for the console.
        pub(crate) fn printing_into(self, capture: Arc<ConsoleCapture>, text: &str) -> Self {
            *self.output.lock() = Some((capture, text.to_owned()));
            self
        }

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

        /// The names of the registered Python commands in registration order.
        pub(crate) fn python_commands(&self) -> Vec<String> {
            self.python_commands.lock().clone()
        }

        /// The server commands sent to all clients in the order they were sent.
        pub(crate) fn broadcasts(&self) -> Vec<String> {
            self.broadcasts.lock().clone()
        }

        /// The texts printed on the console in the order they were printed.
        pub(crate) fn printed(&self) -> Vec<String> {
            self.printed.lock().clone()
        }

        /// The commands in the order they were executed.
        pub(crate) fn executed(&self) -> Vec<String> {
            self.executed.lock().clone()
        }
    }

    impl Console for MemoryConsole {
        fn execute(&self, command: &str) -> Result<(), EngineUnavailable> {
            self.executed.lock().push(command.to_owned());
            if let Some((capture, text)) = self.output.lock().as_ref() {
                capture.record(text);
            }
            Ok(())
        }

        fn add_python_command(&self, name: &str) -> Result<(), EngineUnavailable> {
            self.python_commands.lock().push(name.to_owned());
            Ok(())
        }

        fn broadcast(&self, command: &str) -> Result<(), EngineUnavailable> {
            self.broadcasts.lock().push(command.to_owned());
            Ok(())
        }

        fn print(&self, text: &str) -> Result<(), EngineUnavailable> {
            self.printed.lock().push(text.to_owned());
            Ok(())
        }

        fn print_dispatched(&self, text: &str) -> Result<(), EngineUnavailable> {
            self.print(text)
        }
    }
}

#[cfg(test)]
mod memory_console_tests {
    use pretty_assertions::assert_eq;

    use super::Console;
    use super::memory::MemoryConsole;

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
}
