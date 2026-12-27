//! The chat log of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! It writes the connects, disconnects, chat messages and commands of the players to a rotating
//! file `chatlogs/chat.log` below `fs_homepath`, in the lines of the Python plugin `log`. It depends
//! on `shinqlx_plugin_api` only; the server loads the file at runtime when `qlx_rustPlugins` names
//! it.
//!
//! ```text
//! cargo build --release -p shinqlx_chat_log --features export
//! cp target/release/libshinqlx_chat_log.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_chat_log
//! ```
//!
//! The cvars `qlx_chatlogs` (how many old files are kept, default 3) and `qlx_chatlogsSize` (the size
//! in bytes at which the file is rotated, default 3000000, `0` for never) are the ones of the Python
//! plugin.

extern crate alloc;

mod rotating_file;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::ZonedDateTime;
use shinqlx_plugin_api::{
    ChatEvent, ChatScope, ChatVerdict, ClientId, CommandEvent, ConnectEvent, ConnectVerdict,
    DisconnectEvent, Host, PlayerInfo, Plugin,
};

use crate::rotating_file::RotatingFile;

const COUNT_CVAR: &str = "qlx_chatlogs";
const SIZE_CVAR: &str = "qlx_chatlogsSize";
const DEFAULT_COUNT: u32 = 3;
const DEFAULT_SIZE: u64 = 3_000_000;
const TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S";

/// Removes the color tags: a caret and a digit from 0 to 7.
#[must_use]
pub fn clean_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(caret) = rest.find('^') {
        let (before, tagged) = rest.split_at(caret);
        clean.push_str(before);
        if tagged
            .as_bytes()
            .get(1)
            .is_some_and(|digit| (b'0'..=b'7').contains(digit))
        {
            rest = &tagged[2..];
        } else {
            clean.push('^');
            rest = &tagged[1..];
        }
    }
    clean.push_str(rest);
    clean
}

/// The line for a player that disconnects: the reason ends with a full stop unless it ends with
/// punctuation already.
fn disconnect_line(name: &str, steam_id: u64, reason: &str) -> String {
    let reason = if reason.is_empty() || reason.ends_with(['?', '!', '.']) {
        reason.to_owned()
    } else {
        format!("{reason}.")
    };
    clean_text(&format!("{name}:{steam_id} {reason}"))
}

fn chat_line(name: &str, steam_id: u64, scope: ChatScope, message: &str) -> String {
    let channel = match scope {
        ChatScope::Team => "[TEAM] ",
        _ => "",
    };
    clean_text(&format!("{channel}<{name}:{steam_id}> {message}"))
}

fn started_line(timestamp: &str) -> String {
    format!(
        "============================= Logger started @ {timestamp} ============================="
    )
}

fn cvar_number<T: core::str::FromStr>(host: &dyn Host, name: &str, default: T) -> T {
    host.cvar(name)
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn create_cvar(host: &dyn Host, name: &str, default: &str) {
    if matches!(host.cvar(name), Ok(None)) {
        let _ = host.set_cvar(name, default);
    }
}

/// Writes what the players do to a rotating file.
#[derive(Debug, Default)]
pub struct ChatLog {
    file: Mutex<Option<RotatingFile>>,
}

impl ChatLog {
    fn file(&self) -> MutexGuard<'_, Option<RotatingFile>> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, host: &dyn Host, line: &str) {
        let mut file = self.file();
        let Some(file) = file.as_mut() else {
            return;
        };
        let stamped = format!("[{}] {line}\n", ZonedDateTime::now().strftime(TIMESTAMP));
        if let Err(error) = file.append(&stamped) {
            let _ = host.print(&format!(
                "chat_log: could not write the chat log: {error}\n"
            ));
        }
    }

    fn open(host: &dyn Host) -> Result<RotatingFile, String> {
        let home_path = host
            .cvar("fs_homepath")
            .ok()
            .flatten()
            .filter(|path| !path.is_empty())
            .ok_or("cvar fs_homepath is not set")?;
        let count = cvar_number(host, COUNT_CVAR, DEFAULT_COUNT);
        let size = cvar_number(host, SIZE_CVAR, DEFAULT_SIZE);
        RotatingFile::open(
            &Path::new(&home_path).join("chatlogs").join("chat.log"),
            size,
            count,
        )
        .map_err(|error| error.to_string())
    }
}

fn player_or_unknown(host: &dyn Host, client_id: ClientId) -> PlayerInfo {
    host.player(client_id).unwrap_or_else(|| {
        PlayerInfo::new(
            client_id,
            format!("client {client_id}"),
            0,
            shinqlx_plugin_api::Team::Free,
        )
    })
}

impl Plugin for ChatLog {
    fn name(&self) -> &str {
        "chat_log"
    }

    fn init(&self, host: &dyn Host) {
        create_cvar(host, COUNT_CVAR, &DEFAULT_COUNT.to_string());
        create_cvar(host, SIZE_CVAR, &DEFAULT_SIZE.to_string());
        match Self::open(host) {
            Ok(file) => *self.file() = Some(file),
            Err(error) => {
                let _ = host.print(&format!("chat_log: {error}\n"));
                return;
            }
        }
        let started = ZonedDateTime::now()
            .strftime("%Y-%m-%d %H:%M:%S%.6f")
            .to_string();
        self.write(host, &started_line(&started));
    }

    fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        let player = player_or_unknown(host, event.client_id);
        self.write(
            host,
            &clean_text(&format!(
                "{}:{}:{} connected.",
                player.name, player.steam_id, player.ip
            )),
        );
        ConnectVerdict::Allow
    }

    fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        let player = player_or_unknown(host, event.client_id);
        self.write(
            host,
            &disconnect_line(&player.name, player.steam_id, event.reason),
        );
    }

    fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
        let player = player_or_unknown(host, event.client_id);
        self.write(
            host,
            &chat_line(&player.name, player.steam_id, event.scope, event.message),
        );
        ChatVerdict::Allow
    }

    fn command(&self, host: &dyn Host, event: &CommandEvent<'_>) {
        let player = player_or_unknown(host, event.caller);
        self.write(
            host,
            &clean_text(&format!(
                "[CMD] <{}:{}> {}",
                player.name, player.steam_id, event.message
            )),
        );
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(ChatLog::default());

#[cfg(test)]
mod chat_log_tests {
    use std::fs;
    use std::path::Path;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        ChatEvent, ChatScope, ChatVerdict, ClientId, ClientKind, CommandEvent, ConnectEvent,
        ConnectVerdict, DisconnectEvent, Host, PlayerInfo, Plugin, Team,
    };

    use super::{ChatLog, chat_line, clean_text, disconnect_line, started_line};

    #[rstest]
    #[case("plain", "plain")]
    #[case("^1red ^7white", "red white")]
    #[case("^8not a tag ^ and ^", "^8not a tag ^ and ^")]
    #[case("^^1double", "^double")]
    #[case("", "")]
    fn color_tags_are_removed_and_other_carets_stay(#[case] text: &str, #[case] expected: &str) {
        assert_eq!(clean_text(text), expected);
    }

    #[rstest]
    #[case("disconnected", "bob:7 disconnected.")]
    #[case("was kicked!", "bob:7 was kicked!")]
    #[case("timed out?", "bob:7 timed out?")]
    #[case("done.", "bob:7 done.")]
    #[case("", "bob:7 ")]
    fn a_reason_ends_with_punctuation(#[case] reason: &str, #[case] expected: &str) {
        assert_eq!(disconnect_line("^1bob", 7, reason), expected);
    }

    #[test]
    fn a_team_message_names_its_channel() {
        assert_eq!(
            chat_line("^1bob", 7, ChatScope::Everybody, "hi ^2all"),
            "<bob:7> hi all"
        );
        assert_eq!(
            chat_line("^1bob", 7, ChatScope::Team, "go"),
            "[TEAM] <bob:7> go"
        );
    }

    #[test]
    fn the_start_line_names_the_time() {
        assert_eq!(
            started_line("2026-12-27 10:00:00.000000"),
            "============================= Logger started @ 2026-12-27 10:00:00.000000 ============================="
        );
    }

    fn lines_of(path: &Path) -> Vec<String> {
        fs::read_to_string(path)
            .expect("could not read the chat log")
            .lines()
            .map(|line| {
                line.split_once("] ")
                    .expect("a line starts with its time")
                    .1
                    .to_owned()
            })
            .collect()
    }

    fn server_in(home: &Path) -> MemoryHost {
        MemoryHost::default()
            .with_cvar("fs_homepath", &home.to_string_lossy())
            .with_player(
                PlayerInfo::new(ClientId::new(1), "^1bob", 76_561_198_000_000_001, Team::Red)
                    .with_ip("192.0.2.7"),
            )
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn the_plugin_logs_what_the_players_do() {
        let home = tempfile::tempdir().expect("could not make a temporary directory");
        let host = server_in(home.path());
        let log = ChatLog::default();
        let bob = ClientId::new(1);

        log.init(&host);
        let connect = log.client_connect(&host, &ConnectEvent::new(bob, ClientKind::Human));
        let chat = log.chat(&host, &ChatEvent::new(bob, ChatScope::Team, "go ^2now"));
        log.command(&host, &CommandEvent::new(bob, "kills", "!kills now"));
        log.client_disconnect(&host, &DisconnectEvent::new(bob, "disconnected"));

        assert_eq!(connect, ConnectVerdict::Allow);
        assert_eq!(chat, ChatVerdict::Allow);
        let lines = lines_of(&home.path().join("chatlogs").join("chat.log"));
        assert!(lines[0].starts_with("============================= Logger started @ "));
        assert_eq!(
            lines[1..],
            [
                "bob:76561198000000001:192.0.2.7 connected.",
                "[TEAM] <bob:76561198000000001> go now",
                "[CMD] <bob:76561198000000001> !kills now",
                "bob:76561198000000001 disconnected.",
            ]
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn the_plugin_creates_the_cvars_of_the_python_plugin_and_keeps_those_that_are_set() {
        let home = tempfile::tempdir().expect("could not make a temporary directory");
        let host = server_in(home.path()).with_cvar("qlx_chatlogs", "5");

        ChatLog::default().init(&host);

        assert_eq!(
            [host.cvar("qlx_chatlogs"), host.cvar("qlx_chatlogsSize")],
            [Ok(Some("5".to_owned())), Ok(Some("3000000".to_owned()))]
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_player_that_is_not_there_is_logged_by_its_slot() {
        let home = tempfile::tempdir().expect("could not make a temporary directory");
        let host = server_in(home.path());
        let log = ChatLog::default();

        log.init(&host);
        log.chat(
            &host,
            &ChatEvent::new(ClientId::new(9), ChatScope::Everybody, "hi"),
        );

        let lines = lines_of(&home.path().join("chatlogs").join("chat.log"));
        assert_eq!(lines[1..], ["<client 9:0> hi"]);
    }

    #[test]
    fn without_a_home_path_the_plugin_says_so_and_logs_nothing() {
        let host = MemoryHost::default();
        let log = ChatLog::default();

        log.init(&host);
        log.chat(
            &host,
            &ChatEvent::new(ClientId::new(1), ChatScope::Everybody, "hi"),
        );
        log.command(&host, &CommandEvent::new(ClientId::new(1), "a", "!a"));

        assert_eq!(host.printed(), ["chat_log: cvar fs_homepath is not set\n"]);
        assert_eq!(log.name(), "chat_log");
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_log_that_cannot_be_opened_is_reported() {
        let home = tempfile::tempdir().expect("could not make a temporary directory");
        fs::write(home.path().join("chatlogs"), "a file").expect("could not write");
        let host = server_in(home.path());

        ChatLog::default().init(&host);

        assert_eq!(host.printed().len(), 1);
        assert!(host.printed()[0].starts_with("chat_log: "));
    }
}
