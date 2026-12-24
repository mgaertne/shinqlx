//! An invented round of Clan Arena in which much happens, written as a recording for the tests of
//! this crate and of the programs that show recordings.

use alloc::vec::Vec;
use alloc::{format, vec};
use core::time::Duration;

use pretty_assertions::assert_eq;

use super::{Effect, MarkerKind, MessageKind, Replay};
use crate::{
    ArchiveReader, ArchiveWriter, CapturedEntity, EntityState, Event, Frame, PlayerState, Shot,
    Visibility, Weapon, fields,
};

/// The time between two frames in milliseconds.
const STEP: i32 = 100;
const BEGIN: i32 = 1000;
const FRAMES: i32 = 200;
const RED: u8 = 0;
const SECOND_RED: u8 = 1;
const BLUE: u8 = 2;
const SECOND_BLUE: u8 = 3;
const CS_SERVERINFO: u16 = 0;
const CS_WARMUP: u16 = 5;
const CS_SOUNDS: u16 = 273;
const CS_PLAYERS: u16 = 529;
const CS_ROUND_STATUS: u16 = 661;
const CS_ROUND_TIME: u16 = 662;
const EF_DEAD: u32 = 1;
const EF_TELEPORT: u32 = 4;
const EF_FIRING: u32 = 256;
const EVENT_ENTITY: u32 = 13;
/// What the players do one after the other, as event numbers with their details.
const DEEDS: [(u32, u32); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (81, 0),
    (82, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 0),
    (12, 0),
    (13, 0),
    (14, 0),
    (15, 7),
    (16, 29),
    (17, 0),
    (18, 0),
    (20, 0),
    (37, 0),
    (39, 0),
    (40, 0),
    (53, 20),
    (54, 0),
    (57, 0),
    (63, 0),
    (74, 0),
    (15, 2),
    (15, 34),
    (20, 0),
];
const WEAPONS: [Weapon; 14] = [
    Weapon::Gauntlet,
    Weapon::Machinegun,
    Weapon::Shotgun,
    Weapon::GrenadeLauncher,
    Weapon::RocketLauncher,
    Weapon::LightningGun,
    Weapon::Railgun,
    Weapon::Plasmagun,
    Weapon::Bfg,
    Weapon::GrapplingHook,
    Weapon::Nailgun,
    Weapon::ProximityLauncher,
    Weapon::Chaingun,
    Weapon::HeavyMachinegun,
];

/// The frame a player dies in, if the player dies.
fn death(client: u8) -> Option<i32> {
    match client {
        BLUE => Some(100),
        RED => Some(140),
        _ => None,
    }
}

fn floats(fields: &mut [u32], names: [&str; 3], values: [f32; 3], field: fn(&str) -> usize) {
    for (name, value) in names.into_iter().zip(values) {
        fields[field(name)] = value.to_bits();
    }
}

fn player_field_of(name: &str) -> usize {
    fields::player_field(name)
}

fn entity_field_of(name: &str) -> usize {
    fields::entity_field(name)
}

fn player(client: u8, frame: i32) -> PlayerState {
    let mut state = PlayerState::default();
    let weapon = WEAPONS[(frame / 7 + i32::from(client)) as usize % WEAPONS.len()];
    let weapon = if client == RED && (40..60).contains(&frame) {
        Weapon::LightningGun
    } else {
        weapon
    };
    let dead = death(client).is_some_and(|died| frame >= died);
    let x = 64.0 + 96.0 * f32::from(client) + (frame % 20) as f32;
    let mut set = |name: &str, value: u32| state.fields[fields::player_field(name)] = value;
    set("clientNum", u32::from(client));
    set("weapon", weapon.number());
    set("viewheight", 26);
    set("legsAnim", 10 + (frame / 15) as u32 % 12);
    set("torsoAnim", 6 + (frame / 25) as u32 % 4);
    set("movementDir", (frame / 10) as u32 % 8);
    let mut flags = 0;
    if dead {
        flags |= EF_DEAD;
    }
    if client == RED && (40..60).contains(&frame) {
        flags |= EF_FIRING;
    }
    if client == SECOND_RED && frame >= 80 {
        flags |= EF_TELEPORT;
    }
    set("eFlags", flags);
    let sequence = (frame / 3) as u32;
    let (event, detail) = DEEDS[(sequence + u32::from(client) * 7) as usize % DEEDS.len()];
    set("eventSequence", sequence);
    let slot = (sequence.wrapping_sub(1) % 2) as usize;
    set(["events[0]", "events[1]"][slot], event);
    set(["eventParms[0]", "eventParms[1]"][slot], detail);
    if frame % 50 == 20 {
        set("externalEvent", 74 | (((frame / 50) as u32 & 1) << 8));
    }
    floats(
        &mut state.fields,
        ["origin[0]", "origin[1]", "origin[2]"],
        [x, 128.0 + 64.0 * f32::from(client % 2), 24.0],
        player_field_of,
    );
    floats(
        &mut state.fields,
        ["velocity[0]", "velocity[1]", "velocity[2]"],
        [320.0, 0.0, 0.0],
        player_field_of,
    );
    floats(
        &mut state.fields,
        ["viewangles[0]", "viewangles[1]", "viewangles[2]"],
        [5.0, 180.0 * f32::from(client / 2), 0.0],
        player_field_of,
    );
    state.stats[0] = if dead { 0 } else { 100 - (frame / 4) as i16 };
    state.stats[3] = if frame < 60 {
        0b1_1111_1110
    } else {
        0b111_1111_1111_1110
    };
    state.stats[4] = 100 - (frame / 5) as i16;
    state.ammo = core::array::from_fn(|weapon| match weapon {
        1 => -1,
        _ => (weapon as i16 * 10 - (frame / 10) as i16).max(0),
    });
    if client == SECOND_BLUE {
        // Quad Damage and Haste for a while.
        state.powerups[4] = BEGIN + 150 * STEP;
        state.powerups[6] = BEGIN + 120 * STEP;
    }
    state
}

fn entity(number: u16, fields: &[(&str, u32)], position: [f32; 3]) -> CapturedEntity {
    let mut state = EntityState {
        number,
        ..EntityState::default()
    };
    for &(name, value) in fields {
        state.fields[fields::entity_field(name)] = value;
    }
    floats(
        &mut state.fields,
        ["pos.trBase[0]", "pos.trBase[1]", "pos.trBase[2]"],
        position,
        entity_field_of,
    );
    floats(
        &mut state.fields,
        ["origin[0]", "origin[1]", "origin[2]"],
        position,
        entity_field_of,
    );
    CapturedEntity {
        state,
        visibility: Visibility::Everyone,
    }
}

fn missile(number: u16, weapon: Weapon, frame: i32) -> CapturedEntity {
    let mut missile = entity(
        number,
        &[
            ("eType", 3),
            ("weapon", weapon.number()),
            (
                "pos.trType",
                if weapon == Weapon::GrenadeLauncher {
                    5
                } else {
                    2
                },
            ),
            ("pos.trTime", (BEGIN + (frame - frame % 20) * STEP) as u32),
        ],
        [96.0, 96.0 + f32::from(number), 64.0],
    );
    floats(
        &mut missile.state.fields,
        ["pos.trDelta[0]", "pos.trDelta[1]", "pos.trDelta[2]"],
        [200.0, 20.0, 10.0],
        entity_field_of,
    );
    missile
}

/// An event that happens by itself, like a hit or the death of a player.
fn happening(number: u16, event: u32, fields: &[(&str, u32)]) -> CapturedEntity {
    let mut all = vec![("eType", EVENT_ENTITY + event)];
    all.extend_from_slice(fields);
    entity(number, &all, [160.0, 160.0, 40.0])
}

fn entities(frame: i32) -> Vec<CapturedEntity> {
    let mut entities = vec![
        entity(70, &[("eType", 2), ("modelindex", 7)], [32.0, 32.0, 24.0]),
        entity(71, &[("eType", 2), ("modelindex", 29)], [96.0, 32.0, 24.0]),
        entity(72, &[("eType", 4), ("modelindex", 1)], [0.0, 0.0, 8.0]),
    ];
    for (number, weapon) in (80..).zip([
        Weapon::RocketLauncher,
        Weapon::Plasmagun,
        Weapon::GrenadeLauncher,
        Weapon::Bfg,
        Weapon::Nailgun,
        Weapon::ProximityLauncher,
        Weapon::GrapplingHook,
    ]) {
        if frame % 40 < 30 {
            entities.push(missile(number, weapon, frame));
        }
    }
    // Hits of every kind, and sounds of the map and of the server.
    let hits = [41, 42, 43, 45, 46, 47, 48, 49];
    if frame % 4 < 2 {
        let which = (frame / 4) as usize;
        let event = hits[which % hits.len()];
        let weapon = WEAPONS[which % WEAPONS.len()].number();
        let weapon = if which % 5 == 0 { 0 } else { weapon };
        let detail = if matches!(event, 42 | 43) { 1 } else { 0 };
        entities.push(happening(
            200 + (which % 50) as u16,
            event,
            &[("weapon", weapon), ("eventParm", detail)],
        ));
    }
    for (client, killer, means) in [(BLUE, u32::from(RED), 10), (RED, 1022, 22)] {
        if death(client).is_some_and(|died| (died..died + 3).contains(&frame)) {
            entities.push(happening(
                300 + u16::from(client),
                58,
                &[
                    ("otherEntityNum", u32::from(client)),
                    ("otherEntityNum2", killer),
                    ("eventParm", means),
                ],
            ));
        }
    }
    entities
}

fn configstring(index: u16, value: &str) -> Event {
    Event::Configstring {
        index,
        value: value.into(),
    }
}

fn command(recipient: Option<u8>, command: &str) -> Event {
    Event::Command {
        recipient,
        command: command.into(),
    }
}

/// What happens before a frame beside what the frame itself shows.
fn news(frame: i32) -> Vec<Event> {
    let time = |frame: i32| BEGIN + frame * STEP;
    match frame {
        5 => vec![configstring(CS_WARMUP, &format!("\\time\\{}", time(15)))],
        15 => vec![configstring(CS_WARMUP, "\\time\\0")],
        20 => vec![configstring(
            CS_ROUND_STATUS,
            &format!("\\time\\{}\\round\\1", time(30)),
        )],
        30 => vec![configstring(CS_ROUND_STATUS, "\\round\\1")],
        35 => vec![
            command(None, "chat \"00 ^1Crimson^7: hello\""),
            command(Some(RED), "tchat \"01 (^1Ruby^7): to the quad\""),
            command(Some(SECOND_RED), "tchat \"01 (^1Ruby^7): to the quad\""),
            command(Some(RED), "chat \"\u{19}[^4Azure^7\u{19}]: psst\""),
            command(None, "print \"^3Quad Damage soon\n\""),
            command(None, "cp \"^2FIGHT\""),
        ],
        160 => vec![configstring(CS_ROUND_TIME, "-1")],
        170 => vec![configstring(
            CS_ROUND_STATUS,
            &format!("\\time\\{}\\round\\2", time(180)),
        )],
        180 => vec![configstring(CS_ROUND_STATUS, "\\round\\2")],
        _ => Vec::new(),
    }
}

fn shot(frame: i32, client: u8, weapon: Weapon) -> Event {
    Event::Shot(Shot {
        client,
        weapon_number: weapon.number(),
        command_time: BEGIN + frame * STEP,
        origin_bits: [64.0, 128.0, 50.0].map(f32::to_bits),
        view_angle_bits: [0.0, 30.0 * f32::from(client), 0.0].map(f32::to_bits),
    })
}

fn recording() -> Vec<u8> {
    let meta =
        [("map", "campgrounds"), ("sv_fps", "10")].map(|(key, value)| (key.into(), value.into()));
    let player = |name: &str, team: u8, model: &str| {
        format!("n\\{name}\\t\\{team}\\model\\{model}").into_bytes()
    };
    let configstrings = [
        (
            CS_SERVERINFO,
            b"\\g_gametype\\4\\sv_hostname\\crimson-arena".to_vec(),
        ),
        (CS_WARMUP, b"\\time\\-1".to_vec()),
        (CS_SOUNDS + 1, b"sound/world/bell.wav".to_vec()),
        (CS_PLAYERS, player("^1Crimson", 1, "sarge/red")),
        (CS_PLAYERS + 1, player("^1Ruby", 1, "visor")),
        (CS_PLAYERS + 2, player("^4Azure", 2, "visor/blue")),
        (CS_PLAYERS + 3, player("^4Cobalt", 2, "sarge")),
    ];
    let mut writer =
        ArchiveWriter::start(Vec::new(), &meta, &configstrings).expect("a recording begins");
    for frame in 0..FRAMES {
        let mut events = news(frame);
        if frame % 6 == 0 {
            events.push(shot(frame, RED, Weapon::Railgun));
            events.push(shot(frame, SECOND_RED, Weapon::Machinegun));
            events.push(shot(frame, BLUE, Weapon::Shotgun));
        }
        let players = [RED, SECOND_RED, BLUE, SECOND_BLUE]
            .into_iter()
            .map(|client| {
                // The first of blue watches a teammate while out of the round.
                let followed = if client == BLUE && (110..170).contains(&frame) {
                    SECOND_BLUE
                } else {
                    client
                };
                (client, self::player(followed, frame))
            })
            .collect::<Vec<_>>();
        let events = events.into_iter().chain([Event::Frame(Frame {
            server_time: BEGIN + frame * STEP,
            entities: entities(frame),
            players,
        })]);
        for event in events {
            writer.event(&event).expect("written");
        }
    }
    let (_, recording) = writer.finish().expect("finished");
    recording
}

fn read(recording: &[u8]) -> Replay {
    Replay::read(ArchiveReader::new(recording).expect("a recording")).expect("read")
}

#[test]
#[ignore = "writes testdata/arena.dm_sqx"]
fn write_the_arena_recording() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/arena.dm_sqx");
    std::fs::write(file, recording()).expect("written");
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes minutes under Miri: plays a recording of 200 frames"
)]
fn a_replay_tells_what_happens_in_the_arena() {
    let replay = read(&recording());

    let kinds: Vec<_> = replay.markers().iter().map(|marker| &marker.kind).collect();
    assert!(kinds.contains(&&MarkerKind::MatchCountdown), "{kinds:?}");
    assert!(kinds.contains(&&MarkerKind::MatchStart), "{kinds:?}");
    assert!(
        kinds.contains(&&MarkerKind::RoundStart { number: 2 }),
        "{kinds:?}"
    );
    let kills: Vec<_> = kinds
        .iter()
        .filter_map(|kind| match kind {
            MarkerKind::Kill {
                victim_client,
                killer_client,
                ..
            } => Some((*victim_client, *killer_client)),
            _ => None,
        })
        .collect();
    assert_eq!(kills, [(BLUE, Some(RED)), (RED, None)]);
    let messages: Vec<_> = replay
        .messages()
        .iter()
        .map(|message| message.kind)
        .collect();
    assert_eq!(
        messages,
        [
            MessageKind::Chat,
            MessageKind::TeamChat,
            MessageKind::Tell,
            MessageKind::Console,
            MessageKind::Center
        ]
    );
    let effects = replay.occurrences(Duration::ZERO, Duration::MAX);
    for expected in [
        Effect::Fire(Weapon::LightningGun),
        Effect::Sound("sound/world/bell.wav".into()),
        Effect::Gib,
        Effect::Taunt,
    ] {
        assert!(
            effects.iter().any(|one| one.effect == expected),
            "{expected:?}"
        );
    }
}

#[test]
#[cfg_attr(
    miri,
    ignore = "takes minutes under Miri: plays a recording of 200 frames"
)]
fn scenes_of_the_arena_hold_everything_there_is_to_see() {
    let replay = read(&recording());

    let early = replay.scene(Duration::from_millis(4250));
    let late = replay.scene(Duration::from_millis(11_550));

    assert_eq!(early.players.len(), 4);
    assert!(early.players.iter().all(|player| player.alive));
    assert_eq!(early.missiles.len(), 7);
    assert_eq!(early.items.len(), 2);
    assert_eq!(early.movers.len(), 1);
    assert!(!early.shots.is_empty());
    assert!(
        early
            .players
            .iter()
            .any(|player| !player.powerups.is_empty())
    );
    assert!(early.players[0].firing);
    let out: Vec<_> = late.out.iter().map(|one| one.client).collect();
    assert_eq!(out, [BLUE]);
}

#[test]
#[cfg_attr(miri, ignore = "reads a file")]
fn the_arena_recording_of_the_test_data_can_be_read() {
    let file = include_bytes!("../../testdata/arena.dm_sqx");

    assert_eq!(read(file).markers(), read(&recording()).markers());
}
