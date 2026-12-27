//! The permission levels of shinqlx as a plugin in Rust that is built as a library of its own.
//!
//! `!setperm <player> <level>` gives a player a level from 0 to 5, `!getperm <player>` shows the
//! level of a player, and `!myperm` shows the own one. The levels live in the database of the
//! plugins under the key of the Python plugin `permission`, so both read the same data. The owner of
//! the server, `qlx_owner`, always has level 5. A player is given by the client ID, the Steam ID or
//! a part of the name; `!getperm` also finds players who are not on the server by the names the
//! database knows them by, and shows the answer to the caller as a private message once the search
//! is done. It depends on `shinqlx_plugin_api` only; the server loads the file at runtime when
//! `qlx_rustPlugins` names it.
//!
//! ```text
//! cargo build --release -p shinqlx_permission --features export
//! cp target/release/libshinqlx_permission.so <working directory of the server>/shinqlx-rust-plugins/
//! +set qlx_rustPlugins shinqlx_permission
//! ```

extern crate alloc;

use alloc::sync::Arc;

use shinqlx_plugin_api::{
    Channel, ClientId, CommandContext, CommandHandler, CommandOutcome, CommandSpec, Host,
    HostError, INVALID_CLIENT_ID, NameSearches, OWNER_LEVEL, Plugin, Resolution, SearchRunning,
    Target, matches_no_connected_player, resolve, tell_candidates,
};

const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";
const SEARCH_RUNNING: &str = "Another search for a name is still running, please try again.";
const SEARCH_FAILED: &str = "The search for the name failed, see the log of the server.";

fn permission_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:permission")
}

fn owner(host: &dyn Host) -> Option<u64> {
    host.cvar("qlx_owner")
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse().ok())
}

fn level_of(host: &dyn Host, steam_id: u64) -> Result<i32, HostError> {
    if owner(host) == Some(steam_id) {
        return Ok(OWNER_LEVEL);
    }
    let Some(stored) = host.get(&permission_key(steam_id))? else {
        return Ok(0);
    };
    Ok(stored.trim().parse().unwrap_or_else(|_| {
        let _ = host.print(&format!(
            "permission: the level of {steam_id} is not a number: {stored}\n"
        ));
        0
    }))
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn describe(host: &dyn Host, target: &Target) -> Result<String, HostError> {
    if owner(host) == Some(target.steam_id()) {
        return Ok("That's my master.".to_owned());
    }
    Ok(format!(
        "^6{}^7 has permission level ^6{}^7.",
        target.display_name(),
        level_of(host, target.steam_id())?
    ))
}

fn set_permission(context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
    let words = context.words();
    if words.len() < 3 {
        return Ok(CommandOutcome::Usage);
    }
    let target = match resolve(context.host(), context.caller(), words[1]) {
        Resolution::Target(target) => target,
        Resolution::UnknownClientId => {
            context.reply(INVALID_CLIENT_ID);
            return Ok(CommandOutcome::Done);
        }
        _ => return Ok(CommandOutcome::StopAll),
    };
    let Some(level) = words[2]
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|level| (0..=OWNER_LEVEL).contains(level))
    else {
        context.reply("Invalid permission level. Use a level between 0 and 5.");
        return Ok(CommandOutcome::Done);
    };

    context
        .host()
        .set(&permission_key(target.steam_id()), &level.to_string())?;
    context.reply(&format!(
        "^6{}^7 was given permission level ^6{level}^7.",
        target.display_name()
    ));
    Ok(CommandOutcome::Done)
}

fn my_permission(context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
    let host = context.host();
    let Some(player) = host.player(context.caller()) else {
        return Ok(CommandOutcome::StopAll);
    };
    if owner(host) == Some(player.steam_id) {
        context.reply("You can do anything to me, master.");
    } else {
        context.reply(&format!(
            "You have permission level ^6{}^7.",
            level_of(host, player.steam_id)?
        ));
    }
    Ok(CommandOutcome::Done)
}

/// What the caller learns about the player that a name found in the database stands for.
fn tell_found(
    host: &dyn Host,
    caller: ClientId,
    text: &str,
    result: Result<Vec<shinqlx_plugin_api::Candidate>, HostError>,
) -> Result<(), HostError> {
    let mut candidates = match result {
        Ok(candidates) => candidates,
        Err(error) => {
            tell(host, caller, SEARCH_FAILED);
            host.print(&format!("permission: {error}\n"))?;
            return Ok(());
        }
    };
    if candidates.len() > 1 {
        tell_candidates(host, caller, text, &candidates);
        return Ok(());
    }
    let Some(candidate) = candidates.pop() else {
        tell(
            host,
            caller,
            &format!("Sorry, but no players matched your tokens: {text}."),
        );
        return Ok(());
    };
    tell(host, caller, &describe(host, &candidate.into_target(host))?);
    Ok(())
}

fn get_permission(
    searches: &NameSearches,
    context: &CommandContext<'_>,
) -> Result<CommandOutcome, HostError> {
    let (host, caller) = (context.host(), context.caller());
    let Some(text) = context.words().get(1).map(|text| text.trim().to_owned()) else {
        return Ok(CommandOutcome::Usage);
    };

    if !matches_no_connected_player(host, &text) {
        match resolve(host, caller, &text) {
            Resolution::Target(target) => context.reply(&describe(host, &target)?),
            Resolution::UnknownClientId => context.reply(INVALID_CLIENT_ID),
            _ => return Ok(CommandOutcome::StopAll),
        }
        return Ok(CommandOutcome::Done);
    }

    let asked = text.clone();
    let started = searches.find(&text, move |host, result| {
        if tell_found(host, caller, &asked, result).is_err() {
            tell(host, caller, DATABASE_DID_NOT_ANSWER);
        }
    });
    if started == Err(SearchRunning) {
        tell(host, caller, SEARCH_RUNNING);
        return Ok(CommandOutcome::StopAll);
    }
    Ok(CommandOutcome::Done)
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

/// Gives players permission levels and shows them.
#[derive(Debug, Default)]
pub struct Permission {
    searches: Arc<NameSearches>,
}

impl Plugin for Permission {
    fn name(&self) -> &str {
        "permission"
    }

    fn init(&self, host: &dyn Host) {
        let searches = Arc::clone(&self.searches);
        let commands = [
            (
                CommandSpec::new(["setperm"])
                    .with_permission(OWNER_LEVEL)
                    .with_usage("<id> <level>"),
                Arc::new(|context: &CommandContext<'_>| answered(context, set_permission))
                    as Arc<dyn CommandHandler>,
            ),
            (
                CommandSpec::new(["getperm"])
                    .with_permission(OWNER_LEVEL)
                    .with_usage("<id>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| get_permission(&searches, context))
                }),
            ),
            (
                CommandSpec::new(["myperm"]).with_channels([
                    Channel::Chat,
                    Channel::RedTeamChat,
                    Channel::BlueTeamChat,
                    Channel::SpectatorChat,
                    Channel::FreeChat,
                    Channel::ClientCommand,
                ]),
                Arc::new(|context: &CommandContext<'_>| answered(context, my_permission)),
            ),
        ];
        for (spec, handler) in commands {
            if let Err(error) = host.register_command(spec, handler) {
                let _ = host.print(&format!("permission: {error}\n"));
            }
        }
    }

    fn frame(&self, host: &dyn Host) {
        self.searches.frame(host);
    }
}

#[cfg(feature = "export")]
shinqlx_plugin_api::export_plugin!(Permission::default());

#[cfg(test)]
mod permission_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{Channel, ClientId, CommandOutcome, PlayerInfo, Plugin, Team};

    use super::Permission;

    const OWNER: u64 = 76_561_198_000_000_001;
    const ADA: u64 = 76_561_198_000_000_002;
    const CALLER: ClientId = ClientId::new(1);
    const ADA_SLOT: ClientId = ClientId::new(2);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_cvar("qlx_owner", &OWNER.to_string())
            .with_player(PlayerInfo::new(CALLER, "Boss", OWNER, Team::Red))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue))
    }

    fn started(host: &MemoryHost) -> Permission {
        let plugin = Permission::default();
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, channel: Channel, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(CALLER, channel, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    #[test]
    fn the_plugin_registers_its_three_commands() {
        let host = server();
        started(&host);

        let commands = host.registered_commands();

        assert_eq!(
            commands
                .iter()
                .map(|spec| (spec.names[0].as_str(), spec.permission))
                .collect::<Vec<_>>(),
            [("setperm", 5), ("getperm", 5), ("myperm", 0)]
        );
    }

    #[test]
    fn a_level_is_given_to_a_player_and_read_again() {
        let host = server();
        started(&host);

        let (outcome, replies) = run(&host, Channel::Chat, "!setperm 2 3");
        let (_, shown) = run(&host, Channel::Chat, "!getperm ada");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, ["^6^3Ada^7 was given permission level ^63^7."]);
        assert_eq!(
            host.text("minqlx:players:76561198000000002:permission"),
            Some("3".to_owned())
        );
        assert_eq!(shown, ["^6^3Ada^7 has permission level ^63^7."]);
    }

    #[test]
    fn a_player_without_a_level_has_level_zero() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, Channel::Chat, "!getperm 2");

        assert_eq!(replies, ["^6^3Ada^7 has permission level ^60^7."]);
    }

    #[test]
    fn a_player_can_be_given_a_level_by_steam_id() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, Channel::Chat, "!setperm 76561198000000009 2");

        assert_eq!(
            replies,
            ["^676561198000000009^7 was given permission level ^62^7."]
        );
        assert_eq!(
            host.text("minqlx:players:76561198000000009:permission"),
            Some("2".to_owned())
        );
    }

    #[rstest]
    #[case("!setperm 2 6")]
    #[case("!setperm 2 -1")]
    #[case("!setperm 2 many")]
    fn a_level_outside_zero_to_five_is_refused(#[case] message: &str) {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, Channel::Chat, message);

        assert_eq!(
            replies,
            ["Invalid permission level. Use a level between 0 and 5."]
        );
        assert_eq!(
            host.text("minqlx:players:76561198000000002:permission"),
            None
        );
    }

    #[rstest]
    #[case("!setperm")]
    #[case("!setperm 2")]
    #[case("!getperm")]
    fn a_missing_word_shows_the_usage(#[case] message: &str) {
        let host = server();
        started(&host);

        let (outcome, _) = run(&host, Channel::Chat, message);

        assert_eq!(outcome, CommandOutcome::Usage);
    }

    #[test]
    fn a_slot_nobody_is_in_is_refused() {
        let host = server();
        started(&host);

        let (_, set) = run(&host, Channel::Chat, "!setperm 30 2");
        let (_, get) = run(&host, Channel::Chat, "!getperm 30");

        let invalid = "Invalid client ID. Use either a client ID or a SteamID64.";
        assert_eq!(set, [invalid]);
        assert_eq!(get, [invalid]);
    }

    #[test]
    fn a_name_nobody_has_is_told_to_the_caller() {
        let host = server();
        started(&host);

        let (outcome, replies) = run(&host, Channel::Chat, "!setperm nobody 2");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, Vec::<String>::new());
        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "Sorry, but no players matched your tokens: nobody.".to_owned()
            )]
        );
    }

    #[test]
    fn the_owner_is_the_master() {
        let host = server();
        started(&host);

        let (_, mine) = run(&host, Channel::Chat, "!myperm");
        let (_, theirs) = run(&host, Channel::Chat, "!getperm 1");

        assert_eq!(mine, ["You can do anything to me, master."]);
        assert_eq!(theirs, ["That's my master."]);
    }

    #[test]
    fn a_player_sees_the_own_level() {
        let host = server()
            .with_cvar("qlx_owner", "42")
            .with_text("minqlx:players:76561198000000001:permission", "4");
        started(&host);

        let (_, replies) = run(&host, Channel::FreeChat, "!myperm");

        assert_eq!(replies, ["You have permission level ^64^7."]);
    }

    #[test]
    fn a_level_that_is_not_a_number_counts_as_zero_and_is_logged() {
        let host = server().with_text("minqlx:players:76561198000000002:permission", "high");
        started(&host);

        let (_, replies) = run(&host, Channel::Chat, "!getperm 2");

        assert_eq!(replies, ["^6^3Ada^7 has permission level ^60^7."]);
        assert_eq!(
            host.printed(),
            ["permission: the level of 76561198000000002 is not a number: high\n"]
        );
    }

    #[test]
    fn myperm_does_not_run_in_the_console() {
        let host = server();
        started(&host);

        assert!(
            host.run_command(CALLER, Channel::Console, "!myperm")
                .is_none()
        );
    }

    #[test]
    fn a_database_that_does_not_answer_is_told_to_the_caller() {
        let host = server().with_database_down();
        started(&host);

        let (outcome, replies) = run(&host, Channel::Chat, "!setperm 2 3");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, ["The database did not answer."]);
    }

    fn known_players() -> MemoryHost {
        server()
            .with_member("minqlx:players", "76561198000000010")
            .with_member("minqlx:players", "76561198000000011")
            .with_item("minqlx:players:76561198000000010", "^5Zed")
            .with_item("minqlx:players:76561198000000011", "Zeta")
            .with_text("minqlx:players:76561198000000010:permission", "2")
    }

    fn frames(plugin: &Permission, host: &MemoryHost, count: usize) {
        (0..count).for_each(|_| plugin.frame(host));
    }

    #[test]
    fn a_player_who_is_gone_is_found_by_name_in_the_database() {
        let host = known_players();
        let plugin = started(&host);

        let (outcome, replies) = run(&host, Channel::Chat, "!getperm zed");
        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, Vec::<String>::new());
        frames(&plugin, &host, 3);

        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "^6^5Zed^7 (^676561198000000010^7)^7 has permission level ^62^7.".to_owned()
            )]
        );
    }

    #[test]
    fn several_players_who_are_gone_are_listed() {
        let host = known_players();
        let plugin = started(&host);

        run(&host, Channel::Chat, "!getperm ze");
        frames(&plugin, &host, 3);

        let told = host.tells();
        assert_eq!(told[0].1, "A total of ^62^7 players matched for ze:");
        assert_eq!(
            told[1].1,
            "  76561198000000010^6:^7 ^5Zed\n  76561198000000011^6:^7 Zeta"
        );
    }

    #[test]
    fn a_name_that_nobody_had_is_told_to_the_caller() {
        let host = known_players();
        let plugin = started(&host);

        run(&host, Channel::Chat, "!getperm nobody");
        frames(&plugin, &host, 3);

        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "Sorry, but no players matched your tokens: nobody.".to_owned()
            )]
        );
    }

    #[test]
    fn a_second_search_is_refused_while_the_first_one_runs() {
        let host = known_players();
        let plugin = started(&host);

        run(&host, Channel::Chat, "!getperm zed");
        let (outcome, _) = run(&host, Channel::Chat, "!getperm zeta");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "Another search for a name is still running, please try again.".to_owned()
            )]
        );
        frames(&plugin, &host, 3);
    }

    #[test]
    fn a_search_that_fails_is_told_to_the_caller_and_logged() {
        let host = known_players().with_database_down();
        let plugin = started(&host);

        run(&host, Channel::Chat, "!getperm zed");
        frames(&plugin, &host, 3);

        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "The search for the name failed, see the log of the server.".to_owned()
            )]
        );
        assert_eq!(
            host.printed(),
            ["permission: the database did not answer\n"]
        );
    }
}
