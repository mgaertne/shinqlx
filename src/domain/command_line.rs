//! Port for the arguments of the console command that is being executed.

/// The arguments the engine parsed for the console command that is running.
pub(crate) trait CommandLine: Send + Sync {
    /// All arguments after the command name as one string, `None` if there are none.
    fn args(&self) -> Option<String>;

    /// The number of arguments including the command name.
    fn argc(&self) -> i32;

    /// The argument at the position, the command name being at 0.
    fn argv(&self, position: i32) -> Option<String>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::CommandLine;

    /// A command line that is set by the test, so tests need no engine.
    ///
    /// Clones share their state: keep one clone to change the arguments and hand the other to
    /// `replace_command_line`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryCommandLine {
        words: Arc<Mutex<Vec<String>>>,
    }

    impl MemoryCommandLine {
        /// The command line as typed, the first word being the command name.
        pub(crate) fn typed(self, line: &str) -> Self {
            *self.words.lock() = line.split_whitespace().map(str::to_owned).collect();
            self
        }
    }

    impl CommandLine for MemoryCommandLine {
        fn args(&self) -> Option<String> {
            let words = self.words.lock();
            (words.len() > 1).then(|| words[1..].join(" "))
        }

        fn argc(&self) -> i32 {
            i32::try_from(self.words.lock().len()).unwrap_or(i32::MAX)
        }

        fn argv(&self, position: i32) -> Option<String> {
            usize::try_from(position)
                .ok()
                .and_then(|position| self.words.lock().get(position).cloned())
        }
    }

    #[cfg(test)]
    mod memory_command_line_tests {
        use pretty_assertions::assert_eq;

        use super::{CommandLine, MemoryCommandLine};

        #[test]
        fn the_words_are_available_by_position() {
            let command_line = MemoryCommandLine::default().typed("slap 3 25");

            assert_eq!(command_line.argc(), 3);
            assert_eq!(command_line.argv(0), Some("slap".to_owned()));
            assert_eq!(command_line.argv(2), Some("25".to_owned()));
            assert_eq!(command_line.argv(3), None);
            assert_eq!(command_line.argv(-1), None);
            assert_eq!(command_line.args(), Some("3 25".to_owned()));
        }

        #[test]
        fn a_command_without_arguments_has_no_args() {
            let command_line = MemoryCommandLine::default().typed("pycmd");

            assert_eq!(command_line.args(), None);
            assert_eq!(command_line.argc(), 1);
        }
    }
}
