//! Writing to the log of the server.

use crate::host::Host;

/// How important a line of the log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum LogLevel {
    /// Something failed.
    Error,
    /// Something is wrong, but the plugin goes on.
    Warn,
    /// Something that is good to know.
    Info,
    /// Something for the one who looks for a problem.
    Debug,
}

/// The four levels of the log as methods of every [`Host`]. A line carries the name of the plugin
/// (`Plugin::name`), so it can be told from the lines of the others.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{LogExt, LogLevel};
///
/// let host = MemoryHost::default();
///
/// host.warn("demo", "the database is slow");
///
/// assert_eq!(
///     host.logged(),
///     [(LogLevel::Warn, "demo".to_owned(), "the database is slow".to_owned())]
/// );
/// ```
pub trait LogExt: Host {
    /// Logs a failure.
    fn error(&self, plugin: &str, message: &str) {
        self.log(LogLevel::Error, plugin, message);
    }

    /// Logs something that is wrong, but does not stop the plugin.
    fn warn(&self, plugin: &str, message: &str) {
        self.log(LogLevel::Warn, plugin, message);
    }

    /// Logs something that is good to know.
    fn info(&self, plugin: &str, message: &str) {
        self.log(LogLevel::Info, plugin, message);
    }

    /// Logs something for the one who looks for a problem.
    fn debug(&self, plugin: &str, message: &str) {
        self.log(LogLevel::Debug, plugin, message);
    }
}

impl<H: Host + ?Sized> LogExt for H {}

#[cfg(test)]
mod logging_tests {
    use pretty_assertions::assert_eq;

    use super::{LogExt, LogLevel};
    use crate::testing::MemoryHost;

    #[test]
    fn every_level_logs_with_the_name_of_the_plugin() {
        let host = MemoryHost::default();

        host.error("demo", "a");
        host.warn("demo", "b");
        host.info("other", "c");
        host.debug("demo", "d");

        assert_eq!(
            host.logged(),
            [
                (LogLevel::Error, "demo".to_owned(), "a".to_owned()),
                (LogLevel::Warn, "demo".to_owned(), "b".to_owned()),
                (LogLevel::Info, "other".to_owned(), "c".to_owned()),
                (LogLevel::Debug, "demo".to_owned(), "d".to_owned()),
            ]
        );
    }

    #[test]
    fn the_levels_are_ordered_from_the_worst() {
        assert!(LogLevel::Error < LogLevel::Warn);
        assert!(LogLevel::Info < LogLevel::Debug);
    }
}
