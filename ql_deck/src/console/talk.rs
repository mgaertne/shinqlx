//! What the two interfaces do with the lines that go to the server and come from it.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::Cell;
use std::io;
use std::path::PathBuf;

use ql_zmq::console::{
    CompletionStore, Completions, Dialogue, Fetched, Learned, SessionFiles, Typed,
};

/// What the user asks a session for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Request {
    /// A typed command.
    Command(String),
    /// The lists for the completion.
    Fetch,
}

/// What to do after something happened.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Outcome {
    /// Commands for the server.
    pub(super) send: Vec<String>,
    /// Lines to show.
    pub(super) show: Vec<String>,
    /// Whether there is something new to complete.
    pub(super) learned: bool,
}

/// The part of a session that depends on the interface.
pub(super) trait Talk {
    fn connected(&mut self) -> Outcome {
        Outcome::default()
    }

    fn requested(&mut self, request: Request) -> Outcome;

    fn received(&mut self, message: String) -> Outcome;

    /// To be called regularly.
    fn idle(&mut self) -> Outcome {
        Outcome::default()
    }
}

/// The stats interface only talks to us.
#[derive(Debug, Default)]
pub(super) struct Listening;

impl Talk for Listening {
    fn requested(&mut self, _request: Request) -> Outcome {
        Outcome::default()
    }

    fn received(&mut self, message: String) -> Outcome {
        Outcome {
            show: Vec::from([message]),
            ..Outcome::default()
        }
    }
}

/// Keeps what the server reports and notes that it did.
struct Notebook {
    files: SessionFiles,
    written: Cell<bool>,
}

impl CompletionStore for Notebook {
    fn remember(&self, learned: &Learned) -> io::Result<()> {
        self.written.set(true);
        self.files.remember(learned)
    }

    fn save_completions(&self, fetched: &Fetched) -> io::Result<PathBuf> {
        self.written.set(true);
        self.files.save_completions(fetched)
    }
}

/// The rcon console, which behaves like that of `ql_rcon`.
pub(super) struct Console {
    dialogue: Dialogue,
    notebook: Notebook,
}

impl Console {
    /// What the server reports goes into `files`; `completions` says whether its lists are asked for once connected.
    pub(super) fn new(files: SessionFiles, completions: Completions) -> Self {
        Self {
            dialogue: Dialogue::new(completions),
            notebook: Notebook {
                files,
                written: Cell::new(false),
            },
        }
    }

    fn outcome(&self, send: Vec<String>, show: Vec<String>) -> Outcome {
        Outcome {
            send,
            show,
            learned: self.notebook.written.take(),
        }
    }
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

impl Talk for Console {
    fn connected(&mut self) -> Outcome {
        let send = owned(self.dialogue.handshake());
        self.outcome(send, Vec::new())
    }

    fn requested(&mut self, request: Request) -> Outcome {
        match request {
            Request::Fetch => {
                let send = owned(self.dialogue.fetch());
                self.outcome(send, Vec::new())
            }
            Request::Command(command) => match self.dialogue.typed(&command) {
                Typed::Send => self.outcome(Vec::from([command]), Vec::new()),
                Typed::Answered(help) => self.outcome(Vec::new(), owned(help)),
            },
        }
    }

    fn received(&mut self, message: String) -> Outcome {
        let show = self.dialogue.received(&message, &self.notebook);
        self.outcome(Vec::new(), show)
    }

    fn idle(&mut self) -> Outcome {
        let show = self.dialogue.expired(&self.notebook);
        self.outcome(Vec::new(), show)
    }
}

#[cfg(test)]
mod talk_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_console_answers_its_own_help_and_sends_the_rest() {
        let mut console = Console::new(SessionFiles::default(), Completions::Skip);

        let help = console.requested(Request::Command("help cvarflags".into()));
        let command = console.requested(Request::Command("status".into()));

        assert!(help.send.is_empty() && !help.show.is_empty());
        assert_eq!(command.send, ["status"]);
        assert_eq!(console.connected(), Outcome::default());
    }

    #[test]
    fn asked_for_lists_are_kept_and_not_shown() {
        let mut console = Console::new(SessionFiles::default(), Completions::Skip);

        let asked = console.requested(Request::Fetch);
        let name = console.received("campgrounds.bsp\n".into());
        let end = console.received("1 cvar indexes\n".into());

        assert_eq!(asked.send.len(), 4);
        assert_eq!(name, Outcome::default());
        assert!(end.learned);
        assert_eq!(end.show.len(), 1);
    }

    #[test]
    fn stats_messages_are_shown_as_they_are() {
        let mut listening = Listening;

        assert_eq!(listening.received("{}".into()).show, ["{}"]);
        assert_eq!(
            listening.requested(Request::Command("status".into())),
            Outcome::default()
        );
    }
}
