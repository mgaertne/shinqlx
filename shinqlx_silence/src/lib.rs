//! The silences of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! `!silence <player> <length> <unit> [reason]` mutes a player for a while, `!unsilence <player>`
//! lifts every active silence, and `!checksilence <player>` shows the silence of a player. The
//! silences live in the database of the plugins under the keys of the Python plugin `silence`, so
//! both read the same data, and they last across restarts of the server. A silenced player cannot
//! chat and cannot change the name; players with permission level 2 or more cannot be silenced. A
//! player is given by the client ID, the Steam ID or a part of the name, also of someone who left
//! lately. It depends on `shinqlx_plugin_api` only; the server loads the file at runtime when
//! `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_silence --features export
//! cp target/release/libshinqlx_silence.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_silence
//! ```

extern crate alloc;

use alloc::sync::Arc;
use core::time::Duration;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use shinqlx_plugin_api::timed::{self, Entry};
use shinqlx_plugin_api::{
    ClientCommandEvent, ClientEvent, ClientId, CommandContext, CommandHandler, CommandOutcome,
    CommandSpec, DisconnectEvent, Host, HostError, INVALID_CLIENT_ID, Plugin, RecentDepartures,
    Resolution, Target, TextVerdict, Timers, UserinfoEvent, permissions, resolve_with_departures,
};

const MINIMUM_PERMISSION_TO_BE_PROTECTED: i32 = 2;
const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";

fn silences_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:silences")
}

fn notice(silenced: &Entry) -> String {
    if silenced.reason.is_empty() {
        format!(
            "You are muted on this server until ^6{}^7.",
            silenced.expires
        )
    } else {
        format!(
            "You are muted on this server until ^6{}^7: {}",
            silenced.expires, silenced.reason
        )
    }
}

fn mute(host: &dyn Host, client_id: ClientId) {
    let _ = host.execute(&format!("mute {client_id}"));
}

fn unmute(host: &dyn Host, client_id: ClientId) {
    let _ = host.execute(&format!("unmute {client_id}"));
}

fn lifted_name(name: &str) -> &str {
    name.strip_suffix("^7").unwrap_or(name)
}

/// What the plugin knows about the silences of the players on the server.
#[derive(Debug, Default)]
struct Silences {
    silenced: Mutex<HashMap<u64, Entry>>,
    known: Mutex<HashMap<ClientId, (u64, String)>>,
    departures: RecentDepartures,
    timers: Timers,
}

impl Silences {
    fn silenced(&self) -> MutexGuard<'_, HashMap<u64, Entry>> {
        self.silenced.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn known(&self) -> MutexGuard<'_, HashMap<ClientId, (u64, String)>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn silenced_entry(&self, steam_id: u64) -> Option<Entry> {
        self.silenced().get(&steam_id).cloned()
    }

    fn loaded(&self, host: &dyn Host, event: &ClientEvent) -> Result<(), HostError> {
        let Some(player) = host.player(event.client_id) else {
            return Ok(());
        };
        self.known()
            .insert(event.client_id, (player.steam_id, player.name.clone()));
        let Some(silenced) = timed::latest_entry(host, &silences_key(player.steam_id))? else {
            return Ok(());
        };

        let message = notice(&silenced);
        self.silenced().insert(player.steam_id, silenced);
        mute(host, event.client_id);
        let _ = host.tell(event.client_id, &message);
        Ok(())
    }

    fn left(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        let remembered = self.known().remove(&event.client_id);
        let (steam_id, name) = match host.player(event.client_id) {
            Some(player) => (player.steam_id, player.name),
            None => match remembered {
                Some(known) => known,
                None => return,
            },
        };
        self.departures.remember(steam_id, &name);
        self.silenced().remove(&steam_id);
    }

    fn chat(&self, host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
        let command = event.command.to_lowercase();
        if !(command.starts_with("say ") || command.starts_with("say_team ")) {
            return TextVerdict::Pass;
        }
        let Some(player) = host.player(event.client_id) else {
            return TextVerdict::Pass;
        };
        let Some(silenced) = self.silenced_entry(player.steam_id) else {
            return TextVerdict::Pass;
        };

        if host.unix_time() < silenced.score {
            let _ = host.tell(event.client_id, &notice(&silenced));
        } else {
            self.silenced().remove(&player.steam_id);
            unmute(host, event.client_id);
            let (client_id, command) = (event.client_id, event.command.to_owned());
            self.timers.after(Duration::ZERO, move |host| {
                let _ = host.client_command(client_id, &command);
            });
        }
        TextVerdict::Swallow
    }

    fn userinfo(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
        let Some(player) = host.player(event.client_id) else {
            return TextVerdict::Pass;
        };
        if self.silenced_entry(player.steam_id).is_none()
            || !event.pairs().any(|(key, _)| key == "name")
        {
            return TextVerdict::Pass;
        }
        TextVerdict::Replace(format!("\\name\\{}", lifted_name(&player.name)))
    }

    fn target(&self, context: &CommandContext<'_>) -> Result<Target, CommandOutcome> {
        let Some(text) = context.words().get(1) else {
            return Err(CommandOutcome::Usage);
        };
        match resolve_with_departures(context.host(), context.caller(), text, &self.departures) {
            Resolution::Target(target) => Ok(target),
            Resolution::UnknownClientId => {
                context.reply(INVALID_CLIENT_ID);
                Err(CommandOutcome::Done)
            }
            _ => Err(CommandOutcome::StopAll),
        }
    }

    fn silence(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        let words = context.words();
        if words.len() < 4 {
            return Ok(CommandOutcome::Usage);
        }
        let target = match self.target(context) {
            Ok(target) => target,
            Err(outcome) => return Ok(outcome),
        };
        let (host, name) = (context.host(), target.display_name());

        if permissions::level_of(host, target.steam_id())? >= MINIMUM_PERMISSION_TO_BE_PROTECTED {
            context.reply(&format!(
                "^6{name}^7 has permission level {MINIMUM_PERMISSION_TO_BE_PROTECTED} or more \
                and cannot be silenced."
            ));
            return Ok(CommandOutcome::Done);
        }
        let Some(seconds) = timed::length_in_seconds(&format!("{} {}", words[2], words[3])) else {
            return Ok(CommandOutcome::Usage);
        };

        let issued_by = host
            .player(context.caller())
            .map_or(0, |player| player.steam_id);
        let silenced = timed::store_entry(
            host,
            &silences_key(target.steam_id()),
            issued_by,
            seconds,
            &words[4..].join(" "),
        )?;

        let expires = silenced.expires.clone();
        if let Some(player) = target.player() {
            self.silenced().insert(target.steam_id(), silenced);
            mute(host, player.client_id);
        }
        context.reply(&format!(
            "^6{name} ^7has been silenced. Silence expires on ^6{expires}^7."
        ));
        Ok(CommandOutcome::Done)
    }

    fn unsilence(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        let target = match self.target(context) {
            Ok(target) => target,
            Err(outcome) => return Ok(outcome),
        };
        let (host, name) = (context.host(), target.display_name());

        let key = silences_key(target.steam_id());
        let silences = timed::active_entries(host, &key)?;
        if silences.is_empty() {
            context.reply(&format!("No active silences on ^6{name}^7 found."));
            return Ok(CommandOutcome::Done);
        }
        timed::revoke_entries(host, &key, &silences)?;

        self.silenced().remove(&target.steam_id());
        if let Some(player) = target.player() {
            unmute(host, player.client_id);
        }
        context.reply(&format!("^6{name}^7 has been unsilenced."));
        Ok(CommandOutcome::Done)
    }

    fn check(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        let target = match self.target(context) {
            Ok(target) => target,
            Err(outcome) => return Ok(outcome),
        };
        let name = target.display_name();

        let key = silences_key(target.steam_id());
        let message = match timed::latest_entry(context.host(), &key)? {
            Some(silenced) if silenced.reason.is_empty() => {
                format!("^6{name}^7 is silenced until ^6{}^7.", silenced.expires)
            }
            Some(silenced) => format!(
                "^6{name}^7 is silenced until ^6{}^7 for the following reason:^6 {}",
                silenced.expires, silenced.reason
            ),
            None => format!("^6{name} ^7is not silenced."),
        };
        context.reply(&message);
        Ok(CommandOutcome::Done)
    }
}

fn answered(
    context: &CommandContext<'_>,
    command: impl FnOnce(&CommandContext<'_>) -> Result<CommandOutcome, HostError>,
) -> CommandOutcome {
    command(context).unwrap_or_else(|_| {
        context.reply(DATABASE_DID_NOT_ANSWER);
        CommandOutcome::StopAll
    })
}

/// Mutes players for a while, also across restarts of the server.
#[derive(Debug, Default)]
pub struct Silence {
    silences: Arc<Silences>,
}

impl Plugin for Silence {
    fn name(&self) -> &str {
        "silence"
    }

    fn init(&self, host: &dyn Host) {
        let silences = || Arc::clone(&self.silences);
        let (silence, unsilence, check) = (silences(), silences(), silences());
        let commands: [(CommandSpec, Arc<dyn CommandHandler>); 3] = [
            (
                CommandSpec::new(["silence"])
                    .with_permission(2)
                    .with_usage("<id> <length> seconds|minutes|hours|days|... [reason]"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| silence.silence(context))
                }),
            ),
            (
                CommandSpec::new(["unsilence"])
                    .with_permission(2)
                    .with_usage("<id>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| unsilence.unsilence(context))
                }),
            ),
            (
                CommandSpec::new(["checksilence"]).with_usage("<id>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| check.check(context))
                }),
            ),
        ];
        for (spec, handler) in commands {
            if let Err(error) = host.register_command(spec, handler) {
                let _ = host.print(&format!("silence: {error}\n"));
            }
        }
    }

    fn client_loaded(&self, host: &dyn Host, event: &ClientEvent) {
        if let Err(error) = self.silences.loaded(host, event) {
            let _ = host.print(&format!("silence: {error}\n"));
        }
    }

    fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        self.silences.left(host, event);
    }

    fn client_command(&self, host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
        self.silences.chat(host, event)
    }

    fn userinfo(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
        self.silences.userinfo(host, event)
    }

    fn frame(&self, host: &dyn Host) {
        self.silences.timers.run(host);
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(Silence::default());

#[cfg(test)]
mod silence_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientCommandEvent, ClientEvent, ClientId, CommandOutcome, DisconnectEvent,
        PlayerInfo, Plugin, Team, TextVerdict, UserinfoEvent, timed,
    };

    use super::Silence;

    const ADMIN: u64 = 76_561_198_000_000_001;
    const ADA: u64 = 76_561_198_000_000_002;
    const BOB: u64 = 76_561_198_000_000_003;
    const ADMIN_SLOT: ClientId = ClientId::new(1);
    const ADA_SLOT: ClientId = ClientId::new(2);
    const ADA_KEY: &str = "minqlx:players:76561198000000002:silences";

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_cvar("qlx_owner", "42")
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Red))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue))
            .with_text("minqlx:players:76561198000000001:permission", "5")
    }

    fn started(host: &MemoryHost) -> Silence {
        let plugin = Silence::default();
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN_SLOT, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn say(plugin: &Silence, host: &MemoryHost, client_id: ClientId, text: &str) -> TextVerdict {
        plugin.client_command(host, &ClientCommandEvent::new(client_id, text))
    }

    fn silence_ada(host: &MemoryHost, length: &str) -> Vec<String> {
        run(host, &format!("!silence 2 {length} spamming")).1
    }

    #[test]
    fn the_plugin_registers_its_three_commands() {
        let host = server();
        started(&host);

        assert_eq!(
            host.registered_commands()
                .iter()
                .map(|spec| (spec.names[0].as_str(), spec.permission))
                .collect::<Vec<_>>(),
            [("silence", 2), ("unsilence", 2), ("checksilence", 0)]
        );
    }

    #[test]
    fn a_connected_player_is_silenced_and_muted() {
        let host = server();
        let plugin = started(&host);

        let replies = silence_ada(&host, "5 minutes");

        assert_eq!(replies.len(), 1);
        assert!(
            replies[0].starts_with("^6^3Ada ^7has been silenced. Silence expires on ^6"),
            "{}",
            replies[0]
        );
        assert_eq!(host.executed(), ["mute 2"]);
        assert_eq!(
            host.field(&format!("{ADA_KEY}:0"), "reason"),
            Some("spamming".to_owned())
        );
        assert_eq!(
            host.field(&format!("{ADA_KEY}:0"), "issued_by"),
            Some(ADMIN.to_string())
        );
        assert_eq!(
            say(&plugin, &host, ADA_SLOT, "say hi"),
            TextVerdict::Swallow
        );
    }

    #[test]
    fn a_silenced_player_hears_the_notice_for_every_message() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");

        say(&plugin, &host, ADA_SLOT, "say_team hi");

        let told = host.tells();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0, ADA_SLOT);
        assert!(
            told[0]
                .1
                .starts_with("You are muted on this server until ^6")
        );
        assert!(told[0].1.ends_with("^7: spamming"));
    }

    #[test]
    fn other_commands_of_a_silenced_player_pass() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");

        assert_eq!(say(&plugin, &host, ADA_SLOT, "team red"), TextVerdict::Pass);
        assert_eq!(say(&plugin, &host, ADA_SLOT, "sayhello"), TextVerdict::Pass);
        assert_eq!(
            say(&plugin, &host, ClientId::new(9), "say hi"),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_player_who_is_not_silenced_can_chat() {
        let host = server();
        let plugin = started(&host);

        assert_eq!(say(&plugin, &host, ADA_SLOT, "say hi"), TextVerdict::Pass);
    }

    #[test]
    fn an_expired_silence_is_lifted_and_the_message_is_sent_again_in_the_next_frame() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");
        plugin
            .silences
            .silenced()
            .insert(ADA, timed::Entry::new("2000-01-01 00:00:00", 1.0, "old"));

        let verdict = say(&plugin, &host, ADA_SLOT, "say hi there");

        assert_eq!(verdict, TextVerdict::Swallow);
        assert_eq!(host.executed(), ["mute 2", "unmute 2"]);
        assert_eq!(host.client_commands(), []);
        plugin.frame(&host);
        assert_eq!(
            host.client_commands(),
            [(ADA_SLOT, "say hi there".to_owned())]
        );
        assert_eq!(
            say(&plugin, &host, ADA_SLOT, "say hi there"),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_silenced_player_cannot_change_the_name() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");

        let verdict = plugin.userinfo(
            &host,
            &UserinfoEvent::new(ADA_SLOT, "\\name\\Mallory\\rate\\25000"),
        );

        assert_eq!(verdict, TextVerdict::Replace("\\name\\^3Ada".to_owned()));
        assert_eq!(
            plugin.userinfo(&host, &UserinfoEvent::new(ADA_SLOT, "\\rate\\25000")),
            TextVerdict::Pass
        );
        assert_eq!(
            plugin.userinfo(&host, &UserinfoEvent::new(ADMIN_SLOT, "\\name\\Boss")),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_silenced_player_who_loads_the_map_is_muted_and_told() {
        let host = server();
        timed::store_entry(&host, ADA_KEY, ADMIN, 600.0, "").expect("the entry should be stored");
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ADA_SLOT));

        assert_eq!(host.executed(), ["mute 2"]);
        assert!(
            host.tells()[0]
                .1
                .starts_with("You are muted on this server until ^6")
        );
        assert!(host.tells()[0].1.ends_with("^7."));
        assert_eq!(
            say(&plugin, &host, ADA_SLOT, "say hi"),
            TextVerdict::Swallow
        );
    }

    #[test]
    fn a_player_without_a_silence_is_left_alone_when_loading() {
        let host = server();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ADA_SLOT));

        assert_eq!(host.executed(), Vec::<String>::new());
        assert_eq!(host.tells(), []);
    }

    #[test]
    fn leaving_forgets_the_silence() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");

        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "bye"));

        assert_eq!(say(&plugin, &host, ADA_SLOT, "say hi"), TextVerdict::Pass);
    }

    #[test]
    fn a_player_who_left_lately_is_silenced_by_name() {
        let host = server();
        let plugin = started(&host);
        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "bye"));
        let host = MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Red))
            .with_text("minqlx:players:76561198000000001:permission", "5");
        plugin.init(&host);

        let (_, replies) = run(&host, "!silence ada 1 hour flooding");

        assert_eq!(replies.len(), 1);
        assert!(
            replies[0].contains(&format!("^3Ada^7 (^6{ADA}^7)")),
            "{}",
            replies[0]
        );
        assert!(host.executed().is_empty());
        assert!(
            timed::latest_entry(&host, ADA_KEY)
                .expect("the entry should be read")
                .is_some()
        );
    }

    #[test]
    fn someone_offline_is_silenced_by_steam_id_without_a_mute() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, &format!("!silence {BOB} 1 day"));

        assert!(replies[0].starts_with(&format!("^6{BOB} ^7has been silenced.")));
        assert!(host.executed().is_empty());
        assert!(
            timed::latest_entry(&host, &format!("minqlx:players:{BOB}:silences"))
                .expect("the entry should be read")
                .is_some()
        );
    }

    #[test]
    fn a_player_with_permission_level_two_cannot_be_silenced() {
        let host = server().with_text("minqlx:players:76561198000000002:permission", "2");
        started(&host);

        let (_, replies) = run(&host, "!silence 2 1 hour");

        assert_eq!(
            replies,
            ["^6^3Ada^7 has permission level 2 or more and cannot be silenced."]
        );
        assert_eq!(timed::latest_entry(&host, ADA_KEY), Ok(None));
    }

    #[test]
    fn the_owner_cannot_be_silenced() {
        let host = server().with_cvar("qlx_owner", &ADA.to_string());
        started(&host);

        let (_, replies) = run(&host, "!silence 2 1 hour");

        assert!(replies[0].ends_with("cannot be silenced."));
    }

    #[rstest]
    #[case("!silence")]
    #[case("!silence 2")]
    #[case("!silence 2 5")]
    #[case("!silence 2 five minutes")]
    #[case("!silence 2 0 minutes")]
    #[case("!silence 2 5 parsecs")]
    #[case("!unsilence")]
    #[case("!checksilence")]
    fn a_call_that_is_not_right_asks_for_the_usage(#[case] message: &str) {
        let host = server();
        started(&host);

        let (outcome, _) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Usage);
        assert_eq!(timed::latest_entry(&host, ADA_KEY), Ok(None));
    }

    #[rstest]
    #[case("!silence 30 5 minutes")]
    #[case("!unsilence 30")]
    #[case("!checksilence 30")]
    fn a_slot_nobody_is_in_is_refused(#[case] message: &str) {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, message);

        assert_eq!(
            replies,
            ["Invalid client ID. Use either a client ID or a SteamID64."]
        );
    }

    #[test]
    fn a_name_that_matches_nobody_stops_the_command_and_is_told_to_the_caller() {
        let host = server();
        started(&host);

        let (outcome, replies) = run(&host, "!silence nobody 5 minutes");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, Vec::<String>::new());
        assert_eq!(
            host.tells()[0].1,
            "Sorry, but no players matched your tokens: nobody."
        );
    }

    #[test]
    fn a_silence_is_lifted_and_the_player_is_unmuted() {
        let host = server();
        let plugin = started(&host);
        silence_ada(&host, "5 minutes");

        let (_, replies) = run(&host, "!unsilence 2");

        assert_eq!(replies, ["^6^3Ada^7 has been unsilenced."]);
        assert_eq!(host.executed(), ["mute 2", "unmute 2"]);
        assert_eq!(say(&plugin, &host, ADA_SLOT, "say hi"), TextVerdict::Pass);
        assert_eq!(timed::latest_entry(&host, ADA_KEY), Ok(None));
    }

    #[test]
    fn unsilence_without_an_active_silence_says_so() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, "!unsilence 2");

        assert_eq!(replies, ["No active silences on ^6^3Ada^7 found."]);
        assert!(host.executed().is_empty());
    }

    #[test]
    fn checksilence_reports_the_state_of_a_player() {
        let host = server();
        started(&host);

        let (_, before) = run(&host, "!checksilence 2");
        silence_ada(&host, "5 minutes");
        let (_, with_reason) = run(&host, "!checksilence 2");
        run(&host, "!unsilence 2");
        timed::store_entry(&host, ADA_KEY, ADMIN, 600.0, "").expect("the entry should be stored");
        let (_, without_reason) = run(&host, "!checksilence 2");

        assert_eq!(before, ["^6^3Ada ^7is not silenced."]);
        assert!(with_reason[0].starts_with("^6^3Ada^7 is silenced until ^6"));
        assert!(with_reason[0].ends_with("^7 for the following reason:^6 spamming"));
        assert!(without_reason[0].starts_with("^6^3Ada^7 is silenced until ^6"));
        assert!(without_reason[0].ends_with("^7."));
    }

    #[test]
    fn a_database_that_does_not_answer_is_told_to_the_caller() {
        let host = server().with_database_down();
        started(&host);

        let (outcome, replies) = run(&host, "!silence 2 5 minutes");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, ["The database did not answer."]);
    }

    #[test]
    fn a_database_that_does_not_answer_while_loading_is_logged() {
        let host = server().with_database_down();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ADA_SLOT));

        assert_eq!(host.printed(), ["silence: the database did not answer\n"]);
    }
}
