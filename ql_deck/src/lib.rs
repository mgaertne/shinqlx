//! A window for the administrators of shinqlx servers: it browses recordings, previews them in three
//! dimensions, converts them to demos and shows the rcon and stats consoles.

extern crate alloc;

// only here so that the lower bound in Cargo.toml for -Z minimal-versions counts as used
use num_bigint as _;

mod app;
mod connect;
mod connections;
mod console;
pub mod demos;
mod dialogs;
mod icon;
mod map;
mod model;
mod preview;
mod putty;
mod shortcuts;
pub mod ssh;
mod task;
mod theme;

pub use app::App;
pub use connections::{Connections, Kind, Origin, SshClient, SshTarget, Target, ZmqTarget};
pub use dialogs::FolderPicker;
pub use icon::icon;
pub use preview::MapPlaces;
