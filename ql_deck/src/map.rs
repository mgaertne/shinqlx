//! Finds Quake Live maps in a game directory and reads their geometry, to show them outside of the game.

mod animation;
mod deform;
mod geometry;
mod material;
mod ray;
mod shader;
mod source;
#[cfg(test)]
mod test_maps;
mod textures;

pub use animation::{Affine, Animation, Form, Moment, Wave};
pub use deform::{Deform, MOST_DEFORMS, Pivot, pivots};
pub use geometry::{Batch, BspError, Geometry, LIGHTMAP_SIDE, Vertex};
pub use material::{AlphaTest, Blend, Coordinates, Cull, Factor, Light, Look, Sky, Stage};
pub use ray::Walls;
#[cfg(all(test, unix))]
pub use source::WORKSHOP_DIRECTORY;
pub use source::{GameFolder, MapError, MapName, MapSource};
#[cfg(test)]
pub use test_maps::{bsp_of_quads, bsp_with_sky};
pub use textures::{AssetSource, Frame, Paint, Texture, is_asset_name, textures};
