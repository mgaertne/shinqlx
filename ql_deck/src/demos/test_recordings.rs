//! Invented recordings for the tests.

use alloc::format;
use alloc::vec::Vec;
use std::fs;
use std::path::Path;

use ql_sqx::{ArchiveWriter, Event, Frame, PlayerState};

const PLAYER_CONFIGSTRINGS: u16 = 529;
const FIRST_STEAM_ID: u16 = 100;

/// A recording in which the players have the client numbers and SteamIDs from 0 and 100 on.
pub(crate) fn write_recording(path: &Path, names: &[&str]) {
    let configstrings: Vec<_> = (0u8..)
        .zip(names)
        .map(|(client, name)| {
            let steam_id = FIRST_STEAM_ID + u16::from(client);
            (
                PLAYER_CONFIGSTRINGS + u16::from(client),
                format!("n\\{name}\\st\\{steam_id}").into_bytes(),
            )
        })
        .collect();
    let mut writer = ArchiveWriter::start(Vec::new(), &[], &configstrings).expect("started");
    for server_time in [1_000, 1_025] {
        let frame = Frame {
            server_time,
            entities: Vec::new(),
            players: (0u8..)
                .zip(names)
                .map(|(client, _)| (client, PlayerState::default()))
                .collect(),
        };
        writer.event(&Event::Frame(frame)).expect("written");
    }
    fs::write(path, writer.finish().expect("finished").1).expect("stored");
}
