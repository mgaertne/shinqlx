//! Reads the maps, arena blocks and factories that a Quake Live server has installed.
//!
//! The module is pure Rust and knows nothing about Python; the Python layer builds on top of it.

pub(crate) mod archive;
pub(crate) mod block;
pub(crate) mod bsp;
pub(crate) mod catalog;
pub(crate) mod factory;
pub(crate) mod filesystem;
pub(crate) mod gametype;
pub(crate) mod loader;
pub(crate) mod model;
pub(crate) mod name;
#[cfg(all(test, not(miri)))]
mod properties;
pub(crate) mod scan;
pub(crate) mod sources;
pub(crate) mod store;

/// Removes the control characters (below 0x20) from text taken from a file; everything else stays verbatim.
fn strip_control(text: &str) -> String {
    text.chars().filter(|c| *c >= ' ').collect()
}
