//! The message of the day of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! It greets a player who loaded into the game with the message of this server, two seconds
//! later, and has the commands of the Python plugin `motd` (`!setmotd`, `!addmotd`, `!getmotd`,
//! `!clearmotd` and the `all` variants for every server that shares the database). The messages
//! live in the database of the plugins under the keys of the Python plugin, so both read the same
//! data. It depends on `shinqlx_plugin_api` only; the server loads the file at runtime when
//! `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_motd --features export
//! cp target/release/libshinqlx_motd.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_motd
//! ```
//!
//! The cvars `qlx_motdHeader` (the line above the message) and `qlx_motdSound` (a sound that the
//! player hears with it, `0` for none) are the ones of the Python plugin, and so is the flag
//! `essentials:sounds_enabled` of a player who does not want to hear sounds.

extern crate alloc;

use alloc::sync::Arc;
use core::time::Duration;
use std::sync::OnceLock;

use shinqlx_plugin_api::{
    ClientEvent, ClientId, CommandContext, CommandOutcome, CommandSpec, Host, HostError, Plugin,
    Timers,
};

const MOTD_SET_KEY: &str = "minqlx:motd";
const SOUNDS_ENABLED_FLAG: &str = "essentials:sounds_enabled";
const SOUND_CVAR: &str = "qlx_motdSound";
const HEADER_CVAR: &str = "qlx_motdHeader";
const DEFAULT_SOUND: &str = "sound/vo/crash_new/37b_07_alt.wav";
const DEFAULT_HEADER: &str = "^6======= ^7Message of the Day ^6=======^7";
const LINE_BREAK: &str = "\\n";
const GREETING_DELAY: Duration = Duration::from_secs(2);
const MANAGER_LEVEL: i32 = 4;

fn motd_key_of(home: &str) -> String {
    format!("{MOTD_SET_KEY}:{home}")
}

fn joined_arguments(words: &[&str]) -> String {
    words.get(1..).unwrap_or_default().join(" ")
}

fn appended(existing: &str, addition: &str) -> String {
    let leading_space = if existing.len() > 2 && existing.ends_with(LINE_BREAK) {
        ""
    } else {
        " "
    };
    format!("{existing}{leading_space}{addition}")
}

fn create_cvar(host: &dyn Host, name: &str, default: &str) {
    if matches!(host.cvar(name), Ok(None)) {
        let _ = host.set_cvar(name, default);
    }
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn sound_is_playable(sound: &str) -> bool {
    !sound.is_empty() && !sound.contains("music/") && !sound.contains([';', '"', '\n', '\r'])
}

fn sounds_enabled(host: &dyn Host, steam_id: u64) -> bool {
    let key = format!("minqlx:players:{steam_id}:flags:{SOUNDS_ENABLED_FLAG}");
    host.db_get(&key)
        .ok()
        .flatten()
        .is_none_or(|value| value != "0")
}

type Operation = fn(&Server, &dyn Host, ClientId, &[&str]) -> Result<CommandOutcome, HostError>;

/// The message of the server that the plugin runs on, which is named after its home path.
#[derive(Debug)]
struct Server {
    home: String,
    key: String,
}

impl Server {
    fn new(home: String) -> Self {
        let key = motd_key_of(&home);
        Self { home, key }
    }

    fn deliver(&self, host: &dyn Host, client_id: ClientId) {
        let Ok(Some(motd)) = host.db_get(&self.key) else {
            return;
        };
        let Some(player) = host.player(client_id) else {
            return;
        };
        let sound = host
            .cvar(SOUND_CVAR)
            .ok()
            .flatten()
            .filter(|sound| sound != "0")
            .unwrap_or_default();
        if sound_is_playable(&sound) && sounds_enabled(host, player.steam_id) {
            let _ = host.send_server_command(client_id, &format!("playSound {sound}"));
        }
        Self::show(host, client_id, &motd);
    }

    fn show(host: &dyn Host, client_id: ClientId, motd: &str) {
        let header = host.cvar(HEADER_CVAR).ok().flatten().unwrap_or_default();
        for line in header.split(LINE_BREAK).chain(motd.split(LINE_BREAK)) {
            tell(host, client_id, line);
        }
    }

    fn set(
        &self,
        host: &dyn Host,
        caller: ClientId,
        words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        if words.len() < 2 {
            return Ok(CommandOutcome::Usage);
        }
        host.db_sadd(MOTD_SET_KEY, &self.home)?;
        host.db_set(&self.key, &joined_arguments(words))?;
        tell(host, caller, "The MOTD has been set.");
        Ok(CommandOutcome::StopEvent)
    }

    fn set_all(
        &self,
        host: &dyn Host,
        caller: ClientId,
        words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        let motd = joined_arguments(words);
        for home in host.db_smembers(MOTD_SET_KEY)? {
            host.db_set(&motd_key_of(&home), &motd)?;
        }
        tell(host, caller, "All MOTDs have been set.");
        Ok(CommandOutcome::StopEvent)
    }

    fn get(
        &self,
        host: &dyn Host,
        caller: ClientId,
        _words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        match host.db_get(&self.key)? {
            Some(motd) => Self::show(host, caller, &motd),
            None => tell(host, caller, "No MOTD has been set."),
        }
        Ok(CommandOutcome::StopEvent)
    }

    fn clear(
        &self,
        host: &dyn Host,
        caller: ClientId,
        _words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        let message = if host.db_delete(&self.key)? {
            "The MOTD has been cleared."
        } else {
            "No MOTD has been set."
        };
        tell(host, caller, message);
        Ok(CommandOutcome::StopEvent)
    }

    fn clear_all(
        &self,
        host: &dyn Host,
        caller: ClientId,
        _words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        for home in host.db_smembers(MOTD_SET_KEY)? {
            host.db_delete(&motd_key_of(&home))?;
        }
        tell(host, caller, "All MOTDs have been cleared.");
        Ok(CommandOutcome::StopEvent)
    }

    fn add(
        &self,
        host: &dyn Host,
        caller: ClientId,
        words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        let addition = joined_arguments(words);
        let message = match host.db_get(&self.key)?.filter(|motd| !motd.is_empty()) {
            None => {
                host.db_set(&self.key, &addition)?;
                "No MOTD was set, so a new one was made."
            }
            Some(motd) => {
                host.db_set(&self.key, &appended(&motd, &addition))?;
                "The MOTD has been updated."
            }
        };
        tell(host, caller, message);
        Ok(CommandOutcome::StopEvent)
    }

    fn add_all(
        &self,
        host: &dyn Host,
        caller: ClientId,
        words: &[&str],
    ) -> Result<CommandOutcome, HostError> {
        let addition = joined_arguments(words);
        for home in host.db_smembers(MOTD_SET_KEY)? {
            let key = motd_key_of(&home);
            let updated = match host.db_get(&key)? {
                None => addition.clone(),
                Some(motd) => appended(&motd, &addition),
            };
            host.db_set(&key, &updated)?;
        }
        tell(host, caller, "Added to all MOTDs.");
        Ok(CommandOutcome::StopEvent)
    }
}

const COMMANDS: [(&[&str], i32, &str, Operation); 7] = [
    (
        &["setmotd", "newmotd"],
        MANAGER_LEVEL,
        "<motd>",
        Server::set,
    ),
    (
        &["setmotdall", "newmotdall"],
        MANAGER_LEVEL,
        "<motd>",
        Server::set_all,
    ),
    (&["getmotd", "motd"], 0, "", Server::get),
    (
        &["clearmotd", "removemotd", "remmmotd"],
        MANAGER_LEVEL,
        "",
        Server::clear,
    ),
    (
        &["clearmotdall", "removemotdall", "remmmotdall"],
        MANAGER_LEVEL,
        "",
        Server::clear_all,
    ),
    (&["addmotd"], MANAGER_LEVEL, "<more_motd>", Server::add),
    (
        &["addmotdall"],
        MANAGER_LEVEL,
        "<more_motd>",
        Server::add_all,
    ),
];

fn register(
    host: &dyn Host,
    server: &Arc<Server>,
    names: &[&str],
    permission: i32,
    usage: &str,
    operation: Operation,
) {
    let server = Arc::clone(server);
    let handler = move |context: &CommandContext<'_>| {
        let (host, caller) = (context.host(), context.caller());
        operation(&server, host, caller, context.words()).unwrap_or_else(|_| {
            tell(host, caller, "The database did not answer.");
            CommandOutcome::StopEvent
        })
    };
    let spec = CommandSpec::new(names.iter().copied())
        .with_permission(permission)
        .with_usage(usage);
    if let Err(error) = host.register_command(spec, Arc::new(handler)) {
        let _ = host.print(&format!("motd: {error}\n"));
    }
}

/// Greets the players who joined with the message of the day of this server.
#[derive(Debug)]
pub struct Motd {
    server: OnceLock<Arc<Server>>,
    timers: Timers,
    delay: Duration,
}

impl Default for Motd {
    fn default() -> Self {
        Self::greeting_after(GREETING_DELAY)
    }
}

impl Motd {
    /// A plugin that greets a player this long after the player loaded.
    #[must_use]
    pub fn greeting_after(delay: Duration) -> Self {
        Self {
            server: OnceLock::new(),
            timers: Timers::default(),
            delay,
        }
    }
}

impl Plugin for Motd {
    fn name(&self) -> &str {
        "motd"
    }

    fn init(&self, host: &dyn Host) {
        let Ok(Some(home)) = host.cvar("fs_homepath") else {
            let _ = host.print("motd: cvar fs_homepath is not set\n");
            return;
        };
        let server = Arc::new(Server::new(home));
        if self.server.set(Arc::clone(&server)).is_err() {
            return;
        }
        for (names, permission, usage, operation) in COMMANDS {
            register(host, &server, names, permission, usage, operation);
        }
        if host.db_sadd(MOTD_SET_KEY, &server.home).is_err() {
            let _ = host.print("motd: could not register the server in the database\n");
        }
        create_cvar(host, SOUND_CVAR, DEFAULT_SOUND);
        create_cvar(host, HEADER_CVAR, DEFAULT_HEADER);
    }

    fn client_loaded(&self, _host: &dyn Host, event: &ClientEvent) {
        let Some(server) = self.server.get().map(Arc::clone) else {
            return;
        };
        let client_id = event.client_id;
        self.timers
            .after(self.delay, move |host| server.deliver(host, client_id));
    }

    fn frame(&self, host: &dyn Host) {
        self.timers.run(host);
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(Motd::default());

#[cfg(test)]
mod motd_tests {
    use core::time::Duration;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientEvent, ClientId, CommandOutcome, Host, PlayerInfo, Plugin, Team,
    };

    use super::{Motd, appended, joined_arguments};

    const HOME: &str = "/ql";
    const KEY: &str = "minqlx:motd:/ql";
    const ADMIN: ClientId = ClientId::new(1);
    const GUEST: ClientId = ClientId::new(2);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("fs_homepath", HOME)
            .with_player(PlayerInfo::new(
                ADMIN,
                "^2admin",
                76_561_198_000_000_001,
                Team::Red,
            ))
            .with_player(PlayerInfo::new(
                GUEST,
                "^1guest",
                76_561_198_000_000_002,
                Team::Blue,
            ))
    }

    fn started(host: &MemoryHost) -> Motd {
        let plugin = Motd::greeting_after(Duration::ZERO);
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn told(host: &MemoryHost, client_id: ClientId) -> Vec<String> {
        host.tells()
            .into_iter()
            .filter(|(id, _)| *id == client_id)
            .map(|(_, message)| message)
            .collect()
    }

    #[test]
    fn the_commands_are_registered_with_their_permission_levels() {
        let host = server();
        let _plugin = started(&host);

        let registered: Vec<_> = host
            .registered_commands()
            .into_iter()
            .map(|spec| (spec.names, spec.permission, spec.usage))
            .collect();

        assert_eq!(registered.len(), 7);
        assert_eq!(
            registered[0],
            (
                vec!["setmotd".to_owned(), "newmotd".to_owned()],
                4,
                "<motd>".to_owned()
            )
        );
        assert_eq!(
            registered[2],
            (
                vec!["getmotd".to_owned(), "motd".to_owned()],
                0,
                String::new()
            )
        );
    }

    #[test]
    fn the_server_is_registered_and_the_cvars_get_their_defaults() {
        let host = server();
        let _plugin = started(&host);

        assert_eq!(host.db_smembers("minqlx:motd"), Ok(vec![HOME.to_owned()]));
        assert_eq!(
            host.cvar("qlx_motdSound"),
            Ok(Some("sound/vo/crash_new/37b_07_alt.wav".to_owned()))
        );
        assert_eq!(
            host.cvar("qlx_motdHeader"),
            Ok(Some(
                "^6======= ^7Message of the Day ^6=======^7".to_owned()
            ))
        );
    }

    #[test]
    fn cvars_that_are_set_keep_their_values() {
        let host = server()
            .with_cvar("qlx_motdSound", "0")
            .with_cvar("qlx_motdHeader", "welcome");
        let _plugin = started(&host);

        assert_eq!(host.cvar("qlx_motdSound"), Ok(Some("0".to_owned())));
        assert_eq!(host.cvar("qlx_motdHeader"), Ok(Some("welcome".to_owned())));
    }

    #[test]
    fn without_a_home_path_the_plugin_says_so_and_does_nothing() {
        let host = MemoryHost::default();
        let plugin = Motd::default();

        plugin.init(&host);

        assert_eq!(host.printed(), ["motd: cvar fs_homepath is not set\n"]);
        assert_eq!(host.registered_commands().len(), 0);
    }

    #[test]
    fn a_second_start_does_not_register_the_commands_again() {
        let host = server();
        let plugin = started(&host);

        plugin.init(&host);

        assert_eq!(host.registered_commands().len(), 7);
    }

    #[test]
    fn setmotd_needs_a_text() {
        let host = server();
        let _plugin = started(&host);

        assert_eq!(
            run(&host, "!setmotd"),
            (
                CommandOutcome::Usage,
                vec!["^7Usage: ^6!setmotd <motd>".to_owned()]
            )
        );
        assert_eq!(host.text(KEY), None);
    }

    #[test]
    fn setmotd_stores_the_text_and_registers_the_server() {
        let host = server().with_member("minqlx:motd", "/other");
        let _plugin = started(&host);

        let (outcome, _) = run(&host, "!setmotd Have fun!");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(host.text(KEY), Some("Have fun!".to_owned()));
        assert_eq!(told(&host, ADMIN), ["The MOTD has been set."]);
        assert_eq!(
            host.db_smembers("minqlx:motd"),
            Ok(vec!["/other".to_owned(), "/ql".to_owned()])
        );
    }

    #[test]
    fn setmotdall_sets_the_text_for_every_registered_server() {
        let host = server()
            .with_member("minqlx:motd", "/other")
            .with_text("minqlx:motd:/other", "old");
        let _plugin = started(&host);

        run(&host, "!setmotdall New text");

        assert_eq!(host.text(KEY), Some("New text".to_owned()));
        assert_eq!(host.text("minqlx:motd:/other"), Some("New text".to_owned()));
        assert_eq!(told(&host, ADMIN), ["All MOTDs have been set."]);
    }

    #[test]
    fn getmotd_shows_the_stored_motd_below_the_header() {
        let host = server().with_text(KEY, "line one\\nline two");
        let _plugin = started(&host);

        run(&host, "!getmotd");

        assert_eq!(
            told(&host, ADMIN),
            [
                "^6======= ^7Message of the Day ^6=======^7",
                "line one",
                "line two"
            ]
        );
    }

    #[test]
    fn getmotd_without_a_motd_says_so() {
        let host = server();
        let _plugin = started(&host);

        run(&host, "!motd");

        assert_eq!(told(&host, ADMIN), ["No MOTD has been set."]);
    }

    #[test]
    fn clearmotd_removes_the_motd_when_there_is_one() {
        let host = server().with_text(KEY, "bye");
        let _plugin = started(&host);

        run(&host, "!clearmotd");
        run(&host, "!removemotd");

        assert_eq!(host.text(KEY), None);
        assert_eq!(
            told(&host, ADMIN),
            ["The MOTD has been cleared.", "No MOTD has been set."]
        );
    }

    #[test]
    fn clearmotdall_removes_the_motd_of_every_registered_server() {
        let host = server()
            .with_member("minqlx:motd", "/other")
            .with_text(KEY, "a")
            .with_text("minqlx:motd:/other", "b");
        let _plugin = started(&host);

        run(&host, "!clearmotdall");

        assert_eq!(host.text(KEY), None);
        assert_eq!(host.text("minqlx:motd:/other"), None);
        assert_eq!(told(&host, ADMIN), ["All MOTDs have been cleared."]);
    }

    #[test]
    fn addmotd_creates_or_extends_the_motd() {
        let host = server();
        let _plugin = started(&host);

        run(&host, "!addmotd first");
        run(&host, "!addmotd second");

        assert_eq!(host.text(KEY), Some("first second".to_owned()));
        assert_eq!(
            told(&host, ADMIN),
            [
                "No MOTD was set, so a new one was made.",
                "The MOTD has been updated."
            ]
        );
    }

    #[test]
    fn addmotdall_extends_existing_and_creates_missing_motds() {
        let host = server()
            .with_member("minqlx:motd", "/other")
            .with_text("minqlx:motd:/other", "old");
        let _plugin = started(&host);

        run(&host, "!addmotdall more");

        assert_eq!(host.text(KEY), Some("more".to_owned()));
        assert_eq!(host.text("minqlx:motd:/other"), Some("old more".to_owned()));
        assert_eq!(told(&host, ADMIN), ["Added to all MOTDs."]);
    }

    #[test]
    fn a_database_that_does_not_answer_is_told_to_the_caller() {
        let host = server();
        let _plugin = started(&host);
        let down = host.with_database_down();

        let (outcome, _) = run(&down, "!setmotd hello");

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(told(&down, ADMIN), ["The database did not answer."]);
    }

    #[test]
    fn a_player_who_loaded_gets_the_motd_with_a_sound() {
        let host = server().with_text(KEY, "Welcome!");
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(GUEST));
        plugin.frame(&host);

        assert_eq!(
            host.server_commands(),
            [(
                GUEST,
                "playSound sound/vo/crash_new/37b_07_alt.wav".to_owned()
            )]
        );
        assert_eq!(
            told(&host, GUEST),
            ["^6======= ^7Message of the Day ^6=======^7", "Welcome!"]
        );
    }

    #[test]
    fn the_greeting_waits_for_its_delay() {
        let host = server().with_text(KEY, "Welcome!");
        let plugin = Motd::greeting_after(Duration::from_secs(3600));
        plugin.init(&host);

        plugin.client_loaded(&host, &ClientEvent::new(GUEST));
        plugin.frame(&host);

        assert_eq!(told(&host, GUEST), Vec::<String>::new());
    }

    #[test]
    fn a_player_gets_nothing_without_a_motd() {
        let host = server();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(GUEST));
        plugin.frame(&host);

        assert_eq!(host.tells(), []);
        assert_eq!(host.server_commands(), []);
    }

    #[test]
    fn a_player_who_left_before_the_greeting_gets_nothing() {
        let host = server().with_text(KEY, "Welcome!");
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ClientId::new(7)));
        plugin.frame(&host);

        assert_eq!(host.tells(), []);
    }

    #[rstest]
    #[case("0", Some("1"), false)]
    #[case("", Some("1"), false)]
    #[case("sound/a.wav", Some("0"), false)]
    #[case("music/theme.ogg", Some("1"), false)]
    #[case("sound/a.wav;quit", Some("1"), false)]
    #[case("sound/a.wav", Some("1"), true)]
    #[case("sound/a.wav", None, true)]
    fn the_sound_plays_unless_it_is_off_or_the_player_does_not_want_it(
        #[case] sound: &str,
        #[case] flag: Option<&str>,
        #[case] plays: bool,
    ) {
        let key = "minqlx:players:76561198000000002:flags:essentials:sounds_enabled";
        let mut host = server()
            .with_text(KEY, "hi")
            .with_cvar("qlx_motdSound", sound);
        if let Some(value) = flag {
            host = host.with_text(key, value);
        }
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(GUEST));
        plugin.frame(&host);

        assert_eq!(host.server_commands().len(), usize::from(plays));
        assert_eq!(told(&host, GUEST).len(), 2);
    }

    #[test]
    fn a_database_that_is_down_greets_nobody() {
        let host = server().with_text(KEY, "hi").with_database_down();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(GUEST));
        plugin.frame(&host);

        assert_eq!(host.tells(), []);
    }

    #[rstest]
    #[case("welcome", "again", "welcome again")]
    #[case("a\\n", "b", "a\\nb")]
    #[case("\\n", "b", "\\n b")]
    #[case("", "b", " b")]
    fn a_line_break_at_the_end_needs_no_space(
        #[case] existing: &str,
        #[case] addition: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(appended(existing, addition), expected);
    }

    #[test]
    fn the_arguments_are_the_words_after_the_command() {
        assert_eq!(joined_arguments(&["!setmotd", "a", "b"]), "a b");
        assert_eq!(joined_arguments(&["!setmotd"]), "");
        assert_eq!(joined_arguments(&[]), "");
    }
}
