//! What can be seen at one moment.

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use crate::scene::effect::Occurrence;
use crate::scene::shotgun::PELLETS;
use crate::scene::standing::Standing;
use crate::{Team, Weapon};

/// An animation of a player model and how long it has been running.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Animation {
    /// The number the game gives the animation, with the bit that tells repetitions apart.
    pub number: u8,
    /// How long ago it began.
    pub running: Duration,
}

/// A player who takes part in the game.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// The client number.
    pub client: u8,
    /// The name without color codes, empty if the recording tells none.
    pub name: String,
    /// The name with its color codes as the player typed it, empty if the recording tells none.
    pub colored_name: String,
    /// The team.
    pub team: Team,
    /// The position, the middle of the player's box.
    pub position: [f32; 3],
    /// The speed in units per second.
    pub velocity: [f32; 3],
    /// Where the player looks, down is positive, in degrees.
    pub pitch: f32,
    /// Where the player looks, counterclockwise from the `x` axis, in degrees.
    pub yaw: f32,
    /// The height of the eyes above the position.
    pub eye_height: f32,
    /// The health.
    pub health: i16,
    /// The armor.
    pub armor: i16,
    /// The weapon held.
    pub weapon: Option<Weapon>,
    /// The ammunition of the weapon held, negative if it needs none or never runs out.
    pub ammo: Option<i16>,
    /// The most of that ammunition a player can have: what players are armed with in arena games like
    /// Clan Arena, else what they can pick up, and never less than anyone carries in the recording.
    /// Recordings that do not note what players are armed with tell the most anyone carries. `None` if
    /// unknown.
    pub full_ammo: Option<i16>,
    /// Whether the player is alive.
    pub alive: bool,
    /// Whether the fire button of a weapon with a lasting effect is held.
    pub firing: bool,
    /// Whether nothing is left to see, like after being blown to pieces.
    pub hidden: bool,
    /// The model setting like `sarge/default`, empty if the recording tells none.
    pub model: String,
    /// What the legs do.
    pub legs: Animation,
    /// What the torso does.
    pub torso: Animation,
    /// The direction of the movement as the game numbers it, from 0 for ahead to 7.
    pub direction: u8,
    /// How long the player has had the weapon in the hand, as far as the recording tells.
    pub weapon_held_for: Duration,
    /// The weapons the player owns or has ammunition for, in the order the game numbers them.
    pub arsenal: Vec<Armament>,
    /// The power-ups that are running.
    pub powerups: Vec<ActivePowerup>,
}

/// A weapon of a player and its ammunition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Armament {
    /// The weapon.
    pub weapon: Weapon,
    /// Whether the player owns the weapon, not only ammunition for it.
    pub owned: bool,
    /// The ammunition, negative if it needs none or never runs out.
    pub ammo: i16,
    /// Like [`Player::full_ammo`].
    pub full_ammo: Option<i16>,
}

/// A power-up of the game that lasts for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Powerup {
    /// Quad Damage.
    Quad,
    /// Battle Suit.
    BattleSuit,
    /// Haste.
    Haste,
    /// Invisibility.
    Invisibility,
    /// Regeneration.
    Regeneration,
    /// Flight.
    Flight,
    /// Invulnerability.
    Invulnerability,
}

impl Powerup {
    /// All of them, in the order the game numbers them.
    pub const ALL: [Self; 7] = [
        Self::Quad,
        Self::BattleSuit,
        Self::Haste,
        Self::Invisibility,
        Self::Regeneration,
        Self::Flight,
        Self::Invulnerability,
    ];
}

/// A power-up a player has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivePowerup {
    /// Which one.
    pub powerup: Powerup,
    /// How long it lasts from now on.
    pub left: Duration,
}

impl Player {
    /// Where the player sees from.
    #[must_use]
    pub fn eye(&self) -> [f32; 3] {
        let [x, y, z] = self.position;
        [x, y, z + self.eye_height]
    }
}

/// Someone of a team who is out of the game for now and watches, like the dead until the next round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spectating {
    /// The client number.
    pub client: u8,
    /// The name without color codes.
    pub name: String,
    /// The name with its color codes as the player typed it.
    pub colored_name: String,
    /// The team.
    pub team: Team,
}

/// A projectile in flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Missile {
    /// The weapon that fired it.
    pub weapon: Option<Weapon>,
    /// Where it is.
    pub position: [f32; 3],
    /// Where it flies, in units per second.
    pub velocity: [f32; 3],
}

/// An item that can be picked up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    /// The number the game gives the kind of item.
    pub kind: u32,
    /// Where it is.
    pub position: [f32; 3],
}

/// A part of the map that moves, like a door or a platform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mover {
    /// The number of the part, as the map counts them.
    pub model: u32,
    /// How far it is from where the map places it.
    pub offset: [f32; 3],
}

/// A shot that was fired a moment ago. Recordings only hold shots if the server noted them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// Who fired.
    pub client: u8,
    /// The weapon.
    pub weapon: Option<Weapon>,
    /// The eyes of the shooter at the time of the shot.
    pub from: [f32; 3],
    /// The pitch of the view in degrees.
    pub pitch: f32,
    /// The yaw of the view in degrees.
    pub yaw: f32,
    /// How long ago, from 0 for now to 1 for about to be forgotten.
    pub age: f32,
}

/// A shotgun blast that was fired a moment ago.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blast {
    /// The muzzle.
    pub from: [f32; 3],
    /// The directions of the pellets, each of length 1.
    pub pellets: [[f32; 3]; PELLETS],
    /// How long ago, from 0 for now to 1 for about to be forgotten.
    pub age: f32,
}

/// The trail of a railgun shot that was fired a moment ago.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailTrail {
    /// Where it starts, a little beside the eyes.
    pub from: [f32; 3],
    /// Where it hit a player or a wall.
    pub to: [f32; 3],
    /// How long ago, from 0 for now to 1 for about to be forgotten.
    pub age: f32,
}

/// What makes a sound that goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HumSource {
    /// A projectile of this weapon in flight.
    Projectile(Weapon),
    /// A sound of this name, which the map or the server has put somewhere.
    Sound(String),
}

/// A sound that goes on as long as what makes it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Hum {
    /// The number of the entity that makes it, which tells two equal sounds apart.
    pub entity: u16,
    /// What makes it.
    pub source: HumSource,
    /// Where it is.
    pub position: [f32; 3],
}

/// Everything that is there at one moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// The players who take part, in the order of their client numbers.
    pub players: Vec<Player>,
    /// Those of the teams who only watch right now, in the order of their client numbers.
    pub out: Vec<Spectating>,
    /// The projectiles.
    pub missiles: Vec<Missile>,
    /// The items that can be picked up now.
    pub items: Vec<Item>,
    /// The moving parts of the map.
    pub movers: Vec<Mover>,
    /// The shots of the last moments.
    pub shots: Vec<Shot>,
    /// The shotgun blasts of the last moments.
    pub blasts: Vec<Blast>,
    /// The railgun trails of the last moments.
    pub rails: Vec<RailTrail>,
    /// The time since the begin of the recording.
    pub at: Duration,
    /// What happened in the last second.
    pub recent: Vec<Occurrence>,
    /// The score and the clock, `None` without a scene.
    pub standing: Option<Standing>,
}
