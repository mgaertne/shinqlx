//! Loading, unloading and reloading the plugins of the server.

use core::error::Error;
use core::fmt;

/// Why a plugin could not be loaded, unloaded or reloaded: the message of the plugin loader.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub struct PluginError {
    /// What the loader said, for example `PluginLoadError - No plugin named "nowhere".`.
    pub message: String,
}

impl PluginError {
    /// The error with the message of the loader.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The error of a host that does not load plugins.
    pub fn unavailable() -> Self {
        Self::new("the plugins are not available")
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for PluginError {}

/// What the host is asked to do with the plugins, as the ABI names it.
pub(crate) const LOAD: u32 = 0;
pub(crate) const UNLOAD: u32 = 1;
pub(crate) const RELOAD: u32 = 2;
pub(crate) const LOAD_PRESET: u32 = 3;

pub(crate) fn encode_names(names: &[String]) -> String {
    names.join("\n")
}

pub(crate) fn decode_names(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[cfg(test)]
mod plugins_tests {
    use pretty_assertions::assert_eq;

    use super::{PluginError, decode_names, encode_names};

    #[test]
    fn the_error_shows_the_message_of_the_loader() {
        assert_eq!(
            PluginError::new("PluginLoadError - not found").to_string(),
            "PluginLoadError - not found"
        );
        assert_eq!(
            PluginError::unavailable().to_string(),
            "the plugins are not available"
        );
    }

    #[test]
    fn names_survive_the_text() {
        let names = vec!["essentials".to_owned(), "ban".to_owned()];

        assert_eq!(decode_names(&encode_names(&names)), names);
        assert_eq!(decode_names(""), Vec::<String>::new());
    }
}
