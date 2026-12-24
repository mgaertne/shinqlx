//! Turns a recording of a source into demos of chosen players.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use std::path::PathBuf;
use std::{fs, io};

use derive_more::Display;
use ql_sqx::sidecar::PlayerEntry;
use ql_sqx::{DemoFileError, DemoFiles, PrivateMessages, Stay};

use super::source::{RecordingSource, SourceError};

/// Whose demos to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Everyone in the recording, also those its description misses.
    Everyone,
    /// These of the players the description lists.
    Players {
        /// The chosen ones.
        chosen: Vec<PlayerEntry>,
        /// All the description lists.
        listed: Vec<PlayerEntry>,
    },
}

impl Choice {
    fn includes(&self, stay: &Stay) -> bool {
        match self {
            Self::Everyone => true,
            Self::Players { chosen, listed } => {
                chosen.iter().any(|player| is_stay_of(stay, player, listed))
            }
        }
    }
}

/// Bots have no SteamID in a recording, so only the name tells apart those that shared a client number.
fn is_stay_of(stay: &Stay, player: &PlayerEntry, listed: &[PlayerEntry]) -> bool {
    stay.client == player.client_id
        && match stay.steam_id {
            Some(steam_id) => steam_id == player.steam_id,
            None => {
                let sharing = listed.iter().filter(|other| other.client_id == stay.client);
                sharing.count() == 1 || stay.name == Some(ql_sqx::without_colors(&player.name))
            }
        }
}

/// What to convert and where to put it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    /// The name of the recording in its source.
    pub recording: String,
    /// Whose demos to write.
    pub choice: Choice,
    /// Whether team chat and tells stay in the demos.
    pub private_messages: PrivateMessages,
    /// The begin and end of the part the demos show, `None` for the whole recording.
    pub section: Option<(Duration, Duration)>,
    /// The folder for the demos.
    pub directory: PathBuf,
}

/// Why a recording could not be converted.
#[derive(Debug, Display)]
pub enum ConversionError {
    /// The source cannot give the recording.
    #[display("{_0}")]
    Source(SourceError),
    /// The folder for the demos cannot be created.
    #[display("cannot create {}: {_1}", _0.display())]
    Directory(PathBuf, io::Error),
    /// The demos cannot be written.
    #[display("{_0}")]
    Demos(DemoFileError),
    /// The recording or its section holds none of the chosen players.
    #[display("none of the chosen players is there to export")]
    NoPlayer,
}

impl core::error::Error for ConversionError {}

/// Writes the demos; files that exist already are kept.
pub fn convert(
    source: &dyn RecordingSource,
    conversion: &Conversion,
) -> Result<DemoFiles, ConversionError> {
    let recording = source
        .fetch(&conversion.recording)
        .map_err(ConversionError::Source)?;
    fs::create_dir_all(&conversion.directory)
        .map_err(|error| ConversionError::Directory(conversion.directory.clone(), error))?;
    let (directory, private_messages) = (&conversion.directory, conversion.private_messages);
    let select = |stay: &Stay| conversion.choice.includes(stay);
    let demos = match conversion.section {
        None => ql_sqx::write_demo_files(&recording, directory, private_messages, select),
        Some((from, to)) => ql_sqx::write_demo_files_between(
            &recording,
            directory,
            private_messages,
            from..=to,
            select,
        ),
    }
    .map_err(ConversionError::Demos)?;
    if demos.written.is_empty() && demos.kept.is_empty() {
        return Err(ConversionError::NoPlayer);
    }
    Ok(demos)
}

/// A line for every demo that was written or left alone.
pub(crate) fn report(demos: &DemoFiles) -> Vec<String> {
    let written = demos
        .written
        .iter()
        .map(|demo| format!("Saved {}", demo.path.display()));
    let kept = demos
        .kept
        .iter()
        .map(|path| format!("Exists already, kept: {}", path.display()));
    written.chain(kept).collect()
}

#[cfg(test)]
mod conversion_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::demos::source::LocalFolder;
    use crate::demos::test_recordings;

    fn player(steam_id: u64, name: &str, client_id: u8) -> PlayerEntry {
        PlayerEntry {
            steam_id,
            name: name.into(),
            client_id,
        }
    }

    fn stay(client: u8, name: &str, steam_id: Option<u64>) -> Stay {
        Stay {
            client,
            number: 1,
            name: Some(name.into()),
            steam_id,
        }
    }

    #[rstest]
    #[case::same_human(stay(0, "Old name", Some(7)), true)]
    #[case::other_human_in_the_slot(stay(0, "Red", Some(8)), false)]
    #[case::other_slot(stay(1, "Red", Some(7)), false)]
    #[case::the_bot_of_that_name(stay(0, "Red", None), true)]
    #[case::another_bot_of_the_slot(stay(0, "Blue", None), false)]
    fn a_stay_belongs_to_a_listed_player(#[case] stay: Stay, #[case] belongs: bool) {
        let red = player(7, "^1Red", 0);
        let listed = [red.clone(), player(9, "Blue", 0)];

        assert_eq!(is_stay_of(&stay, &red, &listed), belongs);
    }

    #[test]
    fn a_bot_alone_in_its_slot_may_have_been_renamed() {
        let bot = player(7, "Renamed", 0);

        assert!(is_stay_of(
            &stay(0, "Before", None),
            &bot,
            core::slice::from_ref(&bot)
        ));
    }

    #[test]
    fn the_demos_of_the_chosen_players_are_written() {
        let directory = tempfile::tempdir().expect("a directory");
        test_recordings::write_recording(&directory.path().join("match.dm_sqx"), &["Alice", "Bob"]);
        let listed = Vec::from([player(100, "Alice", 0), player(101, "Bob", 1)]);
        let conversion = Conversion {
            recording: "match.dm_sqx".into(),
            choice: Choice::Players {
                chosen: Vec::from([listed[1].clone()]),
                listed,
            },
            private_messages: PrivateMessages::Omit,
            section: None,
            directory: directory.path().join("demos"),
        };
        let source = LocalFolder::new(directory.path().into());

        let demos = convert(&source, &conversion).expect("converted");
        let again = convert(&source, &conversion).expect("converted");

        let [demo] = demos.written.as_slice() else {
            panic!("one demo expected: {demos:?}");
        };
        assert_eq!(demo.stay.client, 1);
        assert!(demo.path.exists());
        assert!(again.written.is_empty());
        assert_eq!(again.kept, core::slice::from_ref(&demo.path));
    }

    #[test]
    fn a_choice_without_a_player_of_the_recording_fails() {
        let directory = tempfile::tempdir().expect("a directory");
        test_recordings::write_recording(&directory.path().join("match.dm_sqx"), &["Alice"]);
        let conversion = Conversion {
            recording: "match.dm_sqx".into(),
            choice: Choice::Players {
                chosen: Vec::new(),
                listed: Vec::new(),
            },
            private_messages: PrivateMessages::Omit,
            section: None,
            directory: directory.path().into(),
        };

        let result = convert(&LocalFolder::new(directory.path().into()), &conversion);

        assert!(matches!(result, Err(ConversionError::NoPlayer)));
    }
}
