//! The commands typed before.

use alloc::string::String;
use alloc::vec::Vec;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// How many commands of the file are kept, as many as `ql_rcon` keeps.
const SIZE: usize = 1000;

/// The commands typed to one server, and the file that keeps them for the next start. `ql_rcon` writes the same
/// file, one command per line.
#[derive(Debug, Default)]
pub(super) struct History {
    commands: Vec<String>,
    /// The command that is shown, `None` while the user types a new one.
    position: Option<usize>,
    file: Option<PathBuf>,
}

impl History {
    /// The commands of `file`, if there is one, to which every command added later is appended.
    pub(super) fn open(file: Option<PathBuf>) -> Self {
        let commands = file.as_deref().map(load).unwrap_or_default();
        Self {
            commands,
            position: None,
            file,
        }
    }

    /// Remembers `command` unless it holds a password, which neither the arrows nor the file may keep.
    pub(super) fn add(&mut self, command: &str) {
        if holds_password(command) {
            self.position = None;
            return;
        }
        if self.commands.last().is_none_or(|last| last != command) {
            self.commands.push(command.into());
            if let Some(file) = &self.file {
                append(file, command);
            }
        }
        self.position = None;
    }

    /// All commands, the latest first.
    pub(super) fn newest_first(&self) -> impl Iterator<Item = &str> {
        self.commands.iter().rev().map(String::as_str)
    }

    /// The command before the shown one.
    pub(super) fn earlier(&mut self) -> Option<&str> {
        let last = self.commands.len().checked_sub(1)?;
        let position = self
            .position
            .map_or(last, |position| position.saturating_sub(1));
        self.position = Some(position);
        self.commands.get(position).map(String::as_str)
    }

    /// The command after the shown one, empty behind the latest.
    pub(super) fn later(&mut self) -> Option<&str> {
        let next = self.position? + 1;
        self.position = (next < self.commands.len()).then_some(next);
        Some(self.commands.get(next).map_or("", String::as_str))
    }
}

/// The newest `SIZE` commands of the file, each only once at the place of its latest use, the oldest first.
fn load(file: &Path) -> Vec<String> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut commands: Vec<String> = text
        .lines()
        .rev()
        .map(str::trim)
        .filter(|command| !command.is_empty() && !holds_password(command) && seen.insert(*command))
        .take(SIZE)
        .map(String::from)
        .collect();
    commands.reverse();
    commands
}

/// Whether the command sets or sends a password, like `zmq_rcon_password` or `g_password`.
fn holds_password(command: &str) -> bool {
    command.to_ascii_lowercase().contains("password")
}

fn append(file: &Path, command: &str) {
    // the history is a convenience, so a file that cannot be written does not stop the console
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(file) {
        file.write_all(format!("{command}\n").as_bytes()).ok();
    }
}

#[cfg(test)]
mod history_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_arrows_walk_through_the_commands() {
        let mut history = History::default();
        assert_eq!(history.earlier(), None);
        for command in ["status", "map aerowalk", "map aerowalk"] {
            history.add(command);
        }
        assert_eq!(history.later(), None);

        assert_eq!(history.earlier(), Some("map aerowalk"));
        assert_eq!(history.earlier(), Some("status"));
        assert_eq!(history.earlier(), Some("status"));
        assert_eq!(history.later(), Some("map aerowalk"));
        assert_eq!(history.later(), Some(""));
        assert_eq!(history.later(), None);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn the_commands_of_the_last_start_are_there_again() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("arena.history");
        let mut history = History::open(Some(file.clone()));
        assert_eq!(history.newest_first().count(), 0);
        for command in ["status", "map aerowalk", "status"] {
            history.add(command);
        }

        let again = History::open(Some(file));

        assert_eq!(
            again.newest_first().collect::<Vec<_>>(),
            vec!["status", "map aerowalk"]
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn a_command_of_the_file_shows_up_once_at_its_latest_use() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("arena.history");
        fs::write(&file, "status\n\nmap aerowalk\n  status  \nvstr next\n").expect("a file");

        let history = History::open(Some(file));

        assert_eq!(
            history.newest_first().collect::<Vec<_>>(),
            vec!["vstr next", "status", "map aerowalk"]
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn a_command_with_a_password_is_neither_kept_nor_written() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("arena.history");
        fs::write(&file, "status\nset G_Password hunter2\n").expect("a file");
        let mut history = History::open(Some(file.clone()));
        history.add("set zmq_rcon_password hunter2");
        history.add("map aerowalk");

        assert_eq!(
            history.newest_first().collect::<Vec<_>>(),
            vec!["map aerowalk", "status"]
        );
        let written = fs::read_to_string(file).expect("a file");
        assert!(written.ends_with("map aerowalk\n"));
        assert!(!written.contains("zmq_rcon_password"));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn only_the_newest_commands_of_a_long_file_are_kept() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("arena.history");
        let text: String = (0..SIZE + 5)
            .map(|number| format!("say {number}\n"))
            .collect();
        fs::write(&file, text).expect("a file");

        let history = History::open(Some(file));

        assert_eq!(history.newest_first().count(), SIZE);
        assert_eq!(history.newest_first().next(), Some("say 1004"));
        assert_eq!(history.newest_first().last(), Some("say 5"));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn a_file_that_cannot_be_used_leaves_a_working_history() {
        let directory = tempfile::tempdir().expect("a directory");
        let mut history = History::open(Some(directory.path().join("missing").join("a.history")));

        history.add("status");

        assert_eq!(history.earlier(), Some("status"));
    }
}
