//! How the three halves of a player model and the weapon go together.

use alloc::vec::Vec;
use core::time::Duration;

use glam::{Affine3A, Mat3, Vec3};

use crate::model::animation::{Animations, Blend};
use crate::model::mesh::{Mesh, Part};

/// How far legs turn away from the view, by the direction the player moves in.
const LEG_TURNS: [f32; 8] = [0.0, 22.0, 45.0, -22.0, 0.0, 22.0, -45.0, -22.0];
/// The torso follows the legs and the view only in part.
const TORSO_TURN: f32 = 0.25;
const TORSO_PITCH: f32 = 0.75;
/// The bit of an animation number that only tells repetitions apart.
const REPEATED: u8 = 128;

/// A weapon model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gun {
    /// The weapon itself.
    pub body: Mesh,
    /// The turning part some weapons have.
    pub barrel: Option<Mesh>,
    /// The light at the muzzle while it fires.
    pub flash: Option<Mesh>,
    /// What tells where the weapon is seen by the one who holds it.
    pub hand: Option<Mesh>,
}

/// Whether the muzzle of a weapon shows its flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Muzzle {
    /// The weapon fires right now.
    Flashing,
    /// Nothing at the muzzle.
    Dark,
}

impl From<bool> for Muzzle {
    fn from(firing: bool) -> Self {
        if firing { Self::Flashing } else { Self::Dark }
    }
}

impl Gun {
    /// The parts of the weapon as its holder sees it from `view`.
    #[must_use]
    pub fn seen<'a>(&'a self, view: Affine3A, muzzle: Muzzle) -> Vec<Part<'a>> {
        self.hand
            .as_ref()
            .and_then(|hand| {
                Part::still(hand, view).attached("tag_weapon", &self.body, Blend::default())
            })
            .map_or_else(Vec::new, |held| self.parts(held, muzzle))
    }

    /// The parts of the weapon at a place.
    #[must_use]
    pub fn parts<'a>(&'a self, body: Part<'a>, muzzle: Muzzle) -> Vec<Part<'a>> {
        let barrel = self
            .barrel
            .as_ref()
            .and_then(|barrel| body.attached("tag_barrel", barrel, Blend::default()));
        let flash = self
            .flash
            .as_ref()
            .filter(|_| muzzle == Muzzle::Flashing)
            .and_then(|flash| body.attached("tag_flash", flash, Blend::default()));
        [Some(body), barrel, flash].into_iter().flatten().collect()
    }
}

/// An animation and how long it has been running.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motion {
    /// The number the game gives the animation, with or without the bit that tells repetitions apart.
    pub animation: u8,
    /// How long ago it began.
    pub running: Duration,
}

/// How a player stands, looks and moves.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stance {
    /// What the legs do.
    pub legs: Motion,
    /// What the torso does.
    pub torso: Motion,
    /// Where the player looks, down is positive, in degrees.
    pub pitch: f32,
    /// Where the player looks, in degrees.
    pub yaw: f32,
    /// The direction of the movement as the game numbers it, from 0 for ahead to 7.
    pub direction: u8,
    /// Whether the player is alive.
    pub alive: bool,
    /// Whether the weapon fires right now.
    pub firing: bool,
}

/// A player model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Character {
    /// The legs, to which everything else is attached.
    pub lower: Mesh,
    /// The torso.
    pub upper: Mesh,
    /// The head.
    pub head: Mesh,
    /// The animations of legs and torso.
    pub animations: Animations,
}

fn turn(pitch: f32, yaw: f32) -> Mat3 {
    Mat3::from_rotation_z(yaw.to_radians()) * Mat3::from_rotation_y(pitch.to_radians())
}

impl Character {
    fn frames(&self, motion: Motion) -> Blend {
        self.animations
            .get(motion.animation & !REPEATED)
            .at(motion.running)
    }

    /// The parts of a player at `origin`, with the weapon in the hands while the player is alive.
    pub fn pose<'a>(
        &'a self,
        origin: Vec3,
        stance: &Stance,
        gun: Option<&'a Gun>,
    ) -> Vec<Part<'a>> {
        let pitch = (stance.pitch + 180.0).rem_euclid(360.0) - 180.0;
        let (offset, pitch) = if stance.alive {
            let direction = usize::from(stance.direction) % LEG_TURNS.len();
            (LEG_TURNS[direction], pitch)
        } else {
            (0.0, 0.0)
        };
        let legs_turn = turn(0.0, stance.yaw + offset);
        let torso_turn = turn(pitch * TORSO_PITCH, stance.yaw + offset * TORSO_TURN);
        let head_turn = turn(pitch, stance.yaw);
        // Each part is turned relative to the one it is attached to.
        let relative = |to: Mat3, turn: Mat3| Affine3A::from_mat3(to.transpose() * turn);

        let legs = Part {
            mesh: &self.lower,
            frames: self.frames(stance.legs),
            place: Affine3A::from_translation(origin) * Affine3A::from_mat3(legs_turn),
        };
        let mut parts = Vec::from([legs]);
        let Some(mut torso) = legs.attached("tag_torso", &self.upper, self.frames(stance.torso))
        else {
            return parts;
        };
        torso.place *= relative(legs_turn, torso_turn);
        parts.push(torso);
        if let Some(mut head) = torso.attached("tag_head", &self.head, Blend::default()) {
            head.place *= relative(torso_turn, head_turn);
            parts.push(head);
        }
        if let Some(gun) = gun.filter(|_| stance.alive)
            && let Some(held) = torso.attached("tag_weapon", &gun.body, Blend::default())
        {
            parts.extend(gun.parts(held, Muzzle::from(stance.firing)));
        }
        parts
    }
}

#[cfg(test)]
mod character_tests {
    use glam::Vec3A;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::model::md3::Model;
    use crate::model::mesh::Cover;
    use crate::model::test_models;

    fn mesh(tags: &[(&str, [f32; 3])]) -> Mesh {
        Mesh {
            model: Model::parse(&test_models::md3(tags, "skin", 1)).expect("a model"),
            covers: Vec::from([Cover::Plain]),
        }
    }

    fn character() -> Character {
        Character {
            lower: mesh(&[("tag_torso", [0.0, 0.0, 10.0])]),
            upper: mesh(&[
                ("tag_head", [0.0, 0.0, 20.0]),
                ("tag_weapon", [8.0, 0.0, 0.0]),
            ]),
            head: mesh(&[]),
            animations: Animations::default(),
        }
    }

    #[test]
    fn the_parts_are_stacked_and_turned() {
        let character = character();
        let gun = Gun {
            body: mesh(&[]),
            ..Gun::default()
        };
        let stance = Stance {
            yaw: 90.0,
            alive: true,
            ..Stance::default()
        };

        let parts = character.pose(Vec3::new(100.0, 0.0, 0.0), &stance, Some(&gun));

        let places: Vec<Vec3A> = parts.iter().map(|part| part.place.translation).collect();
        let expected = [
            Vec3A::new(100.0, 0.0, 0.0),
            Vec3A::new(100.0, 0.0, 10.0),
            Vec3A::new(100.0, 0.0, 30.0),
            Vec3A::new(100.0, 8.0, 10.0),
        ];
        assert_eq!(places.len(), expected.len());
        for (place, expected) in places.iter().zip(expected) {
            assert!(place.abs_diff_eq(expected, 1e-4), "{place} {expected}");
        }
    }

    #[test]
    fn the_head_looks_where_the_player_looks_and_the_dead_hold_nothing() {
        let character = character();
        let gun = Gun::default();
        let stance = Stance {
            pitch: 40.0,
            yaw: 10.0,
            direction: 2,
            alive: true,
            ..Stance::default()
        };

        let alive = character.pose(Vec3::ZERO, &stance, None);
        let dead = character.pose(
            Vec3::ZERO,
            &Stance {
                alive: false,
                ..stance
            },
            Some(&gun),
        );

        let ahead = |part: &Part<'_>| part.place.transform_vector3(Vec3::X);
        assert!(ahead(&alive[2]).abs_diff_eq(turn(40.0, 10.0) * Vec3::X, 1e-4));
        assert!(ahead(&alive[0]).abs_diff_eq(turn(0.0, 55.0) * Vec3::X, 1e-4));
        assert_eq!(dead.len(), 3);
    }
}
