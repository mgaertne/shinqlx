//! Reads the models of Quake Live players, weapons and projectiles and poses them, to show a game
//! outside of the game.

mod animation;
mod character;
mod library;
mod md3;
mod mesh;
#[cfg(test)]
mod test_models;

pub use character::{Motion, Muzzle, Stance};
pub use library::{Appearance, Library, Projectile};
pub use mesh::{Corner, Cover, Part};
#[cfg(test)]
pub use test_models::md3;
