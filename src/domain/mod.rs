//! The core of the ports and adapters layout.
//!
//! The domain describes what shinqlx needs from the server in its own terms. It knows neither the C
//! structures of the engine nor pyo3. The adapters implement the ports: `engine` talks to the Quake Live
//! binary, `python` makes the domain usable from plugins, and `composition` connects both.

use core::fmt;

pub(crate) mod client_commands;
pub(crate) mod command_line;
#[allow(
    dead_code,
    reason = "the plugin crate that registers commands without Python follows"
)]
pub(crate) mod commands;
pub(crate) mod configstring;
pub(crate) mod console;
pub(crate) mod console_capture;
pub(crate) mod cvar;
pub(crate) mod database;
pub(crate) mod demo_recorder;
pub(crate) mod derived_events;
pub(crate) mod entities;
pub(crate) mod entity_control;
#[allow(
    dead_code,
    reason = "the plugin crate that subscribes without Python follows"
)]
pub(crate) mod event_hub;
pub(crate) mod game_events;
pub(crate) mod game_info;
pub(crate) mod kept_replies;
pub(crate) mod level;
pub(crate) mod messages;
pub(crate) mod permission_levels;
pub(crate) mod player_control;
pub(crate) mod player_death;
pub(crate) mod players;
pub(crate) mod plugin_control;
pub(crate) mod priority;
pub(crate) mod scripting;
pub(crate) mod stats_events;
pub(crate) mod votes;
pub(crate) mod workshop_mounts;

/// The engine behind a port is not available yet, so nothing could be read or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) struct EngineUnavailable;

impl fmt::Display for EngineUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("main quake live engine not set")
    }
}

impl core::error::Error for EngineUnavailable {}

#[cfg(test)]
mod tests {
    use super::EngineUnavailable;

    #[test]
    fn the_message_names_the_missing_engine() {
        assert_eq!(
            EngineUnavailable.to_string(),
            "main quake live engine not set"
        );
    }
}
