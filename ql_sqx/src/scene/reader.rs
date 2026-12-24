//! Reads a recording once and keeps what scenes are made of.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::time::Duration;
use std::io::Read;

use crate::clock::Clock;
use crate::scene::actors::Powerup;
use crate::scene::effect::Effects;
use crate::scene::message::Messages;
use crate::scene::passing::Passing;
use crate::scene::replay::{Marker, MarkerKind, Pause, Replay};
use crate::scene::shotgun::{Aim, EVENT_SHOTGUN};
use crate::scene::standing::Book;
use crate::state::ARRAY_LENGTH;
use crate::{
    ArchiveError, ArchiveReader, EntityKind, EntityState, Event, Frame, GameEvent, Happening,
    PlayerState, Record, Team, Timeline, Trajectory, Warmup, Weapon, events,
};

const CS_SERVERINFO: u16 = 0;
/// The number the game gives the event of a rail trail.
const EVENT_RAIL_TRAIL: u32 = 50;
/// The number the game gives a sound all teams hear, like that of a capture.
const EVENT_TEAM_SOUND: u32 = 44;
/// The power-ups that are flags, by the numbers of the game.
const RED_FLAG: usize = 1;
const BLUE_FLAG: usize = 2;
const NEUTRAL_FLAG: usize = 3;
/// The number the game gives Quad Damage, the first of the power-ups.
const FIRST_POWERUP: usize = 4;
const CS_PLAYERS: u16 = 529;
/// Holds the server time the running pause of the game began at.
const CS_PAUSE_START: u16 = 669;
const CLIENTS: u16 = 64;
const EF_DEAD: u32 = 1;
const EF_TELEPORT: u32 = 4;
const EF_NO_DRAW: u32 = 128;
const EF_FIRING: u32 = 256;

/// A player as one frame shows it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) client: u8,
    pub(crate) position: [f32; 3],
    pub(crate) velocity: [f32; 3],
    pub(crate) pitch: f32,
    pub(crate) yaw: f32,
    pub(crate) eye_height: i16,
    pub(crate) health: i16,
    pub(crate) armor: i16,
    pub(crate) weapon: Option<Weapon>,
    pub(crate) ammo: Option<i16>,
    pub(crate) alive: bool,
    pub(crate) firing: bool,
    /// Whether nothing is left to see, like after being blown to pieces.
    pub(crate) hidden: bool,
    pub(crate) legs: Since,
    pub(crate) torso: Since,
    pub(crate) direction: u8,
    /// Changes whenever the player jumps to another place at once.
    pub(crate) teleport: bool,
    /// Since when the weapon is held.
    pub(crate) armed_from: u32,
    /// A bit for every weapon owned, by the numbers of the weapons.
    pub(crate) owned: u16,
    pub(crate) ammunition: [i16; ARRAY_LENGTH],
    /// The server times the power-ups end at, `0` for those that do not run.
    pub(crate) powerups: [i32; Powerup::ALL.len()],
}

/// An animation and the time it began at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Since {
    pub(crate) animation: u8,
    pub(crate) from: u32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Moving {
    pub(crate) entity: u16,
    /// The weapon of a projectile, the model of a mover, the number of a sound.
    pub(crate) what: u32,
    pub(crate) trajectory: Trajectory,
}

/// What is kept of a frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Moment {
    /// The time since the begin of the recording in milliseconds.
    pub(crate) at: u32,
    pub(crate) server_time: i32,
    pub(crate) players: Vec<Sample>,
    /// The clients who watch someone else.
    pub(crate) watching: Vec<u8>,
    pub(crate) missiles: Vec<Moving>,
    pub(crate) movers: Vec<Moving>,
    /// The entities that make a sound that goes on.
    pub(crate) sounding: Vec<Moving>,
    pub(crate) items: Vec<(u32, [f32; 3])>,
}

/// Who a client number stands for, from a time on.
#[derive(Debug, Clone)]
pub(crate) struct Identity {
    pub(crate) from: u32,
    pub(crate) name: Arc<str>,
    /// The name with its color codes.
    pub(crate) colored_name: Arc<str>,
    pub(crate) team: Team,
    /// The model setting of the player.
    pub(crate) model: Arc<str>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fired {
    pub(crate) at: u32,
    pub(crate) shot: crate::Shot,
}

/// Something and the time since the begin of the recording it happened at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timed<T> {
    pub(crate) at: u32,
    pub(crate) what: T,
}

/// The ends of a rail trail.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Rail {
    pub(crate) from: [f32; 3],
    pub(crate) to: [f32; 3],
}

impl Rail {
    fn of(state: &EntityState) -> Self {
        Self {
            from: state.second_origin(),
            to: state.trajectory().base,
        }
    }
}

#[derive(Default)]
struct Reading {
    replay: Replay,
    timeline: Timeline,
    clock: Clock,
    at: u32,
    messages: Messages,
    warmup: Option<Warmup>,
    /// The number and start of the round that was announced last.
    announced: Option<(u32, i32)>,
    effects: Effects,
    blasts: Passing<Aim>,
    rails: Passing<Rail>,
    team_sounds: Passing<u32>,
    /// Who carried each flag last, by the number of its power-up.
    carriers: [Option<u8>; NEUTRAL_FLAG + 1],
    /// When the running pause began.
    paused: Option<Duration>,
    /// The score and the clock as told so far.
    book: Book,
    server_time: i32,
    animations: BTreeMap<u8, [Since; 2]>,
    /// The weapon every client holds and since when.
    hands: BTreeMap<u8, (Option<Weapon>, u32)>,
}

pub(crate) fn read<R: Read>(mut recording: ArchiveReader<R>) -> Result<Replay, ArchiveError> {
    let mut reading = Reading::default();
    while let Some(record) = recording.next_record()? {
        let events = reading.timeline.record(&record);
        reading.take(record);
        for event in events {
            reading.event(event);
        }
    }
    reading.pause_ends();
    reading.replay.sounds = reading.effects.sounds().clone();
    reading.replay.messages = reading.messages.list;
    reading.replay.occurrences = reading.effects.list;
    Ok(reading.replay)
}

impl Reading {
    fn take(&mut self, record: Record) {
        match record {
            Record::Start {
                meta,
                configstrings,
            } => {
                self.replay.meta = meta.into_iter().collect();
                if let Some(rate) = self.replay.meta.get("sv_fps") {
                    self.clock.set_rate(rate);
                }
                for (index, value) in configstrings {
                    self.configstring(index, &value);
                }
            }
            Record::Event(Event::Configstring { index, value }) => {
                self.configstring(index, &value);
            }
            Record::Event(Event::Frame(frame)) => self.frame(&frame),
            Record::Event(Event::Shot(shot)) => {
                self.replay.shots.push(Fired { at: self.at, shot });
            }
            Record::Event(Event::Command { recipient, command }) => {
                let at = Duration::from_millis(u64::from(self.at));
                self.messages.take(at, recipient, command);
            }
            _ => {}
        }
    }

    fn configstring(&mut self, index: u16, value: &[u8]) {
        self.effects.configstring(index, value);
        self.book.configstring(index, value, self.server_time);
        if self.replay.standings.last().map(|last| &last.what) != Some(&self.book) {
            let what = self.book.clone();
            self.replay.standings.push(Timed { at: self.at, what });
        }
        if index == CS_PAUSE_START {
            if matches!(value, b"" | b"0") {
                self.pause_ends();
            } else {
                self.paused.get_or_insert(self.clock.now());
            }
        }
        if index == CS_SERVERINFO {
            self.replay.ammunition.game_type = core::str::from_utf8(value)
                .ok()
                .and_then(|info| events::info_value(info, "g_gametype")?.parse().ok());
        }
        let Some(client) = index
            .checked_sub(CS_PLAYERS)
            .filter(|&client| client < CLIENTS)
            .and_then(|client| u8::try_from(client).ok())
        else {
            return;
        };
        let Some(name) = crate::player_info(value, "n") else {
            return;
        };
        let team = match crate::player_info(value, "t").as_deref() {
            Some("1") => Team::Red,
            Some("2") => Team::Blue,
            Some("3") => Team::Spectator,
            _ => Team::Free,
        };
        let colored_name = name;
        let name = crate::without_colors(&colored_name);
        let model = crate::player_info(value, "model").unwrap_or_default();
        let identities = self.replay.identities.entry(client).or_default();
        let unchanged = identities.last().is_some_and(|last| {
            *last.colored_name == *colored_name && last.team == team && *last.model == *model
        });
        if !unchanged {
            identities.push(Identity {
                from: self.at,
                name: name.into(),
                colored_name: colored_name.into(),
                team,
                model: model.into(),
            });
        }
    }

    fn pause_ends(&mut self) {
        if let Some(from) = self.paused.take() {
            let to = self.clock.now();
            self.replay.pauses.push(Pause { from, to });
        }
    }

    fn frame(&mut self, frame: &Frame) {
        self.server_time = frame.server_time;
        self.at = self.clock.frame(frame.server_time);
        let at = self.clock.now();
        self.effects.frame(at, frame);
        for what in self.blasts.begun(frame, EVENT_SHOTGUN, Aim::of) {
            self.replay.blasts.push(Timed { at: self.at, what });
        }
        for what in self.rails.begun(frame, EVENT_RAIL_TRAIL, Rail::of) {
            self.replay.rails.push(Timed { at: self.at, what });
        }
        for (_, state) in &frame.players {
            self.replay.ammunition.carried(&state.ammo);
        }
        self.flags(frame);
        let mut moment = Moment {
            at: self.at,
            server_time: frame.server_time,
            players: frame
                .players
                .iter()
                // A spectator who follows someone carries the state of that player.
                .filter(|(client, state)| state.client_number() == i32::from(*client))
                .map(|(client, state)| {
                    let [legs, torso] = self.animated(*client, state);
                    Sample {
                        legs,
                        torso,
                        armed_from: self.armed(*client, state.weapon()),
                        ..sample(*client, state)
                    }
                })
                .collect(),
            watching: frame
                .players
                .iter()
                .filter(|(client, state)| state.client_number() != i32::from(*client))
                .map(|&(client, _)| client)
                .collect(),
            ..Moment::default()
        };
        for entity in &frame.entities {
            let state = &entity.state;
            let hidden = state.flags() & EF_NO_DRAW != 0;
            let moving = |what| Moving {
                entity: state.number,
                what,
                trajectory: state.trajectory(),
            };
            // Missiles hum by their weapon.
            if state.loop_sound() > 0 && state.kind() != EntityKind::Missile {
                moment.sounding.push(moving(state.loop_sound()));
            }
            match state.kind() {
                EntityKind::Missile if !hidden => moment
                    .missiles
                    .push(moving(state.weapon().map_or(0, Weapon::number))),
                EntityKind::Mover if state.model_index() > 0 => {
                    moment.movers.push(moving(state.model_index()));
                }
                EntityKind::Item if !hidden => moment
                    .items
                    .push((state.model_index(), state.position_at(frame.server_time))),
                _ => {}
            }
        }
        self.replay.moments.push(moment);
    }

    /// Marks the captures and notes who carries the flags.
    fn flags(&mut self, frame: &Frame) {
        let sounds = self
            .team_sounds
            .begun(frame, EVENT_TEAM_SOUND, EntityState::event_parameter);
        for sound in sounds {
            let (team, taken) = match sound {
                0 => (Team::Red, BLUE_FLAG),
                1 => (Team::Blue, RED_FLAG),
                _ => continue,
            };
            let client = self.carriers[taken].or(self.carriers[NEUTRAL_FLAG]);
            self.carriers = Default::default();
            let name = client.map(|client| self.name(client));
            self.replay.markers.push(Marker {
                at: self.clock.now(),
                kind: MarkerKind::FlagCapture { team, client, name },
            });
        }
        for (client, state) in &frame.players {
            if state.client_number() != i32::from(*client) {
                continue;
            }
            for flag in [RED_FLAG, BLUE_FLAG, NEUTRAL_FLAG] {
                if state.powerups[flag] != 0 {
                    self.carriers[flag] = Some(*client);
                }
            }
        }
    }

    fn armed(&mut self, client: u8, weapon: Option<Weapon>) -> u32 {
        let held = self.hands.entry(client).or_insert((weapon, self.at));
        if held.0 != weapon {
            *held = (weapon, self.at);
        }
        held.1
    }

    /// The animations of legs and torso with the times they began at.
    fn animated(&mut self, client: u8, state: &PlayerState) -> [Since; 2] {
        let now = [state.legs_animation(), state.torso_animation()].map(|animation| Since {
            animation: u8::try_from(animation).unwrap_or_default(),
            from: self.at,
        });
        let known = self.animations.entry(client).or_insert(now);
        for (known, now) in known.iter_mut().zip(now) {
            if known.animation != now.animation {
                *known = now;
            }
        }
        *known
    }

    fn event(&mut self, event: GameEvent) {
        let kind = match event.happening {
            Happening::Kill {
                victim,
                killer,
                means,
            } => MarkerKind::Kill {
                victim: self.name(victim),
                killer: killer.map(|killer| self.name(killer)),
                victim_client: victim,
                killer_client: killer,
                means,
            },
            Happening::RoundCountdown { number, starts }
                if starts > 0
                    && self.announced.replace((number, starts)) != Some((number, starts)) =>
            {
                MarkerKind::RoundCountdown { number }
            }
            Happening::RoundStart { number } => MarkerKind::RoundStart { number },
            Happening::RoundEnd { number } => MarkerKind::RoundEnd { number },
            Happening::Warmup(warmup) => match (self.warmup.replace(warmup), warmup) {
                (Some(Warmup::Countdown { .. }), Warmup::Countdown { .. }) => return,
                (_, Warmup::Countdown { .. }) => MarkerKind::MatchCountdown,
                (Some(Warmup::Waiting | Warmup::Countdown { .. }), Warmup::Over) => {
                    MarkerKind::MatchStart
                }
                _ => return,
            },
            _ => return,
        };
        self.replay.markers.push(Marker {
            at: Duration::from_millis(u64::from(self.at)),
            kind,
        });
    }

    fn name(&self, client: u8) -> String {
        self.replay
            .identity(client, self.at)
            .map(|identity| identity.name.to_string())
            .unwrap_or_default()
    }
}

fn sample(client: u8, state: &PlayerState) -> Sample {
    let [pitch, yaw, _] = state.view_angles();
    let flags = state.flags();
    let health = state.health();
    Sample {
        client,
        position: state.origin(),
        velocity: state.velocity(),
        pitch,
        yaw,
        eye_height: i16::try_from(state.view_height()).unwrap_or_default(),
        health,
        armor: state.armor(),
        weapon: state.weapon(),
        ammo: state.weapon().and_then(|weapon| state.ammo_of(weapon)),
        alive: health > 0 && flags & EF_DEAD == 0,
        firing: flags & EF_FIRING != 0,
        hidden: flags & EF_NO_DRAW != 0,
        legs: Since::default(),
        torso: Since::default(),
        direction: u8::try_from(state.movement_direction()).unwrap_or_default(),
        teleport: flags & EF_TELEPORT != 0,
        armed_from: 0,
        owned: state.owned_weapons(),
        ammunition: state.ammo,
        powerups: core::array::from_fn(|index| state.powerups[FIRST_POWERUP + index]),
    }
}

pub(crate) type Identities = BTreeMap<u8, Vec<Identity>>;

#[cfg(test)]
mod reader_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn pauses_last_until_the_game_goes_on_or_the_recording_ends() {
        let mut reading = Reading::default();
        let mut at = |server_time, value: &[u8]| {
            reading.clock.frame(server_time);
            reading.configstring(CS_PAUSE_START, value);
        };

        at(0, b"0");
        at(1000, b"1000");
        at(1500, b"1000");
        at(2000, b"");
        at(3000, b"3000");
        reading.clock.frame(3500);
        reading.pause_ends();

        let second = Duration::from_secs(1);
        assert_eq!(
            reading.replay.pauses,
            [
                Pause {
                    from: second,
                    to: second * 2,
                },
                Pause {
                    from: second * 3,
                    to: Duration::from_millis(3500),
                },
            ]
        );
    }

    #[test]
    fn a_capture_is_credited_to_who_carried_the_other_flag() {
        let carrier = |powerup: usize| {
            let mut state = PlayerState::default();
            state.fields[crate::fields::player_field("clientNum")] = 3;
            state.powerups[powerup] = i32::MAX;
            (3, state)
        };
        let mut captured = EntityState {
            number: 80,
            ..EntityState::default()
        };
        captured.fields[crate::fields::entity_field("eType")] = 13 + EVENT_TEAM_SOUND;
        captured.fields[crate::fields::entity_field("eventParm")] = 1;
        let mut reading = Reading::default();

        reading.flags(&Frame {
            players: vec![carrier(RED_FLAG)],
            ..Frame::default()
        });
        reading.flags(&Frame {
            entities: vec![crate::CapturedEntity {
                state: captured,
                visibility: crate::Visibility::Everyone,
            }],
            ..Frame::default()
        });

        let marked: Vec<_> = reading
            .replay
            .markers
            .into_iter()
            .map(|marker| marker.kind)
            .collect();
        assert_eq!(
            marked,
            [MarkerKind::FlagCapture {
                team: Team::Blue,
                client: Some(3),
                name: Some(String::new()),
            }]
        );
    }

    #[test]
    fn every_countdown_is_marked_once() {
        let mut reading = Reading::default();
        let round = |number, starts| Happening::RoundCountdown { number, starts };
        let counting = |starts| Happening::Warmup(Warmup::Countdown { starts });

        for happening in [
            Happening::Warmup(Warmup::Waiting),
            counting(1000),
            counting(2000),
            Happening::Warmup(Warmup::Over),
            round(1, -1),
            round(1, 3000),
            round(1, 3000),
            Happening::RoundStart { number: 1 },
            round(2, 4000),
        ] {
            reading.event(GameEvent { time: 0, happening });
        }

        let marked: Vec<_> = reading
            .replay
            .markers
            .into_iter()
            .map(|marker| marker.kind)
            .collect();
        assert_eq!(
            marked,
            [
                MarkerKind::MatchCountdown,
                MarkerKind::MatchStart,
                MarkerKind::RoundCountdown { number: 1 },
                MarkerKind::RoundStart { number: 1 },
                MarkerKind::RoundCountdown { number: 2 },
            ]
        );
    }
}
