//! What a console does with the lines that go to a server and come from it.

use std::io;
use std::path::PathBuf;
use std::time::Instant;

use crate::console::fetch::{Completions, FETCH_COMMANDS, FLAG_LEGEND, Feed, FetchState, Fetched};
use crate::console::guide::local_help;
use crate::console::learn::{Learned, Learner, explained};
use crate::console::replies::Replies;
use crate::console::session_files::{SessionFiles, remember, save_completions};
use crate::console::status::aligned;
use crate::sockets::trim_ql_msg;

/// Where what a console learns about a server is kept.
pub trait CompletionStore {
    /// Keeps what the server said about a command or cvar.
    fn remember(&self, learned: &Learned) -> io::Result<()>;
    /// Keeps the lists of the server and returns the file with the names.
    fn save_completions(&self, fetched: &Fetched) -> io::Result<PathBuf>;
}

impl CompletionStore for SessionFiles {
    fn remember(&self, learned: &Learned) -> io::Result<()> {
        remember(self, learned)
    }

    fn save_completions(&self, fetched: &Fetched) -> io::Result<PathBuf> {
        save_completions(self, fetched)
    }
}

/// What to do with a line the user typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// Send it to the server.
    Send,
    /// The console answers it with these lines; the server does not get it.
    Answered(&'static [&'static str]),
}

/// The state of the exchange with one server.
#[derive(Debug)]
pub struct Dialogue {
    fetch: FetchState,
    learner: Learner,
    replies: Replies,
}

impl Dialogue {
    /// A new exchange; `completions` says whether the lists of the server are asked for once it is connected.
    #[must_use]
    pub fn new(completions: Completions) -> Self {
        Self {
            fetch: FetchState::new(completions),
            learner: Learner::default(),
            replies: Replies::default(),
        }
    }

    /// The commands to send now that the connection is established.
    pub fn handshake(&mut self) -> &'static [&'static str] {
        if self.fetch.handshake_succeeded() {
            &FETCH_COMMANDS
        } else {
            &[]
        }
    }

    /// The commands to send to ask for the lists of the server now; their replies are not shown.
    pub fn fetch(&mut self) -> &'static [&'static str] {
        self.fetch = FetchState::new(Completions::Fetch);
        self.handshake()
    }

    /// Decides what happens with a typed line.
    pub fn typed(&mut self, line: &str) -> Typed {
        match local_help(line) {
            Some(help) => Typed::Answered(help),
            None => {
                self.fetch.user_sent(line);
                Typed::Send
            }
        }
    }

    /// The lines to show for a message of the server, which may hold only a piece of a line. What the lines teach is
    /// kept in the store.
    pub fn received(&mut self, message: &str, store: &impl CompletionStore) -> Vec<String> {
        self.replies
            .feed(message, Instant::now())
            .into_iter()
            .flat_map(|line| self.reply(aligned(trim_ql_msg(&line)), store))
            .collect()
    }

    fn reply(&mut self, line: String, store: &impl CompletionStore) -> Vec<String> {
        if let Some(learned) = self.learner.feed(&line) {
            // The console works without the memory, so a failure only costs completions.
            store.remember(&learned).ok();
        }
        match self.fetch.feed(&line) {
            Feed::Show => {
                let explanation = explained(&line);
                core::iter::once(line).chain(explanation).collect()
            }
            Feed::Hide => Vec::new(),
            Feed::Replace(replacement) => vec![replacement],
            Feed::Done(fetched) => vec![kept(store, &fetched)],
            Feed::ShowAndDone(fetched) => {
                vec![line, FLAG_LEGEND.to_string(), kept(store, &fetched)]
            }
        }
    }

    /// Ends a line or a list whose end did not arrive; to be called regularly. Returns what to show then.
    pub fn expired(&mut self, store: &impl CompletionStore) -> Vec<String> {
        let line = self.replies.expired(Instant::now());
        let mut shown = line.map_or_else(Vec::new, |line| self.reply(trim_ql_msg(&line), store));
        shown.extend(self.fetch.expired().map(|fetched| kept(store, &fetched)));
        shown
    }
}

fn kept(store: &impl CompletionStore, fetched: &Fetched) -> String {
    match store.save_completions(fetched) {
        Ok(file) => format!(
            "ZMQ fetched {} names for the completion into {}, \
            they are used for the completion now.",
            fetched.names.len() + fetched.maps.len(),
            file.display()
        ),
        Err(err) => format!("could not keep the fetched names: {err}"),
    }
}

#[cfg(test)]
mod dialogue_tests {
    use core::cell::RefCell;
    use std::io;
    use std::path::PathBuf;

    use super::{CompletionStore, Dialogue, Typed, kept};
    use crate::console::fetch::{Completions, FETCH_COMMANDS, FLAG_LEGEND, Fetched};
    use crate::console::learn::Learned;
    use crate::console::session_files::SessionFiles;

    #[derive(Default)]
    struct FakeStore {
        remembered: RefCell<Vec<String>>,
        saved: RefCell<usize>,
    }

    impl CompletionStore for FakeStore {
        fn remember(&self, learned: &Learned) -> io::Result<()> {
            self.remembered.borrow_mut().push(format!("{learned:?}"));
            Ok(())
        }

        fn save_completions(&self, _fetched: &Fetched) -> io::Result<PathBuf> {
            *self.saved.borrow_mut() += 1;
            Ok(PathBuf::from("completions.txt"))
        }
    }

    struct FailingStore;

    impl CompletionStore for FailingStore {
        fn remember(&self, _learned: &Learned) -> io::Result<()> {
            Err(io::Error::other("no space left"))
        }

        fn save_completions(&self, _fetched: &Fetched) -> io::Result<PathBuf> {
            Err(io::Error::other("no space left"))
        }
    }

    #[test]
    fn a_reply_is_shown_and_what_it_teaches_is_remembered() {
        let store = FakeStore::default();

        let shown = Dialogue::new(Completions::Skip)
            .reply("usage: dir <directory> [extension]".to_string(), &store);

        assert_eq!(shown, ["usage: dir <directory> [extension]"]);
        assert_eq!(store.remembered.borrow().len(), 1);
        assert_eq!(*store.saved.borrow(), 0);
    }

    #[test]
    fn help_cvarflags_is_answered_without_the_server() {
        let typed = Dialogue::new(Completions::Skip).typed("help cvarflags");

        assert!(
            matches!(typed, Typed::Answered(lines) if lines.iter().any(|line| line.contains("R  read-only"))),
            "{typed:?}"
        );
        assert_eq!(
            Dialogue::new(Completions::Skip).typed("map campgrounds"),
            Typed::Send
        );
    }

    #[test]
    fn the_first_handshake_requests_the_lists_and_later_ones_do_not() {
        let mut dialogue = Dialogue::new(Completions::Fetch);

        assert_eq!(dialogue.handshake(), FETCH_COMMANDS);
        assert!(dialogue.handshake().is_empty());
        assert!(Dialogue::new(Completions::Skip).handshake().is_empty());
        assert_eq!(dialogue.fetch(), FETCH_COMMANDS);
    }

    #[test]
    fn a_failing_store_is_reported_instead_of_stopping_the_console() {
        let fetched = Fetched {
            names: vec!["quad".to_string()],
            ..Fetched::default()
        };

        assert_eq!(
            kept(&FailingStore, &fetched),
            "could not keep the fetched names: no space left"
        );
        assert_eq!(
            kept(&FakeStore::default(), &fetched),
            "ZMQ fetched 1 names for the completion into completions.txt, \
            they are used for the completion now."
        );
    }

    #[test]
    fn a_cvar_answer_is_followed_by_its_explanation() {
        let answer = "\"g_gametype\" is:\"4^7\" default:\"0^7\"";

        let shown = Dialogue::new(Completions::Skip).reply(answer.to_string(), &FailingStore);

        assert_eq!(shown, [answer, "  = Clan Arena"]);
    }

    #[test]
    fn the_end_of_a_requested_list_stores_it_and_a_typed_list_command_shows_it() {
        let hidden_store = FakeStore::default();
        let mut hidden = Dialogue::new(Completions::Fetch);
        assert!(!hidden.handshake().is_empty());
        let shown: Vec<String> = ["campgrounds.bsp", "3 cvar indexes"]
            .into_iter()
            .flat_map(|line| hidden.reply(line.to_string(), &hidden_store))
            .collect();
        assert_eq!(*hidden_store.saved.borrow(), 1);
        assert_eq!(shown.len(), 1);

        let shown_store = FakeStore::default();
        let mut typed = Dialogue::new(Completions::Skip);
        assert_eq!(typed.typed("cvarlist"), Typed::Send);
        let shown: Vec<String> = ["sv_fps \"40\"", "3 cvar indexes"]
            .into_iter()
            .flat_map(|line| typed.reply(line.to_string(), &shown_store))
            .collect();

        assert_eq!(shown[..3], ["sv_fps \"40\"", "3 cvar indexes", FLAG_LEGEND]);
        assert_eq!(*shown_store.saved.borrow(), 1);
    }

    fn received(dialogue: &mut Dialogue, messages: &[&str]) -> Vec<String> {
        let store = FakeStore::default();
        messages
            .iter()
            .flat_map(|message| dialogue.received(message, &store))
            .collect()
    }

    #[test]
    fn a_status_sent_in_pieces_is_shown_line_by_line() {
        let pieces = [
            "map: campgrounds\n",
            "  0 ",
            "    1 ",
            "   0 ",
            "Ranger",
            "^7",
            " ",
            " ",
            "     25 ",
            "bot",
            " ",
            "    0",
            " 16384",
            "\n",
        ];

        let shown = received(&mut Dialogue::new(Completions::Skip), &pieces);

        assert_eq!(
            shown,
            [
                "map: campgrounds",
                "  0     1    0 Ranger^7       25 bot     0 16384"
            ]
        );
    }

    #[test]
    fn the_columns_of_a_colored_name_are_in_line_with_the_others() {
        let pieces = [
            "  0     1    0 ",
            "^1Ran^2ger",
            "^7",
            "      ",
            "     25 bot\n",
        ];

        let shown = received(&mut Dialogue::new(Completions::Skip), &pieces);

        assert_eq!(shown, ["  0     1    0 ^1Ran^2ger^7               25 bot"]);
    }

    #[test]
    fn the_flag_slots_of_a_cvar_list_end_up_behind_their_cvar() {
        let mut dialogue = Dialogue::new(Completions::Skip);
        assert_eq!(dialogue.typed("cvarlist"), Typed::Send);
        let mut messages = Vec::new();
        for (flags, cvar) in [
            (
                [" ", " ", "R", " ", " ", " ", " ", " "],
                " net_port \"27970\"\n",
            ),
            (
                ["S", " ", " ", " ", "A", " ", " ", " "],
                " sv_hostname \"crimson-arena\"\n",
            ),
            (
                [" ", " ", " ", " ", " ", " ", " ", " "],
                " sv_cheats \"0\"\n",
            ),
        ] {
            messages.extend(flags);
            messages.push(cvar);
        }

        let shown = received(&mut dialogue, &messages);

        assert_eq!(
            shown,
            [
                "net_port \"27970\"  [R]",
                "sv_hostname \"crimson-arena\"  [SA]",
                "sv_cheats \"0\"",
            ]
        );
    }

    #[test]
    fn the_session_files_keep_what_the_console_learns() {
        let session = SessionFiles::default();

        assert!(
            session
                .remember(&Learned::Latched("g_gametype".to_string()))
                .is_ok()
        );
        let error = session
            .save_completions(&Fetched::default())
            .expect_err("a session without host has no file for the names");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
