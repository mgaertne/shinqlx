//! The core of the ports and adapters layout.
//!
//! The domain describes what shinqlx needs from the server in its own terms. It knows neither the C
//! structures of the engine nor pyo3. The adapters implement the ports: `engine` talks to the Quake Live
//! binary, `python` makes the domain usable from plugins, and `composition` connects both.

pub(crate) mod client_commands;
pub(crate) mod command_line;
pub(crate) mod configstring;
pub(crate) mod console;
pub(crate) mod cvar;
pub(crate) mod entities;
pub(crate) mod entity_control;
pub(crate) mod game_events;
pub(crate) mod level;
pub(crate) mod player_control;
pub(crate) mod players;
pub(crate) mod scripting;
