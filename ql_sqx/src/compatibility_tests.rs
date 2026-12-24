//! Recordings of every released version of the format have to be read as before. The files in `testdata` are never
//! rewritten: a new version of the format gets files of its own.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;

use super::actions::{Damage, Input, Shot};
use super::archive::{ArchiveReader, ArchiveWriter, FORMAT_VERSION, Record};
use super::capture::{CapturedEntity, Frame, Visibility};
use super::fields::{self, ENTITY_FIELDS, Field, FieldKind, PLAYER_FIELDS};
use super::prediction;
use super::state::{self, EntityState, PlayerState};
use super::writer::Event;

const FIRST_RELEASED_VERSION: u16 = 2;

#[test]
#[cfg_attr(miri, ignore = "reads files, which Miri's isolation forbids")]
fn recordings_of_every_released_version_are_read_as_before() {
    for version in FIRST_RELEASED_VERSION..=FORMAT_VERSION {
        let recording = test_file(version);
        let data = fs::read(&recording).expect("a recording for every version");
        let expected = fs::read_to_string(recording.with_extension("txt")).expect("its content");

        assert_eq!(
            rendered(&data).lines().collect::<Vec<_>>(),
            expected.lines().collect::<Vec<_>>(),
            "version {version}"
        );
    }
}

#[test]
#[ignore = "writes the test files of a new version of the format"]
fn write_the_test_files_of_the_current_version() {
    let recording = test_file(FORMAT_VERSION);
    assert!(!recording.exists(), "test files are never rewritten");
    let data = sample_recording();

    fs::write(&recording, &data).expect("written");
    fs::write(recording.with_extension("txt"), rendered(&data)).expect("written");
}

fn test_file(version: u16) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(format!("version{version}.dm_sqx"))
}

/// Names every value, so that a change of the field tables shows as well.
fn rendered(data: &[u8]) -> String {
    let mut reader = ArchiveReader::new(data).expect("a recording");
    let mut text = String::new();
    while let Some(record) = reader.next_record().expect("readable") {
        match record {
            Record::Event(Event::Frame(frame)) => render_frame(&mut text, &frame),
            other => writeln!(text, "{other:?}").expect("written"),
        }
    }
    assert!(!reader.truncated());
    text
}

fn render_frame(text: &mut String, frame: &Frame) {
    writeln!(text, "frame {}", frame.server_time).expect("written");
    for (client, player) in &frame.players {
        writeln!(text, " player {client}").expect("written");
        render_fields(text, &PLAYER_FIELDS, &player.fields);
        writeln!(text, "  stats {:?}", player.stats).expect("written");
        writeln!(text, "  persistant {:?}", player.persistant).expect("written");
        writeln!(text, "  ammo {:?}", player.ammo).expect("written");
        writeln!(text, "  powerups {:?}", player.powerups).expect("written");
    }
    for entity in &frame.entities {
        writeln!(
            text,
            " entity {} {:?}",
            entity.state.number, entity.visibility
        )
        .expect("written");
        render_fields(text, &ENTITY_FIELDS, &entity.state.fields);
    }
}

fn render_fields(text: &mut String, table: &[Field], values: &[u32]) {
    for (field, value) in table.iter().zip(values).filter(|(_, value)| **value != 0) {
        writeln!(text, "  {} {value}", field.name).expect("written");
    }
}

fn scrambled(seed: u32) -> u32 {
    seed.wrapping_mul(0x9E37_79B9).rotate_left(13) ^ 0x5BD1_E995
}

fn value(kind: FieldKind, seed: u32) -> u32 {
    let raw = scrambled(seed);
    match kind {
        FieldKind::Float => match seed % 3 {
            0 => state::float_bits(((raw % 8192) as f32) - 4096.0),
            1 => state::float_bits((raw % 100_000) as f32 / 8.0 + 0.125),
            _ => state::float_bits(f32::from((raw % 1000) as i16) * (360.0 / 65536.0)),
        },
        FieldKind::Unsigned(width) => raw & (u32::MAX >> (32 - u32::from(width))),
        FieldKind::Signed(width) => {
            let unused = 32 - u32::from(width);
            ((raw << unused).cast_signed() >> unused).cast_unsigned()
        }
    }
}

fn player(seed: u32, command_time: i32) -> PlayerState {
    let short = |index: usize| scrambled(seed + index as u32) as i16;
    let mut player = PlayerState {
        fields: core::array::from_fn(|index| value(PLAYER_FIELDS[index].kind, seed + index as u32)),
        stats: core::array::from_fn(short),
        persistant: core::array::from_fn(|index| short(index + 20)),
        ammo: core::array::from_fn(|index| short(index + 40)),
        powerups: core::array::from_fn(|index| scrambled(seed + index as u32 + 60).cast_signed()),
    };
    player.fields[fields::player_field("commandTime")] = command_time.cast_unsigned();
    player
}

fn entity(number: u16, seed: u32, visibility: Visibility) -> CapturedEntity {
    let state = EntityState {
        number,
        fields: core::array::from_fn(|index| value(ENTITY_FIELDS[index].kind, seed + index as u32)),
    };
    CapturedEntity { state, visibility }
}

/// The entity of a player as the game derives it, with one field that differs.
fn player_entity(client: u8, player: &PlayerState, event: u32) -> CapturedEntity {
    let mut state = prediction::predicted_entity(
        EntityState {
            number: client.into(),
            ..EntityState::default()
        },
        player,
    );
    state.fields[10] = event;
    CapturedEntity {
        state,
        visibility: Visibility::Everyone,
    }
}

fn frame(server_time: i32, seed: u32) -> Event {
    let first = player(seed, server_time - 8);
    let second = player(seed + 1000, server_time - 5000);
    Event::Frame(Frame {
        server_time,
        entities: [
            player_entity(0, &first, 1),
            player_entity(1, &second, 2),
            entity(70, seed + 2000, Visibility::Only(1)),
            entity(900, 3000, Visibility::AllBut(0)),
        ]
        .into(),
        players: [(0, first), (1, second)].into(),
    })
}

fn sample_events() -> Vec<Event> {
    let command = |recipient| Event::Command {
        recipient,
        command: b"chat \"hello\"".to_vec(),
    };
    let input = |server_time, yaw| Input {
        client: 1,
        server_time,
        angles: [-100, yaw, 3],
        buttons: 1,
        weapon: 7,
        weapon_primary: 5,
        fov: 100,
        forward: 127,
        right: -127,
        up: 20,
    };
    [
        frame(1_000, 1),
        command(Some(0)),
        command(Some(1)),
        command(None),
        Event::Configstring {
            index: 529,
            value: b"n\\Someone".to_vec(),
        },
        Event::Inputs([input(1_000, 100), input(1_008, -200), input(60_000, -200)].into()),
        frame(1_025, 2),
        Event::Inputs([input(60_008, 40_000)].into()),
        Event::Shot(Shot {
            client: 1,
            weapon_number: 7,
            command_time: 1_020,
            origin_bits: [1.5f32.to_bits(), 0, (-8.0f32).to_bits()],
            view_angle_bits: [0, 90.0f32.to_bits(), 0],
        }),
        Event::Damage(Damage {
            target: 0,
            attacker: Some(1),
            amount: 80,
            flags: 2,
            means_number: 10,
            health_lost: 27,
            armor_lost: 53,
            fatal: true,
        }),
        Event::Stats {
            message: r#"{"DATA":{},"TYPE":"ROUND_OVER"}"#.to_string(),
        },
        Event::PlayerLeft { client: 0 },
        frame(1_050, 2),
        frame(20_000, 3),
        Event::End {
            reason: "the map ended".to_string(),
        },
    ]
    .into()
}

fn sample_recording() -> Vec<u8> {
    let meta = [("map".to_string(), "campgrounds".to_string())];
    let mut writer =
        ArchiveWriter::start(Vec::new(), &meta, &[(0, b"\\sv_fps\\40".to_vec())]).expect("started");
    for event in sample_events() {
        writer.event(&event).expect("written");
    }
    writer.finish().expect("finished").1
}
