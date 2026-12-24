//! What the detectors need to know about the game while a recording is read.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::time::Duration;

use super::Scope;
use crate::players::Presence;
use crate::writer::Event;
use crate::{Frame, Happening, PlayerState, Record, Stay, Team, Timeline, Warmup, fields};

/// Frames kept to look back at where players were.
const FRAMES_KEPT: usize = 16;

/// Where a player was and whether alive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Body {
    pub(super) origin: [f32; 3],
    pub(super) view_height: f32,
    /// The offsets of pitch and yaw the game adds to the commands, in steps of 360/65536 degrees.
    pub(super) delta_angles: [i32; 2],
    pub(super) alive: bool,
}

impl Body {
    fn of(state: &PlayerState) -> Self {
        const PITCH: usize = fields::player_field("delta_angles[0]");
        const YAW: usize = fields::player_field("delta_angles[1]");
        const MOVEMENT: usize = fields::player_field("pm_type");
        const NORMAL_MOVEMENT: u32 = 0;
        Self {
            origin: state.origin(),
            view_height: state.view_height() as f32,
            delta_angles: [
                state.fields[PITCH].cast_signed(),
                state.fields[YAW].cast_signed(),
            ],
            alive: state.health() > 0 && state.fields[MOVEMENT] == NORMAL_MOVEMENT,
        }
    }
}

#[derive(Debug)]
struct Snapshot {
    server_time: i32,
    bodies: BTreeMap<u8, Body>,
}

/// Follows a recording record by record.
#[derive(Debug)]
pub(super) struct Game {
    scope: Scope,
    timeline: Timeline,
    configstrings: BTreeMap<u16, Vec<u8>>,
    presence: Presence,
    stays: Vec<Stay>,
    current: BTreeMap<u8, usize>,
    begin: Option<i32>,
    server_time: i32,
    match_runs: bool,
    rounds: bool,
    round_runs: bool,
    teams: BTreeMap<u8, Team>,
    snapshots: VecDeque<Snapshot>,
}

impl Game {
    pub(super) fn new(scope: Scope) -> Self {
        Self {
            scope,
            timeline: Timeline::default(),
            configstrings: BTreeMap::new(),
            presence: Presence::default(),
            stays: Vec::new(),
            current: BTreeMap::new(),
            begin: None,
            server_time: 0,
            match_runs: false,
            rounds: false,
            round_runs: false,
            teams: BTreeMap::new(),
            snapshots: VecDeque::new(),
        }
    }

    pub(super) fn record(&mut self, record: &Record) {
        for event in self.timeline.record(record) {
            self.happened(event.happening);
        }
        match record {
            Record::Start { configstrings, .. } => {
                self.configstrings = configstrings.iter().cloned().collect();
            }
            Record::Event(Event::Configstring { index, value }) => {
                self.configstrings.insert(*index, value.clone());
            }
            Record::Event(Event::Frame(frame)) => self.frame(frame),
            Record::Event(Event::PlayerLeft { client }) => {
                self.presence.leave(*client);
                self.current.remove(client);
            }
            Record::Event(_) => {}
        }
    }

    fn happened(&mut self, happening: Happening) {
        match happening {
            Happening::Warmup(warmup) => self.match_runs = warmup == Warmup::Over,
            Happening::RoundStart { .. } => {
                self.rounds = true;
                self.round_runs = true;
            }
            Happening::RoundCountdown { .. } | Happening::RoundEnd { .. } => {
                self.rounds = true;
                self.round_runs = false;
            }
            Happening::Team {
                client,
                team: Some(team),
            } => {
                self.teams.insert(client, team);
            }
            Happening::Team { client, team: None } => {
                self.teams.remove(&client);
            }
            _ => {}
        }
    }

    fn frame(&mut self, frame: &Frame) {
        self.begin.get_or_insert(frame.server_time);
        self.server_time = frame.server_time;
        for (client, _) in &frame.players {
            if let Some(stay) = self.presence.arrive(*client, &self.configstrings) {
                self.current.insert(*client, self.stays.len());
                self.stays.push(stay);
            }
        }
        self.snapshots.push_back(Snapshot {
            server_time: frame.server_time,
            bodies: frame
                .players
                .iter()
                .map(|(client, state)| (*client, Body::of(state)))
                .collect(),
        });
        if self.snapshots.len() > FRAMES_KEPT {
            self.snapshots.pop_front();
        }
    }

    /// Whether the client is a player, not a bot: the game tells no SteamID of bots.
    pub(super) fn is_human(&self, client: u8) -> bool {
        self.stay_of(client)
            .and_then(|index| self.stay(index))
            .is_some_and(|stay| stay.steam_id.is_some())
    }

    /// The stay a client number belongs to now.
    pub(super) fn stay_of(&self, client: u8) -> Option<usize> {
        self.current.get(&client).copied()
    }

    pub(super) fn stay(&self, index: usize) -> Option<&Stay> {
        self.stays.get(index)
    }

    /// The server time of the last frame.
    pub(super) fn server_time(&self) -> i32 {
        self.server_time
    }

    /// The time since the first frame.
    pub(super) fn since_begin(&self, server_time: i32) -> Duration {
        let begin = self.begin.unwrap_or(server_time);
        u64::try_from(server_time.saturating_sub(begin))
            .map_or(Duration::ZERO, Duration::from_millis)
    }

    /// Whether this part of the recording is looked at: the scope covers it and a round runs, if
    /// the match has rounds.
    pub(super) fn counts(&self) -> bool {
        if self.match_runs {
            !self.rounds || self.round_runs
        } else {
            self.scope == Scope::MatchAndWarmup
        }
    }

    pub(super) fn team(&self, client: u8) -> Option<Team> {
        self.teams.get(&client).copied()
    }

    /// Whether the client plays now: the part counts, the client is in a team and alive.
    pub(super) fn plays(&self, client: u8) -> bool {
        self.counts()
            && matches!(self.team(client), Some(Team::Free | Team::Red | Team::Blue))
            && self
                .snapshots
                .back()
                .and_then(|snapshot| snapshot.bodies.get(&client))
                .is_some_and(|body| body.alive)
    }

    /// Where a client was at a server time, between the frames around it; `None` past the last
    /// frame or for one not in both frames.
    pub(super) fn body_at(&self, client: u8, server_time: i32) -> Option<Body> {
        let after = self
            .snapshots
            .iter()
            .position(|snapshot| snapshot.server_time >= server_time)?;
        let later = *self.snapshots[after].bodies.get(&client)?;
        let Some(before) = after.checked_sub(1).map(|index| &self.snapshots[index]) else {
            return Some(later);
        };
        let earlier = before.bodies.get(&client)?;
        let span = self.snapshots[after].server_time - before.server_time;
        let part = if span > 0 {
            (server_time - before.server_time) as f32 / span as f32
        } else {
            1.0
        };
        Some(Body {
            origin: core::array::from_fn(|axis| {
                earlier.origin[axis] + (later.origin[axis] - earlier.origin[axis]) * part
            }),
            alive: earlier.alive && later.alive,
            ..later
        })
    }
}
