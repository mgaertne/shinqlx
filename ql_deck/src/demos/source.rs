//! Where recordings come from.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::cmp::Reverse;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use derive_more::Display;
use ql_sqx::sidecar::{self, Sidecar};

use crate::ssh::RemoteError;

const EXTENSION: &str = "dm_sqx";

/// What the `.json` file next to a recording says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Description {
    /// The recording is described.
    Known(Box<Sidecar>),
    /// There is no such file.
    Missing,
    /// The file cannot be read, for this reason.
    Unreadable(String),
}

/// A recording a source offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    /// The file name.
    pub name: String,
    /// The size of the file.
    pub bytes: u64,
    /// What is known without reading it.
    pub description: Description,
}

impl Recording {
    /// The description, if there is a readable one.
    pub fn sidecar(&self) -> Option<&Sidecar> {
        match &self.description {
            Description::Known(sidecar) => Some(sidecar),
            Description::Missing | Description::Unreadable(_) => None,
        }
    }

    /// Whether the server says it has ended. Without that it may still be running, or the server crashed.
    pub fn is_finished(&self) -> bool {
        self.sidecar()
            .is_some_and(|sidecar| sidecar.ended.is_some())
    }
}

/// Why a source cannot give what was asked for.
#[derive(Debug, Display)]
pub enum SourceError {
    /// A file or folder cannot be read.
    #[display("cannot read {}: {_1}", _0.display())]
    Read(PathBuf, io::Error),
    /// The name does not belong to a recording of the source.
    #[display("there is no recording {_0}")]
    Unknown(String),
    /// The server did not do what was asked.
    #[display("{_0}")]
    Remote(RemoteError),
    /// The answer of the server cannot be understood.
    #[display("the answer of the server cannot be understood")]
    Garbled,
    /// A recording cannot be stored on this machine.
    #[display("cannot write {}: {_1}", _0.display())]
    Download(PathBuf, io::Error),
    /// A recording did not arrive as a whole.
    #[display("the recording is incomplete: {received} of {expected} bytes arrived")]
    Incomplete {
        /// The size on the server.
        expected: u64,
        /// The size of what arrived.
        received: u64,
    },
}

impl core::error::Error for SourceError {}

/// A place that holds recordings.
pub trait RecordingSource: Send + Sync {
    /// A short text that tells the user which place this is.
    fn label(&self) -> String;

    /// A name for the place that is short enough for a tab.
    fn name(&self) -> String {
        self.label()
    }

    /// All recordings, the newest first.
    fn recordings(&self) -> Result<Vec<Recording>, SourceError>;

    /// A local file with the recording of this name.
    fn fetch(&self, name: &str) -> Result<PathBuf, SourceError>;
}

/// The recordings in a folder of this machine.
#[derive(Debug, Clone)]
pub struct LocalFolder {
    directory: PathBuf,
}

impl LocalFolder {
    /// The recordings in `directory`.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
}

impl RecordingSource for LocalFolder {
    fn label(&self) -> String {
        self.directory.display().to_string()
    }

    fn name(&self) -> String {
        self.directory
            .file_name()
            .map_or_else(|| self.label(), |name| name.to_string_lossy().into_owned())
    }

    fn recordings(&self) -> Result<Vec<Recording>, SourceError> {
        let unreadable = |error| SourceError::Read(self.directory.clone(), error);
        let mut recordings = Vec::new();
        for entry in fs::read_dir(&self.directory).map_err(unreadable)? {
            let path = entry.map_err(unreadable)?.path();
            recordings.extend(recording_at(&path));
        }
        newest_first(&mut recordings);
        Ok(recordings)
    }

    fn fetch(&self, name: &str) -> Result<PathBuf, SourceError> {
        let path = self.directory.join(name);
        let is_plain_name = Path::new(name).file_name() == Some(name.as_ref());
        if is_plain_name && recording_at(&path).is_some() {
            Ok(path)
        } else {
            Err(SourceError::Unknown(name.into()))
        }
    }
}

/// Orders by the start, recordings without a known start last.
pub(super) fn newest_first(recordings: &mut [Recording]) {
    recordings.sort_by_cached_key(|recording| {
        Reverse((
            recording.sidecar().map(|sidecar| sidecar.started),
            recording.name.clone(),
        ))
    });
}

/// `None` for what is no recording, or has just been deleted by the server.
fn recording_at(path: &Path) -> Option<Recording> {
    if path.extension()? != EXTENSION {
        return None;
    }
    let metadata = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let description = match sidecar::read(path) {
        Ok(Some(sidecar)) => Description::Known(Box::new(sidecar)),
        Ok(None) => Description::Missing,
        Err(error) => Description::Unreadable(error.to_string()),
    };
    Some(Recording {
        name: path.file_name()?.to_str()?.into(),
        bytes: metadata.len(),
        description,
    })
}

#[cfg(test)]
mod source_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[test]
    fn recordings_are_listed_newest_first_with_their_description() {
        let directory = tempfile::tempdir().expect("a directory");
        let path = |name: &str| directory.path().join(name);
        for name in ["old.dm_sqx", "new.dm_sqx", "bare.dm_sqx", "broken.dm_sqx"] {
            fs::write(path(name), b"content").expect("written");
        }
        fs::write(path("notes.txt"), b"").expect("written");
        fs::create_dir(path("folder.dm_sqx")).expect("created");
        for (name, started, ended) in [("old", 10, Some(20)), ("new", 30, None)] {
            let sidecar = Sidecar {
                map: "aerowalk".into(),
                started,
                ended,
                ..Sidecar::default()
            };
            sidecar::write(&path(&format!("{name}.dm_sqx")), &sidecar).expect("written");
        }
        fs::write(path("broken.json"), b"{").expect("written");

        let recordings = LocalFolder::new(directory.path().into())
            .recordings()
            .expect("listed");

        let seen: Vec<_> = recordings
            .iter()
            .map(|recording| {
                (
                    recording.name.as_str(),
                    recording.bytes,
                    recording.is_finished(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("new.dm_sqx", 7, false),
                ("old.dm_sqx", 7, true),
                ("broken.dm_sqx", 7, false),
                ("bare.dm_sqx", 7, false),
            ]
        );
        assert!(matches!(
            recordings[2].description,
            Description::Unreadable(_)
        ));
        assert_eq!(recordings[3].description, Description::Missing);
    }

    #[test]
    fn a_missing_folder_is_reported() {
        let source = LocalFolder::new("/nowhere/at/all".into());

        assert!(matches!(source.recordings(), Err(SourceError::Read(..))));
    }

    #[rstest]
    #[case::unknown("other.dm_sqx")]
    #[case::outside("../match.dm_sqx")]
    #[case::other_file("notes.txt")]
    fn only_recordings_of_the_folder_are_fetched(#[case] name: &str) {
        let directory = tempfile::tempdir().expect("a directory");
        let folder = directory.path().join("demos");
        fs::create_dir(&folder).expect("created");
        for file in ["match.dm_sqx", "demos/match.dm_sqx", "demos/notes.txt"] {
            fs::write(directory.path().join(file), b"").expect("written");
        }
        let source = LocalFolder::new(folder.clone());

        assert_eq!(
            source.fetch("match.dm_sqx").expect("fetched"),
            folder.join("match.dm_sqx")
        );
        assert!(matches!(source.fetch(name), Err(SourceError::Unknown(_))));
    }
}
