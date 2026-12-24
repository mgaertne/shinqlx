//! What happens for a moment and can be seen or heard, like a shot or a step.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use crate::{EntityKind, EntityState, Frame, PlayerState, Weapon};

/// The flag of a one-off entity that repeats an event of a player state.
const EF_PLAYER_EVENT: u32 = 16;
const CS_SOUNDS: u32 = 273;
const EVENT_NUMBER_MASK: u32 = 0xff;
/// A bigger step of the event counter of a player means that it started again.
const MOST_NEW_EVENTS: u32 = 1000;

/// What a step or a fall is heard on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ground {
    /// Plain ground.
    Plain,
    /// Metal.
    Metal,
    /// Shallow water.
    Water,
    /// Snow.
    Snow,
    /// Wood.
    Wood,
}

/// How hard a player lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fall {
    /// Barely worth a sound.
    Short,
    /// It hurts a little.
    Medium,
    /// It hurts.
    Far,
}

/// What a projectile or bullet hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Surface {
    /// A player.
    Flesh,
    /// A wall.
    Wall,
    /// A wall of metal.
    Metal,
}

/// Something that happens once.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Effect {
    /// A weapon is fired.
    Fire(Weapon),
    /// A shot or projectile hits.
    Impact(Option<Weapon>, Surface),
    /// A projectile bounces off.
    Bounce,
    /// A step.
    Step(Ground),
    /// A player lands.
    Fall(Fall),
    /// A jump.
    Jump,
    /// A jump pad throws a player.
    JumpPad,
    /// A player gets into water.
    WaterEnter,
    /// A player gets out of water.
    WaterLeave,
    /// A player dives under.
    Dive,
    /// A player comes up again.
    Surface,
    /// A player is hurt and has this much health left.
    Pain(u32),
    /// A player dies, with one of three cries.
    Death(u8),
    /// A player drowns.
    Drown,
    /// A player is blown to pieces.
    Gib,
    /// A player picks up the item of this kind.
    Pickup(u32),
    /// An item of this kind that all hear is picked up.
    Announced(u32),
    /// An item is there again.
    Respawn,
    /// A player appears out of a teleporter.
    TeleportIn,
    /// A player disappears into a teleporter.
    TeleportOut,
    /// The weapon is changed.
    ChangeWeapon,
    /// A weapon without ammunition is fired.
    NoAmmo,
    /// A player taunts.
    Taunt,
    /// A sound the map or the server names, heard from a place.
    Sound(String),
    /// A sound the server names that all hear alike.
    Announcement(String),
}

/// An effect at its time and place.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    /// The time since the begin of the recording.
    pub at: Duration,
    /// The player who causes it, if it is one.
    pub client: Option<u8>,
    /// Where it happens.
    pub position: [f32; 3],
    /// What happens.
    pub effect: Effect,
}

/// The events of a player state seen last.
#[derive(Debug, Clone, Copy)]
struct Counted {
    sequence: u32,
    external: u32,
}

/// Finds in each frame what is new since the frame before.
#[derive(Debug, Default)]
pub(crate) struct Effects {
    pub(crate) list: Vec<Occurrence>,
    /// The sound names of the configstrings by their number.
    sounds: BTreeMap<u32, String>,
    players: BTreeMap<u8, Counted>,
    /// The event of each entity of the last frame.
    entities: BTreeMap<u16, u32>,
}

/// What an event number and its detail mean for the one who causes it.
fn effect(event: u32, detail: u32, weapon: Option<Weapon>) -> Option<Effect> {
    Some(match event {
        1 => Effect::Step(Ground::Plain),
        2 => Effect::Step(Ground::Metal),
        3..=5 => Effect::Step(Ground::Water),
        81 => Effect::Step(Ground::Snow),
        82 => Effect::Step(Ground::Wood),
        6 => Effect::Fall(Fall::Short),
        7 => Effect::Fall(Fall::Medium),
        8 => Effect::Fall(Fall::Far),
        9 => Effect::JumpPad,
        10 => Effect::Jump,
        11 => Effect::WaterEnter,
        12 => Effect::WaterLeave,
        13 => Effect::Dive,
        14 => Effect::Surface,
        15 | 83 => Effect::Pickup(detail),
        16 => Effect::Announced(detail),
        17 => Effect::NoAmmo,
        18 => Effect::ChangeWeapon,
        20 => Effect::Fire(weapon?),
        37 => Effect::Respawn,
        39 => Effect::TeleportIn,
        40 => Effect::TeleportOut,
        41 => Effect::Bounce,
        45 => Effect::Impact(weapon, Surface::Flesh),
        46 | 48 => Effect::Impact(weapon, Surface::Wall),
        47 => Effect::Impact(weapon, Surface::Flesh),
        49 => Effect::Impact(weapon, Surface::Metal),
        53 => Effect::Pain(detail),
        54..=56 => Effect::Death(u8::try_from(event - 53).ok()?),
        57 => Effect::Drown,
        63 => Effect::Gib,
        74 => Effect::Taunt,
        _ => return None,
    })
}

impl Effects {
    /// The sound names the recording has told, by their numbers.
    pub(crate) fn sounds(&self) -> &BTreeMap<u32, String> {
        &self.sounds
    }

    pub(crate) fn configstring(&mut self, index: u16, value: &[u8]) {
        let Some(number) = u32::from(index)
            .checked_sub(CS_SOUNDS)
            .filter(|number| (1..256).contains(number))
        else {
            return;
        };
        self.sounds
            .insert(number, String::from_utf8_lossy(value).to_ascii_lowercase());
    }

    pub(crate) fn frame(&mut self, at: Duration, frame: &Frame) {
        for (client, state) in &frame.players {
            if state.client_number() == i32::from(*client) {
                self.player(at, *client, state);
            }
        }
        let mut entities = BTreeMap::new();
        for entity in &frame.entities {
            let state = &entity.state;
            let key = match state.kind() {
                // Their events are known from the player states.
                EntityKind::Player => continue,
                EntityKind::Event(event) => event,
                _ => state.event_field(),
            };
            entities.insert(entity.state.number, key);
            if self.entities.get(&entity.state.number) != Some(&key) {
                self.entity(at, frame.server_time, state);
            }
        }
        self.entities = entities;
    }

    fn player(&mut self, at: Duration, client: u8, state: &PlayerState) {
        let now = Counted {
            sequence: state.event_sequence(),
            external: state.external_event(),
        };
        let Some(before) = self.players.insert(client, now) else {
            return;
        };
        let new = match now.sequence.wrapping_sub(before.sequence) & 0xffff {
            new if new > MOST_NEW_EVENTS => now.sequence,
            new => new,
        };
        let slots = state.events();
        let predicted = (1..=new.min(2)).rev().map(|back| {
            let slot = now.sequence.wrapping_sub(back) % 2;
            slots[slot as usize]
        });
        let external = (now.external != before.external).then(|| {
            (
                now.external & EVENT_NUMBER_MASK,
                state.external_event_parameter(),
            )
        });
        for (event, detail) in predicted.chain(external) {
            if let Some(effect) = effect(event, detail, state.weapon()) {
                self.list.push(Occurrence {
                    at,
                    client: Some(client),
                    position: state.origin(),
                    effect,
                });
            }
        }
    }

    fn entity(&mut self, at: Duration, server_time: i32, state: &EntityState) {
        let detail = state.event_parameter();
        let found = match state.kind() {
            EntityKind::Event(_) if state.flags() & EF_PLAYER_EVENT != 0 => None,
            EntityKind::Event(42) => self.sounds.get(&detail).cloned().map(Effect::Sound),
            EntityKind::Event(43) => self.sounds.get(&detail).cloned().map(Effect::Announcement),
            EntityKind::Event(event) => effect(event, detail, state.weapon()),
            _ => effect(state.attached_event(), detail, state.weapon()),
        };
        if let Some(effect) = found {
            self.list.push(Occurrence {
                at,
                client: None,
                position: state.position_at(server_time),
                effect,
            });
        }
    }
}

#[cfg(test)]
mod effect_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::step(2, 0, None, Some(Effect::Step(Ground::Metal)))]
    #[case::shot(20, 0, Some(Weapon::Railgun), Some(Effect::Fire(Weapon::Railgun)))]
    #[case::shot_without_weapon(20, 0, None, None)]
    #[case::death(55, 0, None, Some(Effect::Death(2)))]
    #[case::pain(53, 40, None, Some(Effect::Pain(40)))]
    #[case::pickup(15, 7, None, Some(Effect::Pickup(7)))]
    #[case::unknown(200, 0, None, None)]
    fn event_numbers_have_a_meaning(
        #[case] event: u32,
        #[case] detail: u32,
        #[case] weapon: Option<Weapon>,
        #[case] expected: Option<Effect>,
    ) {
        assert_eq!(effect(event, detail, weapon), expected);
    }

    #[test]
    fn sound_names_are_taken_from_their_configstrings() {
        let mut effects = Effects::default();

        effects.configstring(274, b"sound/World/Bell.wav");
        effects.configstring(273, b"nothing");
        effects.configstring(529, b"a player");

        assert_eq!(
            effects.sounds,
            BTreeMap::from([(1, "sound/world/bell.wav".into())])
        );
    }
}
