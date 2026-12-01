//! The commands typed before.

use alloc::{string::String, vec::Vec};

/// Commands of one session, never written to disk because they may hold passwords.
#[derive(Debug, Default)]
pub(super) struct History {
    commands: Vec<String>,
    /// The command that is shown, `None` while the user types a new one.
    position: Option<usize>,
}

impl History {
    pub(super) fn add(&mut self, command: &str) {
        if self.commands.last().is_none_or(|last| last != command) {
            self.commands.push(command.into());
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

#[cfg(test)]
mod history_tests {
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
}
