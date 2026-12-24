//! A recording in memory and the scenes at its times.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use std::io::Read;

use crate::scene::actors::{
    ActivePowerup, Animation, Armament, Blast, Hum, HumSource, Item, Missile, Mover, Player,
    Powerup, RailTrail, Scene, Shot, Spectating,
};
use crate::scene::ammunition::Ammunition;
use crate::scene::effect::Occurrence;
use crate::scene::message::Message;
use crate::scene::reader::{
    self, Fired, Identities, Identity, Moment, Moving, Rail, Sample, Since, Timed,
};
use crate::scene::shotgun::Aim;
use crate::scene::standing::{Book, Standing};
use crate::{ArchiveError, ArchiveReader, MeansOfDeath, Team, Trajectory, Weapon};

/// How long a shot stays in the scenes, in milliseconds.
const SHOT_LASTS: u32 = 400;
/// How long the scenes name what happened.
const RECENT: Duration = Duration::from_secs(1);
/// How long after a frame things are moved on without a next one, in milliseconds.
const RECENT_FRAME: u32 = 100;

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MarkerKind {
    /// A player died.
    Kill {
        /// The name of who died.
        victim: String,
        /// The name of who is responsible, `None` for the map.
        killer: Option<String>,
        /// The client number of who died.
        victim_client: u8,
        /// The client number of who is responsible.
        killer_client: Option<u8>,
        /// How, `None` for a way that is not known.
        means: Option<MeansOfDeath>,
    },
    /// A flag was brought home.
    FlagCapture {
        /// The team that scores.
        team: Team,
        /// The client number of who carried the flag, if the recording tells.
        client: Option<u8>,
        /// The name of the carrier.
        name: Option<String>,
    },
    /// The next round of a round based game is announced.
    RoundCountdown {
        /// The number of the round.
        number: u32,
    },
    /// A round started.
    RoundStart {
        /// The number of the round.
        number: u32,
    },
    /// A round was decided.
    RoundEnd {
        /// The number of the round.
        number: u32,
    },
    /// The countdown to the match began.
    MatchCountdown,
    /// The warmup ended and the match began.
    MatchStart,
}

/// A moment worth jumping to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marker {
    /// The time since the begin of the recording.
    pub at: Duration,
    /// What happened then.
    pub kind: MarkerKind,
}

/// A time in which the game was paused, by a timeout or by an admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    /// The time since the begin of the recording it starts at.
    pub from: Duration,
    /// When the game goes on, after the countdown that ends the pause.
    pub to: Duration,
}

/// A recording, ready to give the scene of any time.
#[derive(Debug, Default)]
pub struct Replay {
    pub(crate) meta: BTreeMap<String, String>,
    pub(crate) moments: Vec<Moment>,
    pub(crate) identities: Identities,
    pub(crate) shots: Vec<Fired>,
    pub(crate) blasts: Vec<Timed<Aim>>,
    pub(crate) rails: Vec<Timed<Rail>>,
    pub(crate) markers: Vec<Marker>,
    pub(crate) pauses: Vec<Pause>,
    /// The score and the clock, whenever they changed.
    pub(crate) standings: Vec<Timed<Book>>,
    /// The sound names by their numbers.
    pub(crate) sounds: BTreeMap<u32, String>,
    pub(crate) messages: Vec<Message>,
    pub(crate) occurrences: Vec<Occurrence>,
    pub(crate) ammunition: Ammunition,
}

fn mix(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part
}

fn mix_points(from: [f32; 3], to: [f32; 3], part: f32) -> [f32; 3] {
    core::array::from_fn(|axis| mix(from[axis], to[axis], part))
}

fn running_powerups(sample: &Sample, server_time: i32) -> Vec<ActivePowerup> {
    Powerup::ALL
        .into_iter()
        .zip(sample.powerups)
        .filter_map(|(powerup, ends)| {
            let left = u64::try_from(ends.saturating_sub(server_time)).ok()?;
            (ends > 0 && left > 0).then(|| ActivePowerup {
                powerup,
                left: Duration::from_millis(left),
            })
        })
        .collect()
}

/// Between two angles in degrees, the short way around.
fn mix_angles(from: f32, to: f32, part: f32) -> f32 {
    let turn = (to - from + 180.0).rem_euclid(360.0) - 180.0;
    from + turn * part
}

fn running(since: Since, at: u32) -> Animation {
    Animation {
        number: since.animation,
        running: Duration::from_millis(u64::from(at.saturating_sub(since.from))),
    }
}

/// The change of a position per second.
fn speed(trajectory: &Trajectory, time: i32) -> [f32; 3] {
    const MOMENT: i32 = 10;
    let (now, next) = (
        trajectory.at(time),
        trajectory.at(time.saturating_add(MOMENT)),
    );
    core::array::from_fn(|axis| (next[axis] - now[axis]) * (1000 / MOMENT) as f32)
}

/// What happened shortly before `at`, the latest first, with its age from 0 to 1.
fn recent<T>(list: &[Timed<T>], at: u32) -> impl Iterator<Item = (&T, f32)> {
    let end = list.partition_point(|timed| timed.at <= at);
    list[..end]
        .iter()
        .rev()
        .take_while(move |timed| at - timed.at < SHOT_LASTS)
        .map(move |timed| (&timed.what, (at - timed.at) as f32 / SHOT_LASTS as f32))
}

fn milliseconds(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

impl Replay {
    /// Reads a whole recording. One that is cut off ends where the file ends.
    pub fn read<R: Read>(recording: ArchiveReader<R>) -> Result<Self, ArchiveError> {
        reader::read(recording)
    }

    /// A description of the recording like `map` or `sv_fps`.
    pub fn meta(&self, key: &str) -> Option<&str> {
        self.meta.get(key).map(String::as_str)
    }

    /// The time from the first to the last scene.
    #[must_use]
    pub fn length(&self) -> Duration {
        let last = self.moments.last().map_or(0, |moment| moment.at);
        Duration::from_millis(u64::from(last))
    }

    /// Whether there is nothing to see.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.moments.is_empty()
    }

    /// Kills, starts and ends of rounds and the start of the match, in the order of time.
    #[must_use]
    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    /// The names of the sounds the map and the server can let go on somewhere.
    pub fn sound_names(&self) -> impl Iterator<Item = &str> {
        self.sounds.values().map(String::as_str)
    }

    /// The sounds that go on at `time` after the begin.
    #[must_use]
    pub fn hums(&self, time: Duration) -> Vec<Hum> {
        let at = milliseconds(time);
        let Some(moment) = self.moments.get(self.position(at)) else {
            return Vec::new();
        };
        let passed = at.saturating_sub(moment.at).min(RECENT_FRAME);
        let server_time = moment.server_time.saturating_add(passed.cast_signed());
        let hum = |moving: &Moving, source| Hum {
            entity: moving.entity,
            source,
            position: moving.trajectory.at(server_time),
        };
        let flying = moment.missiles.iter().filter_map(|missile| {
            let weapon = Weapon::from_number(missile.what)?;
            Some(hum(missile, HumSource::Projectile(weapon)))
        });
        let placed = moment.sounding.iter().filter_map(|sounding| {
            let name = self.sounds.get(&sounding.what)?;
            Some(hum(sounding, HumSource::Sound(name.clone())))
        });
        flying.chain(placed).collect()
    }

    /// The pauses of the game, in the order of time.
    #[must_use]
    pub fn pauses(&self) -> &[Pause] {
        &self.pauses
    }

    /// What the server told the players, in the order of time.
    #[must_use]
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// What happened after `from` and up to `until`, in the order of time.
    #[must_use]
    pub fn occurrences(&self, from: Duration, until: Duration) -> &[Occurrence] {
        let first_after = |time| {
            self.occurrences
                .partition_point(|occurrence| occurrence.at <= time)
        };
        let start = first_after(from);
        let end = first_after(until).max(start);
        &self.occurrences[start..end]
    }

    /// The model setting of a client at a time.
    #[must_use]
    pub fn model_of(&self, client: u8, at: Duration) -> Option<&str> {
        self.identity(client, milliseconds(at))
            .map(|identity| &*identity.model)
    }

    /// The model settings and teams of all who take part at some time.
    pub fn models(&self) -> impl Iterator<Item = (&str, Team)> {
        self.identities
            .values()
            .flatten()
            .filter(|identity| identity.team != Team::Spectator)
            .map(|identity| (&*identity.model, identity.team))
    }

    /// The time of the scene that is `steps` scenes away from the one shown at `time`.
    #[must_use]
    pub fn step(&self, time: Duration, steps: isize) -> Duration {
        let Some(last) = self.moments.len().checked_sub(1) else {
            return Duration::ZERO;
        };
        let target = self
            .position(milliseconds(time))
            .saturating_add_signed(steps)
            .min(last);
        Duration::from_millis(u64::from(self.moments[target].at))
    }

    /// The last moment at or before `at`.
    fn position(&self, at: u32) -> usize {
        self.moments
            .partition_point(|moment| moment.at <= at)
            .saturating_sub(1)
    }

    pub(crate) fn identity(&self, client: u8, at: u32) -> Option<&Identity> {
        let known = self.identities.get(&client)?;
        let later = known.partition_point(|identity| identity.from <= at);
        known.get(later.saturating_sub(1))
    }

    /// What is there at `time` after the begin, with movements between the frames filled in.
    #[must_use]
    pub fn scene(&self, time: Duration) -> Scene {
        let at = milliseconds(time);
        let position = self.position(at);
        let Some(moment) = self.moments.get(position) else {
            return Scene::default();
        };
        let next = self
            .moments
            .get(position + 1)
            .filter(|next| next.server_time > moment.server_time);
        let part = next.map_or(0.0, |next| {
            let passed = at.saturating_sub(moment.at) as f32;
            (passed / (next.at - moment.at).max(1) as f32).clamp(0.0, 1.0)
        });
        let server_time = next.map_or(moment.server_time, |next| {
            mix(0.0, (next.server_time - moment.server_time) as f32, part) as i32
                + moment.server_time
        });
        let placed = |moving: &Moving| moving.trajectory.at(server_time);
        Scene {
            players: moment
                .players
                .iter()
                .filter_map(|sample| {
                    let later = next.and_then(|next| {
                        next.players.iter().find(|later| {
                            later.client == sample.client && later.teleport == sample.teleport
                        })
                    });
                    self.player(sample, later, part, (at, server_time))
                })
                .collect(),
            out: moment
                .watching
                .iter()
                .filter_map(|&client| self.spectating(client, at))
                .collect(),
            missiles: moment
                .missiles
                .iter()
                .map(|missile| Missile {
                    weapon: Weapon::from_number(missile.what),
                    position: placed(missile),
                    velocity: speed(&missile.trajectory, server_time),
                })
                .collect(),
            items: moment
                .items
                .iter()
                .map(|&(kind, position)| Item { kind, position })
                .collect(),
            movers: moment
                .movers
                .iter()
                .map(|mover| Mover {
                    model: mover.what,
                    offset: placed(mover),
                })
                .collect(),
            shots: self.shots_before(at),
            blasts: self.blasts_before(at),
            rails: self.rails_before(at),
            at: time,
            recent: self.occurrences(time.saturating_sub(RECENT), time).to_vec(),
            standing: self.standing(at, server_time),
        }
    }

    fn standing(&self, at: u32, server_time: i32) -> Option<Standing> {
        let told = self.standings.partition_point(|timed| timed.at <= at);
        let latest = self.standings[..told].last()?;
        Some(latest.what.at(server_time))
    }

    fn spectating(&self, client: u8, at: u32) -> Option<Spectating> {
        let identity = self.identity(client, at)?;
        (identity.team != Team::Spectator).then(|| Spectating {
            client,
            name: String::from(&*identity.name),
            colored_name: String::from(&*identity.colored_name),
            team: identity.team,
        })
    }

    fn player(
        &self,
        sample: &Sample,
        later: Option<&Sample>,
        part: f32,
        (at, server_time): (u32, i32),
    ) -> Option<Player> {
        let identity = self.identity(sample.client, at);
        let team = identity.map_or(Team::Free, |identity| identity.team);
        if team == Team::Spectator {
            return None;
        }
        let later = later.unwrap_or(sample);
        Some(Player {
            client: sample.client,
            name: identity
                .map(|identity| String::from(&*identity.name))
                .unwrap_or_default(),
            colored_name: identity
                .map(|identity| String::from(&*identity.colored_name))
                .unwrap_or_default(),
            team,
            position: mix_points(sample.position, later.position, part),
            velocity: mix_points(sample.velocity, later.velocity, part),
            pitch: mix_angles(sample.pitch, later.pitch, part),
            yaw: mix_angles(sample.yaw, later.yaw, part),
            eye_height: f32::from(sample.eye_height),
            health: sample.health,
            armor: sample.armor,
            weapon: sample.weapon,
            ammo: sample.ammo,
            full_ammo: sample
                .weapon
                .and_then(|weapon| self.ammunition.full(weapon, &self.meta)),
            alive: sample.alive,
            firing: sample.firing,
            hidden: sample.hidden,
            model: identity
                .map(|identity| String::from(&*identity.model))
                .unwrap_or_default(),
            legs: running(sample.legs, at),
            torso: running(sample.torso, at),
            direction: sample.direction,
            weapon_held_for: Duration::from_millis(u64::from(at.saturating_sub(sample.armed_from))),
            arsenal: self.arsenal(sample),
            powerups: running_powerups(sample, server_time),
        })
    }

    fn arsenal(&self, sample: &Sample) -> Vec<Armament> {
        (0..)
            .zip(sample.ammunition)
            .filter_map(|(number, ammo)| {
                let weapon = Weapon::from_number(number)?;
                let owned = sample.owned & (1_u16 << number) != 0;
                (owned || ammo > 0).then(|| Armament {
                    weapon,
                    owned,
                    ammo,
                    full_ammo: self.ammunition.full(weapon, &self.meta),
                })
            })
            .collect()
    }

    fn blasts_before(&self, at: u32) -> Vec<Blast> {
        recent(&self.blasts, at)
            .map(|(aim, age)| Blast {
                from: aim.from,
                pellets: aim.pellets(),
                age,
            })
            .collect()
    }

    fn rails_before(&self, at: u32) -> Vec<RailTrail> {
        recent(&self.rails, at)
            .map(|(rail, age)| RailTrail {
                from: rail.from,
                to: rail.to,
                age,
            })
            .collect()
    }

    fn shots_before(&self, at: u32) -> Vec<Shot> {
        let end = self.shots.partition_point(|fired| fired.at <= at);
        self.shots[..end]
            .iter()
            .rev()
            .take_while(|fired| at - fired.at < SHOT_LASTS)
            .map(|fired| {
                let [x, y, z] = fired.shot.origin();
                let [pitch, yaw, _] = fired.shot.view_angles();
                let eye_height = self
                    .moments
                    .get(self.position(fired.at))
                    .and_then(|moment| {
                        moment
                            .players
                            .iter()
                            .find(|sample| sample.client == fired.shot.client)
                    })
                    .map_or(0.0, |sample| f32::from(sample.eye_height));
                Shot {
                    client: fired.shot.client,
                    weapon: fired.shot.weapon(),
                    from: [x, y, z + eye_height],
                    pitch,
                    yaw,
                    age: (at - fired.at) as f32 / SHOT_LASTS as f32,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod replay_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::state::ARRAY_LENGTH;

    fn sample(client: u8, x: f32, yaw: f32, teleport: bool) -> Sample {
        Sample {
            client,
            position: [x, 0.0, 0.0],
            velocity: [0.0; 3],
            pitch: 0.0,
            yaw,
            eye_height: 26,
            health: 100,
            armor: 50,
            weapon: Some(Weapon::Railgun),
            ammo: Some(10),
            alive: true,
            firing: false,
            hidden: false,
            legs: Since::default(),
            torso: Since::default(),
            direction: 0,
            teleport,
            armed_from: 0,
            owned: 0,
            ammunition: [0; ARRAY_LENGTH],
            powerups: [0; Powerup::ALL.len()],
        }
    }

    fn moment(at: u32, players: Vec<Sample>) -> Moment {
        Moment {
            at,
            server_time: 5000 + at.cast_signed(),
            players,
            ..Moment::default()
        }
    }

    fn identity(name: &str, team: Team) -> Vec<Identity> {
        vec![Identity {
            from: 0,
            name: name.into(),
            colored_name: name.into(),
            team,
            model: "sarge".into(),
        }]
    }

    fn replay(second: Sample) -> Replay {
        Replay {
            moments: vec![
                moment(
                    0,
                    vec![sample(0, 0.0, 170.0, false), sample(1, 0.0, 0.0, false)],
                ),
                moment(100, vec![second]),
            ],
            identities: Identities::from([
                (0, identity("Alice", Team::Red)),
                (1, identity("Bob", Team::Spectator)),
            ]),
            ..Replay::default()
        }
    }

    #[test]
    fn movements_between_two_frames_are_filled_in() {
        let replay = replay(sample(0, 100.0, -170.0, false));

        let scene = replay.scene(Duration::from_millis(25));

        let [alice] = scene.players.as_slice() else {
            panic!("only those who play are shown: {:?}", scene.players);
        };
        assert_eq!(alice.name, "Alice");
        assert_eq!(alice.eye(), [25.0, 0.0, 26.0]);
        assert_eq!(alice.yaw, 175.0);
    }

    #[test]
    fn a_teleport_is_not_filled_in() {
        let replay = replay(sample(0, 100.0, 0.0, true));

        let scene = replay.scene(Duration::from_millis(50));

        assert_eq!(scene.players[0].position, [0.0; 3]);
    }

    #[rstest]
    #[case::forward(0, 1, 100)]
    #[case::stops_at_the_end(100, 5, 100)]
    #[case::backward(120, -1, 0)]
    #[case::stops_at_the_begin(0, -1, 0)]
    fn single_frames_can_be_stepped_through(
        #[case] from: u64,
        #[case] steps: isize,
        #[case] expected: u64,
    ) {
        let replay = replay(sample(0, 0.0, 0.0, false));

        let time = replay.step(Duration::from_millis(from), steps);

        assert_eq!(time, Duration::from_millis(expected));
    }

    #[test]
    fn those_of_a_team_who_watch_are_named() {
        let mut replay = replay(sample(0, 0.0, 0.0, false));
        replay.moments[0].watching = vec![0, 1, 9];

        let out = replay.scene(Duration::ZERO).out;

        assert_eq!(
            out,
            [Spectating {
                client: 0,
                name: "Alice".into(),
                colored_name: "Alice".into(),
                team: Team::Red,
            }]
        );
    }

    #[test]
    fn owned_weapons_and_running_power_ups_are_named() {
        let mut armed = sample(0, 0.0, 0.0, false);
        armed.owned = (1 << 1) | (1 << 5);
        armed.ammunition[5] = 7;
        armed.ammunition[7] = 3;
        armed.powerups[0] = 12_000;
        armed.powerups[2] = 4000;
        let mut replay = replay(sample(0, 0.0, 0.0, false));
        replay.moments[0].players = vec![armed];

        let alice = replay.scene(Duration::ZERO).players.remove(0);

        let owned: Vec<_> = alice
            .arsenal
            .iter()
            .map(|armament| (armament.weapon, armament.owned, armament.ammo))
            .collect();
        assert_eq!(
            owned,
            [
                (Weapon::Gauntlet, true, 0),
                (Weapon::RocketLauncher, true, 7),
                (Weapon::Railgun, false, 3),
            ]
        );
        assert_eq!(
            alice.powerups,
            [ActivePowerup {
                powerup: Powerup::Quad,
                left: Duration::from_secs(7),
            }]
        );
    }

    #[test]
    fn shots_stay_for_a_moment() {
        let mut replay = replay(sample(0, 0.0, 0.0, false));
        replay.shots.push(Fired {
            at: 0,
            shot: crate::Shot::default(),
        });
        let shots = |at| replay.scene(Duration::from_millis(at)).shots;

        assert_eq!(shots(100).len(), 1);
        assert_eq!(shots(100)[0].from, [0.0, 0.0, 26.0]);
        assert_eq!(shots(u64::from(SHOT_LASTS)), []);
    }

    #[test]
    fn shotgun_blasts_stay_for_a_moment() {
        let mut replay = replay(sample(0, 0.0, 0.0, false));
        replay.blasts.push(Timed {
            at: 0,
            what: Aim::default(),
        });
        let blasts = |at| replay.scene(Duration::from_millis(at)).blasts.len();

        assert_eq!((blasts(100), blasts(u64::from(SHOT_LASTS))), (1, 0));
    }

    #[test]
    fn rockets_and_named_sounds_go_on_while_they_are_there() {
        let mut replay = replay(sample(0, 0.0, 0.0, false));
        let moving = |entity, what| Moving {
            entity,
            what,
            trajectory: crate::EntityState::default().trajectory(),
        };
        let rocket = Weapon::RocketLauncher.number();
        replay.moments[0].missiles.push(moving(70, rocket));
        replay.moments[0].sounding.push(moving(71, 3));
        replay.moments[0].sounding.push(moving(72, 4));
        replay.sounds.insert(3, "sound/world/hum.wav".into());

        let heard: Vec<_> = replay
            .hums(Duration::ZERO)
            .into_iter()
            .map(|hum| (hum.entity, hum.source))
            .collect();

        assert_eq!(
            heard,
            [
                (70, HumSource::Projectile(Weapon::RocketLauncher)),
                (71, HumSource::Sound("sound/world/hum.wav".into())),
            ]
        );
    }

    #[test]
    fn an_empty_recording_shows_nothing() {
        let replay = Replay::default();

        assert!(replay.is_empty());
        assert_eq!(replay.scene(Duration::from_secs(1)), Scene::default());
        assert_eq!(replay.step(Duration::from_secs(1), 1), Duration::ZERO);
    }

    #[test]
    fn a_released_recording_is_read() {
        let recording: &[u8] = include_bytes!("../../testdata/version2.dm_sqx");
        let recording = ArchiveReader::new(recording).expect("a recording");

        let replay = Replay::read(recording).expect("read");

        assert_eq!(replay.meta("map"), Some("campgrounds"));
        assert!(!replay.is_empty());
        for millisecond in 0..=replay.length().as_millis().min(60_000) {
            drop(replay.scene(Duration::from_millis(
                u64::try_from(millisecond).unwrap_or(0),
            )));
        }
    }
}
