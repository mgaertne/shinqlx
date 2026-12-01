//! Puts the lines of the server together, which sends some of them, like those of `status`, in pieces.

use core::time::Duration;
use std::time::Instant;

/// A line whose end did not arrive is shown after this much silence.
const SILENCE: Duration = Duration::from_millis(500);

/// These messages are whole, even if they do not end a line.
fn is_command(message: &str) -> bool {
    message.starts_with("print \"") || message.starts_with("broadcast: ")
}

#[derive(Debug, Default)]
pub(crate) struct Replies {
    pending: String,
    last_piece: Option<Instant>,
}

impl Replies {
    /// The lines that are complete with this message.
    pub(crate) fn feed(&mut self, message: &str, now: Instant) -> Vec<String> {
        if is_command(message) {
            let mut lines = Vec::from_iter(self.take());
            lines.push(message.to_string());
            return lines;
        }
        self.pending.push_str(message);
        self.last_piece = Some(now);
        if message.ends_with('\n') {
            Vec::from_iter(self.take())
        } else {
            Vec::new()
        }
    }

    pub(crate) fn expired(&mut self, now: Instant) -> Option<String> {
        let silent = now.saturating_duration_since(self.last_piece?) >= SILENCE;
        if silent { self.take() } else { None }
    }

    fn take(&mut self) -> Option<String> {
        self.last_piece = None;
        Some(core::mem::take(&mut self.pending)).filter(|line| !line.is_empty())
    }
}

#[cfg(test)]
mod replies_tests {
    use std::time::Instant;

    use super::{Replies, SILENCE};

    fn fed(replies: &mut Replies, messages: &[&str]) -> Vec<String> {
        let now = Instant::now();
        messages
            .iter()
            .flat_map(|message| replies.feed(message, now))
            .collect()
    }

    #[test]
    fn the_pieces_of_a_line_are_put_together() {
        let pieces = [
            "  0 ", "    1 ", "Ranger", "^7", " ", " ", "bot", "\n", "\n",
        ];

        let lines = fed(&mut Replies::default(), &pieces);

        assert_eq!(lines, ["  0     1 Ranger^7  bot\n", "\n"]);
    }

    #[test]
    fn a_command_for_the_client_is_a_line_without_a_line_break() {
        let messages = ["print \" 0 0   Ranger\n\"", "broadcast: print \"gg\\n\""];

        let lines = fed(&mut Replies::default(), &messages);

        assert_eq!(lines, messages);
    }

    #[test]
    fn a_command_ends_the_line_before_it() {
        let mut replies = Replies::default();

        let lines = fed(&mut replies, &["half", "print \"x\""]);

        assert_eq!(lines, ["half", "print \"x\""]);
    }

    #[test]
    fn an_unfinished_line_is_shown_after_a_silence() {
        let mut replies = Replies::default();
        let now = Instant::now();
        assert!(replies.feed("no end", now).is_empty());

        assert_eq!(replies.expired(now), None);
        assert_eq!(replies.expired(now + SILENCE), Some("no end".into()));
        assert_eq!(replies.expired(now + SILENCE), None);
    }
}
