//! The consoles of the rcon and stats interfaces.

pub(crate) mod colors;
mod history;
mod panel;
mod scrollback;
mod session;
mod suggestions;
mod talk;

pub(crate) use panel::{ConsolePanel, Status};
