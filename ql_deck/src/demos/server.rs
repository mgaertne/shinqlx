//! The recordings in a directory of a server.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::path::PathBuf;
use std::{fs, io};

use tempfile::{NamedTempFile, TempDir};

use super::source::{self, Description, Recording, RecordingSource, SourceError};
use crate::ssh::{self, Remote};

const SUFFIX: &str = ".dm_sqx";

/// Prints name, size and `.json` file of every recording, each ended by a null byte.
const LIST: &str = r#"for f in *.dm_sqx; do
  [ -f "$f" ] || continue
  bytes=$(wc -c < "$f") || continue
  printf '%s\0%s\0' "$f" "$((bytes))"
  j=${f%.dm_sqx}.json
  if [ -f "$j" ]; then printf J; cat -- "$j" 2>/dev/null; fi
  printf '\0'
done"#;

/// The recordings of a server. Fetched ones are kept until this is dropped.
pub struct ServerFolder<R> {
    remote: R,
    directory: String,
    downloads: TempDir,
}

impl<R: Remote> ServerFolder<R> {
    /// The recordings in `directory`, absolute or relative to the home directory on the server.
    pub fn new(remote: R, directory: &str) -> io::Result<Self> {
        let directory = match directory.strip_prefix('~') {
            Some("") => ".",
            Some(rest) => rest.strip_prefix('/').unwrap_or(directory),
            None => directory,
        };
        Ok(Self {
            remote,
            directory: directory.into(),
            downloads: tempfile::Builder::new().prefix("ql_deck-").tempdir()?,
        })
    }

    /// Runs a script of a POSIX shell in the directory, whatever shell the user logs in with.
    fn in_directory(&self, script: &str, output: &mut dyn io::Write) -> Result<(), SourceError> {
        let script = format!("cd -- {} || exit 1\n{script}", ssh::quoted(&self.directory));
        self.remote
            .run(&format!("sh -c {}", ssh::quoted(&script)), output)
            .map_err(SourceError::Remote)
    }

    fn size_of(&self, name: &str) -> Result<u64, SourceError> {
        let mut output = Vec::new();
        self.in_directory(&format!("wc -c < {}", ssh::quoted(name)), &mut output)?;
        String::from_utf8_lossy(&output)
            .trim()
            .parse()
            .map_err(|_| SourceError::Garbled)
    }
}

impl<R: Remote> RecordingSource for ServerFolder<R> {
    fn label(&self) -> String {
        format!("{}: {}", self.remote.label(), self.directory)
    }

    fn recordings(&self) -> Result<Vec<Recording>, SourceError> {
        let mut output = Vec::new();
        self.in_directory(LIST, &mut output)?;
        let mut recordings = parse_list(&output)?;
        source::newest_first(&mut recordings);
        Ok(recordings)
    }

    fn fetch(&self, name: &str) -> Result<PathBuf, SourceError> {
        if !is_recording_name(name) {
            return Err(SourceError::Unknown(name.into()));
        }
        let expected = self.size_of(name)?;
        let path = self.downloads.path().join(name);
        if fs::metadata(&path).is_ok_and(|metadata| metadata.len() == expected) {
            return Ok(path);
        }
        let unwritable = |error| SourceError::Download(path.clone(), error);
        // A file of its own, as the same recording may be fetched twice at once.
        let mut download = NamedTempFile::new_in(self.downloads.path()).map_err(unwritable)?;
        let command = format!("cat -- {}", ssh::quoted(name));
        self.in_directory(&command, download.as_file_mut())?;
        let received = download.as_file().metadata().map_err(unwritable)?.len();
        // A recording that is still running may have grown in the meantime.
        if received < expected {
            return Err(SourceError::Incomplete { expected, received });
        }
        download
            .persist(&path)
            .map_err(|error| unwritable(error.error))?;
        Ok(path)
    }
}

/// Names from a server become file names of this machine.
fn is_recording_name(name: &str) -> bool {
    name.len() > SUFFIX.len()
        && name.ends_with(SUFFIX)
        && !name.starts_with('.')
        && !name.contains(|character: char| "/\\:".contains(character) || character.is_control())
}

fn parse_list(output: &[u8]) -> Result<Vec<Recording>, SourceError> {
    let Some(fields) = output.strip_suffix(b"\0") else {
        return if output.is_empty() {
            Ok(Vec::new())
        } else {
            Err(SourceError::Garbled)
        };
    };
    let fields: Vec<_> = fields.split(|&byte| byte == 0).collect();
    let (recordings, rest) = fields.as_chunks::<3>();
    if !rest.is_empty() {
        return Err(SourceError::Garbled);
    }
    recordings
        .iter()
        .filter_map(|[name, bytes, json]| {
            let name = core::str::from_utf8(name)
                .ok()
                .filter(|name| is_recording_name(name))?;
            Some(
                core::str::from_utf8(bytes)
                    .ok()
                    .and_then(|bytes| bytes.parse().ok())
                    .ok_or(SourceError::Garbled)
                    .map(|bytes| Recording {
                        name: name.to_string(),
                        bytes,
                        description: description(json),
                    }),
            )
        })
        .collect()
}

fn description(field: &[u8]) -> Description {
    match field.strip_prefix(b"J") {
        None => Description::Missing,
        Some(json) => match ql_sqx::sidecar::parse(json) {
            Ok(sidecar) => Description::Known(Box::new(sidecar)),
            Err(error) => Description::Unreadable(error.to_string()),
        },
    }
}

#[cfg(all(test, unix))]
mod server_tests {
    use std::path::Path;
    use std::process::Command;
    use std::sync::Barrier;
    use std::thread;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::demos::LocalFolder;
    use crate::ssh::{RemoteError, run};

    /// Runs the commands in a shell of this machine, starting in the given home directory.
    struct Here(PathBuf);

    impl Remote for Here {
        fn label(&self) -> String {
            "here".into()
        }

        fn run(&self, command: &str, output: &mut dyn io::Write) -> Result<(), RemoteError> {
            let mut shell = Command::new("sh");
            shell.arg("-c").arg(command).current_dir(&self.0);
            run(shell, output)
        }
    }

    /// Sends half of every file.
    struct Cut(Here);

    impl Remote for Cut {
        fn label(&self) -> String {
            self.0.label()
        }

        fn run(&self, command: &str, output: &mut dyn io::Write) -> Result<(), RemoteError> {
            if command.contains("cat -- '") && !command.contains("for f") {
                return output.write_all(b"half").map_err(RemoteError::Output);
            }
            self.0.run(command, output)
        }
    }

    /// Sends every file in two halves, between which both of two fetches have begun.
    struct Together(Here, Barrier);

    impl Remote for Together {
        fn label(&self) -> String {
            self.0.label()
        }

        fn run(&self, command: &str, output: &mut dyn io::Write) -> Result<(), RemoteError> {
            if !command.contains("cat -- ") {
                return self.0.run(command, output);
            }
            output.write_all(b"content").map_err(RemoteError::Output)?;
            self.1.wait();
            output.write_all(b" of it").map_err(RemoteError::Output)
        }
    }

    const DIRECTORY: &str = "it's the demos";

    fn home() -> TempDir {
        let home = tempfile::tempdir().expect("a directory");
        let demos = home.path().join(DIRECTORY);
        fs::create_dir(&demos).expect("created");
        for name in ["old.dm_sqx", "new match.dm_sqx", "bare.dm_sqx"] {
            fs::write(demos.join(name), b"content of it").expect("written");
        }
        fs::write(demos.join("old.json"), r#"{"map":"aerowalk","started":10}"#).expect("written");
        fs::write(
            demos.join("new match.json"),
            r#"{"map":"bloodrun","started":30,"ended":40}"#,
        )
        .expect("written");
        fs::write(demos.join("notes.txt"), b"").expect("written");
        fs::create_dir(demos.join("folder.dm_sqx")).expect("created");
        home
    }

    fn folder(home: &Path, directory: &str) -> ServerFolder<Here> {
        ServerFolder::new(Here(home.into()), directory).expect("a folder")
    }

    #[rstest]
    #[case::relative(DIRECTORY)]
    #[case::from_home("~/it's the demos")]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_server_lists_the_same_as_a_local_folder(#[case] directory: &str) {
        let home = home();
        let local = LocalFolder::new(home.path().join(DIRECTORY));

        let listed = folder(home.path(), directory).recordings().expect("listed");

        assert_eq!(listed, local.recordings().expect("listed"));
        assert_eq!(listed.len(), 3);
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn an_empty_directory_lists_nothing() {
        let home = tempfile::tempdir().expect("a directory");

        let listed = folder(home.path(), "~").recordings().expect("listed");

        assert_eq!(listed, []);
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_missing_directory_is_reported() {
        let home = tempfile::tempdir().expect("a directory");

        let listed = folder(home.path(), "nowhere").recordings();

        assert!(matches!(listed, Err(SourceError::Remote(_))));
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_fetched_recording_is_a_local_copy() {
        let home = home();
        let source = folder(home.path(), DIRECTORY);

        let path = source.fetch("new match.dm_sqx").expect("fetched");

        assert_eq!(fs::read(&path).expect("read"), b"content of it");
        assert!(!path.starts_with(home.path().join(DIRECTORY)));
        assert_eq!(source.fetch("new match.dm_sqx").expect("again"), path);
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_recording_can_be_fetched_twice_at_once() {
        let home = home();
        let remote = Together(Here(home.path().into()), Barrier::new(2));
        let source = ServerFolder::new(remote, DIRECTORY).expect("a folder");

        let fetched = thread::scope(|scope| {
            [(); 2]
                .map(|()| scope.spawn(|| source.fetch("old.dm_sqx")))
                .map(|fetch| fetch.join().expect("no panic").expect("fetched"))
        });

        for path in fetched {
            assert_eq!(fs::read(path).expect("read"), b"content of it");
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_partial_download_is_refused() {
        let home = home();
        let source = ServerFolder::new(Cut(Here(home.path().into())), DIRECTORY).expect("a folder");

        let fetched = source.fetch("old.dm_sqx");

        assert!(matches!(
            fetched,
            Err(SourceError::Incomplete {
                expected: 13,
                received: 4
            })
        ));
    }

    #[rstest]
    #[case::outside("../old.dm_sqx")]
    #[case::other_file("notes.txt")]
    #[case::hidden(".dm_sqx")]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn only_recording_names_are_fetched(#[case] name: &str) {
        let home = home();

        let fetched = folder(home.path(), DIRECTORY).fetch(name);

        assert!(matches!(fetched, Err(SourceError::Unknown(_))));
    }

    #[rstest]
    #[case::unended(b"a.dm_sqx\x005".as_slice())]
    #[case::missing_field(b"a.dm_sqx\x005\x00".as_slice())]
    #[case::no_size(b"a.dm_sqx\x00many\x00\x00".as_slice())]
    fn a_garbled_list_is_reported(#[case] output: &[u8]) {
        assert!(matches!(parse_list(output), Err(SourceError::Garbled)));
    }

    #[test]
    fn names_that_leave_the_directory_are_not_listed() {
        let listed = parse_list(b"../a.dm_sqx\x005\x00\x00").expect("parsed");

        assert_eq!(listed, []);
    }
}
