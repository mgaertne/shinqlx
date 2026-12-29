//! The everyday commands of the admins and the bookkeeping of the players, the plugin `essentials`.
//!
//! This part keeps track of the players: when a player connects, the plugin remembers the IP
//! address and the names the player used, and when a player leaves, the time they were seen last.
//! `!id [name ...]` shows the client IDs, `!players` the table of the players, `!disconnects` who
//! left lately, `!commands` which commands were run lately, `!seen <player>` when somebody was on
//! the server, and `!time [offset]` the time of the day. The data lives in the database of the
//! plugins under the keys of the Python plugin `essentials`, so both read the same data.

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use jiff::fmt::strtime;
use jiff::tz::{Offset, TimeZone};
use shinqlx_plugin_api::timed::whole_seconds;
use shinqlx_plugin_api::{
    ClientId, ClientKind, CommandContext, CommandEvent, CommandOutcome, CommandSpec, ConnectEvent,
    ConnectVerdict, DisconnectEvent, Host, HostError, Lookup, NameSearches, PlayerInfo, Plugin,
    Target, Verdict, VoteCalledEvent, clean_text, find_connected, permissions, with_known_player,
};

use self::actions::Command;
use super::answers::{answered, tell_privately};
use super::host_ext::HostExt;

mod actions;
mod database;
mod help;
mod rcon;
mod sounds;
mod votes;

const DATETIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";
const TIME_FORMAT: &str = "%H:%M:%S";
const RECENT_COMMANDS: usize = 11;
const RECENT_DISCONNECTS: usize = 10;
const LAST_KNOWN_NAME_INDEX: i64 = 19;

#[derive(Debug, Clone)]
struct Departure {
    name: String,
    steam_id: u64,
    at: f64,
}

#[derive(Debug, Default)]
struct Bookkeeping {
    recent_commands: Mutex<VecDeque<(String, String)>>,
    recent_disconnects: Mutex<VecDeque<Departure>>,
    searches: NameSearches,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn command_prefix(host: &dyn Host) -> String {
    host.cvar("qlx_commandPrefix")
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn player_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}")
}

fn last_seen_key(steam_id: u64) -> String {
    format!("{}:last_seen", player_key(steam_id))
}

fn remember_player(host: &dyn Host, player: &PlayerInfo) -> Result<(), HostError> {
    let base_key = player_key(player.steam_id);
    let steam_id = player.steam_id.to_string();

    if !player.ip.is_empty() {
        host.sadd("minqlx:ips", &player.ip)?;
        host.sadd(&format!("minqlx:ips:{}", player.ip), &steam_id)?;
        host.sadd(&format!("{base_key}:ips"), &player.ip)?;
    }

    if !host.exists(&base_key)? {
        host.lpush(&base_key, &player.name)?;
        host.sadd("minqlx:players", &steam_id)?;
        return Ok(());
    }

    let clean_name = clean_text(&player.name);
    let is_known = host
        .lrange(&base_key, 0, -1)?
        .iter()
        .any(|known| clean_text(known) == clean_name);
    if !is_known {
        host.lpush(&base_key, &player.name)?;
        host.ltrim(&base_key, 0, LAST_KNOWN_NAME_INDEX)?;
    }
    Ok(())
}

fn listing(players: &[PlayerInfo]) -> String {
    players
        .iter()
        .map(|player| format!("  {}^6:^7 {}", player.client_id, player.name))
        .collect::<Vec<_>>()
        .join("\n")
}

fn matching_players(host: &dyn Host, words: &[&str]) -> Vec<PlayerInfo> {
    let mut found: Vec<PlayerInfo> = Vec::new();
    for word in words {
        let with_steam_id = word
            .parse::<u64>()
            .ok()
            .and_then(|steam_id| host.players().into_iter().find(|p| p.steam_id == steam_id));
        let matches = match (with_steam_id, find_connected(host, word)) {
            (Some(player), _) | (None, Lookup::Found(player)) => vec![player],
            (None, Lookup::Ambiguous(players)) => players,
            _ => Vec::new(),
        };
        for player in matches {
            if !found.iter().any(|known| known.steam_id == player.steam_id) {
                found.push(player);
            }
        }
    }
    found
}

fn player_ids(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let words = context.words();

    if words.len() <= 1 {
        context.tell_caller("All connected players:");
        context.tell_caller(&listing(&host.players()));
    } else {
        let found = matching_players(host, &words[1..]);
        if found.is_empty() {
            context.tell_caller("Sorry, but no players matched your tokens.");
        } else {
            context.tell_caller(&format!("A total of ^6{}^7 players matched:", found.len()));
            context.tell_caller(&listing(&found));
        }
    }
    CommandOutcome::StopAll
}

fn player_table(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let mut table = format!(
        "{:^2} | {:^17} | {:^15} | Name\n",
        "ID", "SteamID64", "IP Address"
    );
    for player in &host.players() {
        table.push_str(&format!(
            "{:>2} | {:>17} | {:<15} | {}\n",
            player.client_id.get(),
            player.steam_id,
            player.ip,
            player.name
        ));
    }
    tell_privately(context, &table)
}

fn current_time(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let Ok(now) = Timestamp::from_second(whole_seconds(host.unix_time())) else {
        context.reply("The time is not available.");
        return CommandOutcome::Done;
    };

    let offset = match context.words().get(1) {
        None => {
            i64::from(now.to_zoned_datetime(TimeZone::system()).offset().seconds()).div_euclid(3600)
        }
        Some(requested) => match requested.parse::<i64>() {
            Ok(requested) if requested.abs() < 24 => requested,
            _ => {
                context.reply("Unintelligible time zone offset.");
                return CommandOutcome::Done;
            }
        },
    };

    let Some(zone) = i32::try_from(offset * 3600)
        .ok()
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
    else {
        context.reply("Unintelligible time zone offset.");
        return CommandOutcome::Done;
    };
    let current = now
        .to_zoned_datetime(TimeZone::fixed(zone))
        .strftime(TIME_FORMAT);

    let message = match offset {
        0 => format!("The current time is: ^6{current} UTC"),
        offset if offset > 0 => format!("The current time is: ^6{current} UTC+{offset}"),
        offset => format!("The current time is: ^6{current} UTC{offset}"),
    };
    context.reply(&message);
    CommandOutcome::Done
}

fn seconds_between(then: &str, now: &str) -> Option<i64> {
    let parse = |text: &str| {
        strtime::parse(DATETIME_FORMAT, text)
            .and_then(|parsed| parsed.to_datetime())
            .ok()
    };
    let (then, now) = (parse(then)?, parse(now)?);
    Some(now.duration_since(then).as_secs().max(0))
}

fn report_last_seen(host: &dyn Host, target: &Target) -> Result<String, HostError> {
    if let Some(online) = target.player() {
        return Ok(format!(
            "That would be {}^7, who is currently on this very server!",
            online.name
        ));
    }

    let steam_id = target.steam_id();
    let name = if permissions::owner(host) == Some(steam_id) {
        "my ^6master^7".to_owned()
    } else if matches!(target, Target::Known { .. }) {
        target.display_name()
    } else {
        "that player".to_owned()
    };

    let never_seen = || Ok(format!("^7I have never seen {name} before."));
    let Some(last_seen) = host.get(&last_seen_key(steam_id))? else {
        return never_seen();
    };
    let now = host.local_time(whole_seconds(host.unix_time()))?;
    let Some(elapsed) = seconds_between(&last_seen, &now) else {
        return never_seen();
    };

    let days = elapsed / 86_400;
    let seconds = elapsed - days * 86_400;
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    let days = if days == 0 {
        String::new()
    } else {
        format!("^6{days}^7 day(s), ")
    };
    Ok(format!(
        "^7I saw {name} {days}^6{hours}^7 hour(s) and ^6{minutes}^7 minute(s) ago."
    ))
}

impl Bookkeeping {
    fn left(&self, host: &dyn Host, event: &DisconnectEvent<'_>) -> Result<(), HostError> {
        let Some(player) = host.player(event.client_id) else {
            return Ok(());
        };
        let now = host.unix_time();
        {
            let mut recent = locked(&self.recent_disconnects);
            recent.push_front(Departure {
                name: player.name,
                steam_id: player.steam_id,
                at: now,
            });
            recent.truncate(RECENT_DISCONNECTS);
        }
        host.set(
            &last_seen_key(player.steam_id),
            &host.local_time(whole_seconds(now))?,
        )
    }

    fn recent_disconnects(&self, context: &CommandContext<'_>) -> CommandOutcome {
        let (host, caller) = (context.host(), context.caller());
        let recent: Vec<Departure> = locked(&self.recent_disconnects).iter().cloned().collect();
        if recent.is_empty() {
            tell(host, caller, "No players have disconnected yet.");
            return CommandOutcome::StopAll;
        }

        tell(
            host,
            caller,
            &format!("The most recent ^6{}^7 player disconnects:", recent.len()),
        );
        let now = host.unix_time();
        for departure in &recent {
            tell(
                host,
                caller,
                &format!(
                    "  {} ({}): ^6{:.0}^7 seconds ago",
                    departure.name,
                    departure.steam_id,
                    now - departure.at
                ),
            );
        }
        CommandOutcome::StopAll
    }

    fn recent_commands(&self, context: &CommandContext<'_>) -> CommandOutcome {
        let (host, caller) = (context.host(), context.caller());
        let earlier: Vec<(String, String)> = locked(&self.recent_commands)
            .iter()
            .skip(1)
            .cloned()
            .collect();
        if earlier.is_empty() {
            tell(host, caller, "No commands have been recorded yet.");
            return CommandOutcome::StopAll;
        }

        tell(
            host,
            caller,
            &format!("The most recent ^6{}^7 commands executed:", earlier.len()),
        );
        for (name, message) in &earlier {
            tell(host, caller, &format!("  {name} executed: {message}"));
        }
        CommandOutcome::StopAll
    }

    fn last_seen(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        with_known_player("essentials", &self.searches, context, report_last_seen)
    }
}

/// The everyday commands of the admins and the bookkeeping of the players.
#[derive(Debug, Default)]
pub struct Essentials {
    bookkeeping: Arc<Bookkeeping>,
    votes: Arc<votes::Votes>,
}

impl Plugin for Essentials {
    fn name(&self) -> &str {
        "essentials"
    }

    fn init(&self, host: &dyn Host) {
        let bookkeeping = || Arc::clone(&self.bookkeeping);
        let (departures, earlier, seen) = (bookkeeping(), bookkeeping(), bookkeeping());
        let commands: [Command; 6] = [
            (
                CommandSpec::new(["id"])
                    .with_permission(1)
                    .with_usage("[player] ..."),
                Arc::new(player_ids),
            ),
            (
                CommandSpec::new(["players"]).with_permission(1),
                Arc::new(player_table),
            ),
            (
                CommandSpec::new(["disconnects", "dcs"]).with_permission(1),
                Arc::new(move |context: &CommandContext<'_>| {
                    departures.recent_disconnects(context)
                }),
            ),
            (
                CommandSpec::new(["commands", "cmds"]).with_permission(2),
                Arc::new(move |context: &CommandContext<'_>| earlier.recent_commands(context)),
            ),
            (
                CommandSpec::new(["seen"]).with_usage("<player>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| seen.last_seen(context))
                }),
            ),
            (
                CommandSpec::new(["time"]).with_usage("[timezone_offset]"),
                Arc::new(current_time),
            ),
        ];
        self.votes.init(host);
        let commands = commands
            .into_iter()
            .chain(actions::commands())
            .chain(votes::commands(&self.votes))
            .chain(sounds::commands())
            .chain(database::commands())
            .chain(help::commands())
            .chain(rcon::commands());
        host.register_all("essentials", commands);
    }

    fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        if event.kind == ClientKind::Human
            && let Some(player) = host.player(event.client_id)
            && let Err(error) = remember_player(host, &player)
        {
            host.report("essentials", &error);
        }
        ConnectVerdict::Allow
    }

    fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        if let Err(error) = self.bookkeeping.left(host, event) {
            host.report("essentials", &error);
        }
    }

    fn command(&self, host: &dyn Host, event: &CommandEvent<'_>) {
        let Some(caller) = host.player(event.caller) else {
            return;
        };
        let mut recent = locked(&self.bookkeeping.recent_commands);
        recent.push_front((caller.name, event.message.to_owned()));
        recent.truncate(RECENT_COMMANDS);
    }

    fn vote_called(&self, host: &dyn Host, event: &VoteCalledEvent<'_>) -> Verdict {
        self.votes.vote_called(host, event)
    }

    fn frame(&self, host: &dyn Host) {
        self.bookkeeping.searches.frame(host);
        self.votes.run_timers(host);
    }
}

#[cfg(test)]
mod essentials_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::database::{Keyspace, Sets};
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, ClientKind, CommandEvent, CommandOutcome, ConnectEvent, ConnectVerdict,
        DisconnectEvent, PlayerInfo, Plugin, Team,
    };

    use super::{Essentials, seconds_between};

    const ADMIN: u64 = 76_561_198_000_000_001;
    const ADA: u64 = 76_561_198_000_000_002;
    const BOB: u64 = 76_561_198_000_000_003;
    const ADMIN_SLOT: ClientId = ClientId::new(1);
    const ADA_SLOT: ClientId = ClientId::new(2);
    const BOB_SLOT: ClientId = ClientId::new(3);
    const ADA_KEY: &str = "minqlx:players:76561198000000002";
    const NOW: &str = "2023-11-14 22:13:20";

    fn player(slot: ClientId, name: &str, steam_id: u64, ip: &str) -> PlayerInfo {
        let mut player = PlayerInfo::new(slot, name, steam_id, Team::Red);
        player.ip = ip.to_owned();
        player
    }

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_cvar("qlx_owner", "76561198000000009")
            .with_player(player(ADMIN_SLOT, "Admin", ADMIN, "192.0.2.1"))
            .with_player(player(ADA_SLOT, "^3Ada^7", ADA, "192.0.2.2"))
            .with_text("minqlx:players:76561198000000001:permission", "5")
    }

    fn started(host: &MemoryHost) -> Essentials {
        let plugin = Essentials::default();
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN_SLOT, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    #[test]
    fn the_plugin_registers_its_commands_with_the_permissions_of_the_python_plugin() {
        let host = server();
        started(&host);

        let registered: Vec<(Vec<String>, i32)> = host
            .registered_commands()
            .iter()
            .map(|spec| (spec.names.clone(), spec.permission))
            .collect();
        for expected in [
            (vec!["commands".to_owned(), "cmds".to_owned()], 2),
            (vec!["disconnects".to_owned(), "dcs".to_owned()], 1),
            (vec!["id".to_owned()], 1),
            (vec!["players".to_owned()], 1),
            (vec!["seen".to_owned()], 0),
            (vec!["time".to_owned()], 0),
        ] {
            assert!(
                registered.contains(&expected),
                "{expected:?} is not registered"
            );
        }
    }

    #[test]
    fn a_player_who_connects_for_the_first_time_is_remembered_with_the_ip_and_the_name() {
        let host = server();
        let plugin = started(&host);

        let verdict = plugin.client_connect(&host, &ConnectEvent::new(ADA_SLOT, ClientKind::Human));

        assert_eq!(verdict, ConnectVerdict::Allow);
        assert_eq!(host.list(ADA_KEY), vec!["^3Ada^7".to_owned()]);
        assert_eq!(host.sismember("minqlx:ips", "192.0.2.2"), Ok(true));
        assert_eq!(
            host.sismember("minqlx:ips:192.0.2.2", &ADA.to_string()),
            Ok(true)
        );
        assert_eq!(
            host.sismember(&format!("{ADA_KEY}:ips"), "192.0.2.2"),
            Ok(true)
        );
        assert_eq!(host.sismember("minqlx:players", &ADA.to_string()), Ok(true));
    }

    #[test]
    fn a_player_who_comes_back_under_the_same_name_without_colors_is_not_added_again() {
        let host = server().with_item(ADA_KEY, "Ada");
        let plugin = started(&host);

        plugin.client_connect(&host, &ConnectEvent::new(ADA_SLOT, ClientKind::Human));

        assert_eq!(host.list(ADA_KEY), vec!["Ada".to_owned()]);
        assert_eq!(host.exists("minqlx:players"), Ok(false));
    }

    #[test]
    fn a_player_with_a_new_name_gets_it_in_front_and_only_twenty_names_are_kept() {
        let mut host = server();
        for number in 0..20 {
            host = host.with_item(ADA_KEY, &format!("old{number}"));
        }
        let plugin = started(&host);

        plugin.client_connect(&host, &ConnectEvent::new(ADA_SLOT, ClientKind::Human));

        let names = host.list(ADA_KEY);
        assert_eq!(names.len(), 20);
        assert_eq!(names.first(), Some(&"^3Ada^7".to_owned()));
    }

    #[test]
    fn a_player_without_an_ip_is_remembered_without_ips() {
        let host = server().with_player(player(BOB_SLOT, "Bob", BOB, ""));
        let plugin = started(&host);

        plugin.client_connect(&host, &ConnectEvent::new(BOB_SLOT, ClientKind::Human));

        assert_eq!(host.exists("minqlx:ips"), Ok(false));
        assert_eq!(
            host.list("minqlx:players:76561198000000003"),
            vec!["Bob".to_owned()]
        );
    }

    #[test]
    fn bots_are_not_remembered() {
        let host = server();
        let plugin = started(&host);

        let verdict = plugin.client_connect(&host, &ConnectEvent::new(ADA_SLOT, ClientKind::Bot));

        assert_eq!(verdict, ConnectVerdict::Allow);
        assert_eq!(host.exists(ADA_KEY), Ok(false));
    }

    #[test]
    fn a_connection_is_allowed_when_the_database_is_down_and_the_error_is_logged() {
        let host = server().with_database_down();
        let plugin = started(&host);

        let verdict = plugin.client_connect(&host, &ConnectEvent::new(ADA_SLOT, ClientKind::Human));

        assert_eq!(verdict, ConnectVerdict::Allow);
        assert_eq!(host.printed().len(), 1);
    }

    #[test]
    fn a_player_who_leaves_is_stored_as_seen_and_listed_as_a_departure() {
        let host = server().with_unix_time(1_700_000_000.0);
        let plugin = started(&host);

        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "disconnected"));
        let (outcome, _) = run(&host, "!disconnects");

        assert_eq!(
            host.text(&format!("{ADA_KEY}:last_seen")),
            Some(NOW.to_owned())
        );
        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tell_texts(),
            vec![
                "The most recent ^61^7 player disconnects:".to_owned(),
                format!("  ^3Ada^7 ({ADA}): ^60^7 seconds ago"),
            ]
        );
    }

    #[test]
    fn only_the_last_ten_departures_are_listed() {
        let host = server();
        let plugin = started(&host);
        for _ in 0..12 {
            plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "disconnected"));
        }

        run(&host, "!disconnects");

        assert_eq!(
            host.tell_texts()[0],
            "The most recent ^610^7 player disconnects:".to_owned()
        );
    }

    #[test]
    fn nobody_has_disconnected_yet() {
        let host = server();
        started(&host);

        run(&host, "!disconnects");

        assert_eq!(
            host.tell_texts(),
            vec!["No players have disconnected yet.".to_owned()]
        );
    }

    #[test]
    fn the_commands_list_leaves_out_the_one_that_asks() {
        let host = server();
        let plugin = started(&host);
        plugin.command(&host, &CommandEvent::new(ADA_SLOT, "kick", "!kick Bob"));
        plugin.command(
            &host,
            &CommandEvent::new(ADMIN_SLOT, "commands", "!commands"),
        );

        run(&host, "!commands");

        assert_eq!(
            host.tell_texts(),
            vec![
                "The most recent ^61^7 commands executed:".to_owned(),
                "  ^3Ada^7 executed: !kick Bob".to_owned(),
            ]
        );
    }

    #[test]
    fn no_commands_are_listed_before_another_one_ran() {
        let host = server();
        let plugin = started(&host);
        plugin.command(
            &host,
            &CommandEvent::new(ADMIN_SLOT, "commands", "!commands"),
        );

        run(&host, "!commands");

        assert_eq!(
            host.tell_texts(),
            vec!["No commands have been recorded yet.".to_owned()]
        );
    }

    #[test]
    fn a_command_of_somebody_who_is_gone_is_not_recorded() {
        let host = server();
        let plugin = started(&host);

        plugin.command(&host, &CommandEvent::new(BOB_SLOT, "kick", "!kick Ada"));
        plugin.command(
            &host,
            &CommandEvent::new(ADMIN_SLOT, "commands", "!commands"),
        );
        run(&host, "!commands");

        assert_eq!(
            host.tell_texts(),
            vec!["No commands have been recorded yet.".to_owned()]
        );
    }

    #[test]
    fn only_the_last_eleven_commands_are_kept() {
        let host = server();
        let plugin = started(&host);
        for number in 0..15 {
            let message = format!("!kick {number}");
            plugin.command(&host, &CommandEvent::new(ADA_SLOT, "kick", &message));
        }

        run(&host, "!commands");

        assert_eq!(
            host.tell_texts()[0],
            "The most recent ^610^7 commands executed:".to_owned()
        );
    }

    #[test]
    fn id_lists_everybody_without_a_name() {
        let host = server();
        started(&host);

        let (outcome, _) = run(&host, "!id");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tell_texts(),
            vec![
                "All connected players:".to_owned(),
                "  1^6:^7 Admin\n  2^6:^7 ^3Ada^7".to_owned(),
            ]
        );
    }

    #[test]
    fn id_lists_the_players_that_match_the_names_once() {
        let host = server();
        started(&host);

        run(&host, "!id ada ADA 2");

        assert_eq!(
            host.tell_texts(),
            vec![
                "A total of ^61^7 players matched:".to_owned(),
                "  2^6:^7 ^3Ada^7".to_owned(),
            ]
        );
    }

    #[test]
    fn id_tells_when_nobody_matches() {
        let host = server();
        started(&host);

        run(&host, "!id zed");

        assert_eq!(
            host.tell_texts(),
            vec!["Sorry, but no players matched your tokens.".to_owned()]
        );
    }

    #[test]
    fn players_shows_the_table() {
        let host = server();
        started(&host);

        run(&host, "!players");

        assert_eq!(
            host.tell_texts(),
            vec![format!(
                "ID |     SteamID64     |   IP Address    | Name\n 1 | {ADMIN} | 192.0.2.1       | Admin\n 2 | {ADA} | 192.0.2.2       | ^3Ada^7\n"
            )]
        );
    }

    fn run_on_console(host: &MemoryHost, message: &str) -> Vec<String> {
        started(host);
        host.run_command(ClientId::new(-1), Channel::Console, message)
            .expect("the command should run")
            .replies
    }

    #[test]
    fn the_console_gets_the_ids_in_its_own_channel() {
        let host = server();

        let replies = run_on_console(&host, "!id ada");

        assert_eq!(
            replies,
            vec![
                "A total of ^61^7 players matched:".to_owned(),
                "  2^6:^7 ^3Ada^7".to_owned(),
            ]
        );
        assert!(host.tells().is_empty());
    }

    #[test]
    fn the_console_gets_the_table_of_the_players_in_its_own_channel() {
        let host = server();

        let replies = run_on_console(&host, "!players");

        assert_eq!(
            replies,
            vec![format!(
                "ID |     SteamID64     |   IP Address    | Name\n 1 | {ADMIN} | 192.0.2.1       | Admin\n 2 | {ADA} | 192.0.2.2       | ^3Ada^7\n"
            )]
        );
        assert!(host.tells().is_empty());
    }

    #[test]
    fn seen_says_that_somebody_on_the_server_is_there() {
        let host = server();
        started(&host);

        let (outcome, replies) = run(&host, "!seen ada");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(
            replies,
            vec!["That would be ^3Ada^7^7, who is currently on this very server!".to_owned()]
        );
    }

    #[rstest]
    #[case(
        "2023-11-14 22:13:00",
        "^7I saw that player ^60^7 hour(s) and ^60^7 minute(s) ago."
    )]
    #[case(
        "2023-11-14 20:05:20",
        "^7I saw that player ^62^7 hour(s) and ^68^7 minute(s) ago."
    )]
    #[case(
        "2023-11-12 20:00:00",
        "^7I saw that player ^62^7 day(s), ^62^7 hour(s) and ^613^7 minute(s) ago."
    )]
    fn seen_tells_how_long_ago_somebody_left(#[case] last_seen: &str, #[case] expected: &str) {
        let host = server()
            .with_unix_time(1_700_000_000.0)
            .with_text("minqlx:players:76561198000000007:last_seen", last_seen);
        started(&host);

        let (_, replies) = run(&host, "!seen 76561198000000007");

        assert_eq!(replies, vec![expected.to_owned()]);
    }

    #[test]
    fn seen_has_never_seen_somebody_without_an_entry() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, "!seen 76561198000000007");

        assert_eq!(
            replies,
            vec!["^7I have never seen that player before.".to_owned()]
        );
    }

    #[test]
    fn seen_has_never_seen_somebody_whose_entry_is_not_a_time() {
        let host = server().with_text("minqlx:players:76561198000000007:last_seen", "yesterday");
        started(&host);

        let (_, replies) = run(&host, "!seen 76561198000000007");

        assert_eq!(
            replies,
            vec!["^7I have never seen that player before.".to_owned()]
        );
    }

    #[test]
    fn seen_calls_the_owner_the_master() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, "!seen 76561198000000009");

        assert_eq!(
            replies,
            vec!["^7I have never seen my ^6master^7 before.".to_owned()]
        );
    }

    #[test]
    fn seen_without_a_player_shows_the_usage() {
        let host = server();
        started(&host);

        let (outcome, _) = run(&host, "!seen");

        assert_eq!(outcome, CommandOutcome::Usage);
    }

    #[test]
    fn seen_tells_when_the_database_does_not_answer() {
        let host = server().with_database_down();
        started(&host);

        let (outcome, replies) = run(&host, "!seen 76561198000000007");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, vec!["The database did not answer.".to_owned()]);
    }

    #[rstest]
    #[case("0", "The current time is: ^622:13:20 UTC")]
    #[case("2", "The current time is: ^600:13:20 UTC+2")]
    #[case("-5", "The current time is: ^617:13:20 UTC-5")]
    fn time_shows_the_time_in_the_requested_zone(#[case] offset: &str, #[case] expected: &str) {
        let host = server().with_unix_time(1_700_000_000.0);
        started(&host);

        let (outcome, replies) = run(&host, &format!("!time {offset}"));

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec![expected.to_owned()]);
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads the time zone of the system")]
    fn time_without_an_offset_uses_the_zone_of_the_server() {
        let host = server().with_unix_time(1_700_000_000.0);
        started(&host);

        let (_, replies) = run(&host, "!time");

        assert!(replies[0].starts_with("The current time is: ^6"));
        assert!(replies[0].contains("UTC"));
    }

    #[rstest]
    #[case("24")]
    #[case("-30")]
    #[case("noon")]
    fn time_does_not_understand_an_offset_out_of_range(#[case] offset: &str) {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, &format!("!time {offset}"));

        assert_eq!(replies, vec!["Unintelligible time zone offset.".to_owned()]);
    }

    #[rstest]
    #[case("2023-11-14 22:00:00", NOW, Some(800))]
    #[case("2023-11-15 22:13:20", NOW, Some(0))]
    #[case("no time", NOW, None)]
    fn the_seconds_between_two_times_are_never_negative(
        #[case] then: &str,
        #[case] now: &str,
        #[case] expected: Option<i64>,
    ) {
        assert_eq!(seconds_between(then, now), expected);
    }

    #[test]
    fn the_frame_runs_the_searches_without_a_search_running() {
        let host = server();
        let plugin = started(&host);

        plugin.frame(&host);

        assert_eq!(host.tells(), vec![]);
    }

    #[test]
    fn the_plugin_has_the_name_of_the_python_plugin() {
        assert_eq!(Essentials::default().name(), "essentials");
    }
}
