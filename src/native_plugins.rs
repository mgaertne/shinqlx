//! The plugins of the server that are written in Rust against the plugin API and built into it.
//!
//! The Python side only starts them: the entries in `python::native_plugins` keep the names of the
//! plugins in the list of the plugins.

mod answers;
pub(crate) mod ban;
pub(crate) mod chat_log;
pub(crate) mod clan;
pub(crate) mod demos;
pub(crate) mod essentials;
mod host_ext;
mod later;
pub(crate) mod mapnames;
pub(crate) mod motd;
pub(crate) mod names;
pub(crate) mod permission;
pub(crate) mod plugin_manager;
pub(crate) mod silence;
mod sounds;
#[cfg(test)]
mod target_forms;
pub(crate) mod workshop;
