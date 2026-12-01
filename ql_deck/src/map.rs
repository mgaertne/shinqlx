//! Finds Quake Live maps in a game directory and reads their geometry, to show them outside of the game.

mod geometry;
mod ray;
mod shader;
mod source;
#[cfg(test)]
mod test_maps;
mod textures;

pub use geometry::{Batch, BspError, Geometry, LIGHTMAP_SIDE, Vertex};
pub use ray::Walls;
#[cfg(all(test, unix))]
pub use source::WORKSHOP_DIRECTORY;
pub use source::{GameFolder, MapError, MapName, MapSource};
#[cfg(test)]
pub use test_maps::bsp_of_quads;
pub use textures::{AssetSource, Paint, Texture, is_asset_name, textures};
