//! Made-up recordings for the tests of the detectors.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Finding, FindingKind, Scope, Thresholds, find};
use crate::{
    ArchiveReader, ArchiveWriter, Damage, Event, Frame, Input, MeansOfDeath, PlayerState, Shot,
    Weapon, fields, float_bits,
};

const FRAME_TIME: i32 = 25;
const COMMAND_TIME: i32 = 8;
const WARMUP: u16 = 5;
const FIRST_PLAYER: u16 = 529;

#[derive(Debug, Clone)]
enum Item {
    Input(Input),
    Shot(Shot),
    Damage(Damage),
}

/// A match with players who stand still unless told otherwise.
#[derive(Debug, Clone)]
pub(super) struct Script {
    teams: Vec<(u8, u8)>,
    warmup: bool,
    places: BTreeMap<u8, [f32; 3]>,
    deaths: BTreeMap<u8, i32>,
    items: Vec<(i32, Item)>,
    last_inputs: BTreeMap<u8, Input>,
    fires: Vec<(u8, i32, i32, f32)>,
    bots: Vec<u8>,
    now: i32,
}

impl Script {
    /// Players as client number and team number.
    pub(super) fn match_with(teams: &[(u8, u8)]) -> Self {
        Self {
            teams: teams.to_vec(),
            warmup: false,
            places: BTreeMap::new(),
            deaths: BTreeMap::new(),
            items: Vec::new(),
            last_inputs: BTreeMap::new(),
            fires: Vec::new(),
            bots: Vec::new(),
            now: 0,
        }
    }

    pub(super) fn warmup(&mut self) {
        self.warmup = true;
    }

    pub(super) fn place(&mut self, client: u8, origin: [f32; 3]) {
        self.places.insert(client, origin);
    }

    /// The client fires a hitscan weapon with the view at a yaw, from one time up to another.
    pub(super) fn fire(&mut self, client: u8, from: i32, to: i32, yaw: f32) {
        self.fires.push((client, from, to, yaw));
    }

    /// The game tells no SteamID of the client.
    pub(super) fn bot(&mut self, client: u8) {
        self.bots.push(client);
    }

    pub(super) fn kill(&mut self, client: u8, time: i32) {
        self.deaths.insert(client, time);
    }

    /// A command at a time, changed from the one before.
    pub(super) fn input(&mut self, client: u8, time: i32, change: impl FnOnce(&mut Input)) {
        let mut input = self.last_inputs.get(&client).copied().unwrap_or(Input {
            client,
            ..Input::default()
        });
        input.server_time = time;
        change(&mut input);
        self.push(time, Item::Input(input));
        self.last_inputs.insert(client, input);
    }

    /// Commands every few milliseconds from one time up to another.
    pub(super) fn play(
        &mut self,
        client: u8,
        from: i32,
        to: i32,
        command: impl Fn(i32, Input) -> Input,
    ) {
        for time in (from..=to).step_by(COMMAND_TIME as usize) {
            let before = self.last_inputs.get(&client).copied().unwrap_or(Input {
                client,
                ..Input::default()
            });
            let input = command(
                time,
                Input {
                    server_time: time,
                    ..before
                },
            );
            self.push(time, Item::Input(input));
            self.last_inputs.insert(client, input);
        }
    }

    pub(super) fn damage(&mut self, attacker: u8, target: u8, means: MeansOfDeath, amount: i32) {
        let time = self.now + 1;
        self.push(time, Item::Damage(damage(attacker, target, means, amount)));
    }

    pub(super) fn rail_hit(&mut self, attacker: u8, target: u8, time: i32) {
        self.push(
            time,
            Item::Shot(Shot {
                client: attacker,
                weapon_number: Weapon::Railgun.number(),
                command_time: time,
                ..Shot::default()
            }),
        );
        self.push(
            time,
            Item::Damage(damage(attacker, target, MeansOfDeath::Railgun, 80)),
        );
    }

    pub(super) fn frames_until(&mut self, time: i32) {
        self.now = self.now.max(time);
    }

    /// Adds what happens in another script, later by an offset.
    pub(super) fn extend(&mut self, other: Self, offset: i32) {
        for (time, item) in other.items {
            let item = match item {
                Item::Input(input) => Item::Input(Input {
                    server_time: input.server_time + offset,
                    ..input
                }),
                Item::Shot(shot) => Item::Shot(Shot {
                    command_time: shot.command_time + offset,
                    ..shot
                }),
                Item::Damage(damage) => Item::Damage(damage),
            };
            self.push(time + offset, item);
        }
        self.now = self.now.max(other.now + offset);
    }

    fn push(&mut self, time: i32, item: Item) {
        self.now = self.now.max(time);
        self.items.push((time, item));
    }

    fn player(&self, client: u8, time: i32) -> PlayerState {
        let mut state = PlayerState::default();
        let origin = self.places.get(&client).copied().unwrap_or_default();
        for (name, value) in ["origin[0]", "origin[1]", "origin[2]"]
            .into_iter()
            .zip(origin)
        {
            state.fields[fields::player_field(name)] = float_bits(value);
        }
        let dead = self.deaths.get(&client).is_some_and(|&death| time >= death);
        state.stats[0] = if dead { 0 } else { 100 };
        if let Some(&(_, _, _, yaw)) = self
            .fires
            .iter()
            .find(|&&(who, from, to, _)| who == client && (from..to).contains(&time))
        {
            state.fields[fields::player_field("weapon")] = Weapon::LightningGun.number();
            state.fields[fields::player_field("eFlags")] = 0x100;
            state.fields[fields::player_field("viewangles[1]")] = float_bits(yaw);
        }
        state
    }

    fn configstrings(&self) -> Vec<(u16, Vec<u8>)> {
        let warmup = if self.warmup {
            "\\time\\-1"
        } else {
            "\\time\\0"
        };
        let mut configstrings = Vec::from([(WARMUP, warmup.as_bytes().to_vec())]);
        configstrings.extend(self.teams.iter().map(|&(client, team)| {
            let steam = if self.bots.contains(&client) {
                String::new()
            } else {
                format!("\\st\\7656119800000000{client}")
            };
            (
                FIRST_PLAYER + u16::from(client),
                format!("n\\Player{client}\\t\\{team}{steam}").into_bytes(),
            )
        }));
        configstrings
    }

    fn recording(&self) -> Vec<u8> {
        let mut writer =
            ArchiveWriter::start(Vec::new(), &[], &self.configstrings()).expect("started");
        let mut items = self.items.clone();
        items.sort_by_key(|(time, _)| *time);
        let mut items = items.into_iter().peekable();
        let end = self.now + FRAME_TIME;
        for frame_time in (0..=end).step_by(FRAME_TIME as usize) {
            let mut inputs = Vec::new();
            while let Some((_, item)) = items.next_if(|(time, _)| *time <= frame_time) {
                match item {
                    Item::Input(input) => inputs.push(input),
                    Item::Shot(shot) => {
                        flush(&mut writer, &mut inputs);
                        writer.event(&Event::Shot(shot)).expect("written");
                    }
                    Item::Damage(damage) => {
                        flush(&mut writer, &mut inputs);
                        writer.event(&Event::Damage(damage)).expect("written");
                    }
                }
            }
            flush(&mut writer, &mut inputs);
            let players = self
                .teams
                .iter()
                .map(|&(client, _)| (client, self.player(client, frame_time)))
                .collect();
            writer
                .event(&Event::Frame(Frame {
                    server_time: frame_time,
                    entities: Vec::new(),
                    players,
                }))
                .expect("written");
        }
        writer.finish().expect("finished").1
    }
}

fn flush(writer: &mut ArchiveWriter<Vec<u8>>, inputs: &mut Vec<Input>) {
    if !inputs.is_empty() {
        writer
            .event(&Event::Inputs(core::mem::take(inputs)))
            .expect("written");
    }
}

fn damage(attacker: u8, target: u8, means: MeansOfDeath, amount: i32) -> Damage {
    Damage {
        target,
        attacker: Some(u16::from(attacker)),
        amount,
        means_number: means.number(),
        health_lost: amount,
        ..Damage::default()
    }
}

pub(super) fn find_in(script: &Script, scope: Scope) -> Vec<Finding> {
    let recording = script.recording();
    find(
        ArchiveReader::new(recording.as_slice()).expect("a recording"),
        &Thresholds::default(),
        scope,
    )
    .expect("readable")
}

pub(super) fn kinds(findings: &[Finding]) -> Vec<FindingKind> {
    findings.iter().map(|finding| finding.kind).collect()
}
