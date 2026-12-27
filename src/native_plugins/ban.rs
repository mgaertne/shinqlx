//! The bans, the plugin `ban`.
//!
//! `!ban <player> <length> <unit> [reason]` bans a player for a while and kicks them, `!unban
//! <player>` lifts every active ban, `!checkban <player>` shows the ban of a player, and `!forgive
//! <player> [leaves]` takes back leaves. The bans and the counters of the games live in the
//! database of the plugins under the keys of the Python plugin `ban`, so both read the same data,
//! and the bans last across restarts of the server. Players with permission level 5 cannot be
//! banned. A player is given by the client ID, the Steam ID or a part of the name; `!ban` and
//! `!forgive` also find someone who left lately, `!unban` and `!checkban` also find players who
//! are not on the server by the names the database knows them by, and show the answer to the caller
//! as a private message once the search is done.
//!
//! With the cvar `qlx_leaverBan` set, the plugin counts the games that the players complete or
//! leave. Someone who has left too many games is warned (`qlx_leaverBanWarnThreshold`) or turned
//! away (`qlx_leaverBanThreshold`) once `qlx_leaverBanMinimumGames` games are counted.

use alloc::sync::Arc;
use core::time::Duration;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use shinqlx_plugin_api::timed::{self, Entry};
use shinqlx_plugin_api::{
    ClientEvent, ClientId, ClientKind, CommandContext, CommandHandler, CommandOutcome, CommandSpec,
    ConnectEvent, ConnectVerdict, DisconnectEvent, GameEndEvent, GameStartEvent, GameState, Host,
    HostError, INVALID_CLIENT_ID, NameSearches, PlayerInfo, Plugin, RecentDepartures, Resolution,
    Target, Team, TeamSwitchEvent, Timers, clean_text, permissions, resolve_with_departures,
    with_known_player,
};

use super::cvars;

const LEAVER_BAN_CVAR: &str = "qlx_leaverBan";
const THRESHOLD_CVAR: &str = "qlx_leaverBanThreshold";
const WARN_THRESHOLD_CVAR: &str = "qlx_leaverBanWarnThreshold";
const MINIMUM_GAMES_CVAR: &str = "qlx_leaverBanMinimumGames";
const DEFAULT_THRESHOLD: f64 = 0.63;
const DEFAULT_WARN_THRESHOLD: f64 = 0.78;
const DEFAULT_MINIMUM_GAMES: i64 = 15;
const MINIMUM_PERMISSION_TO_BE_PROTECTED: i32 = 5;
const WARNING_DELAY: Duration = Duration::from_secs(4);
const REMEMBER_DELAY: Duration = Duration::from_secs(1);
const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";

/// What a player who left games gets for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeaveAction {
    /// A warning that the next leave may lead to a ban.
    Warn,
    /// A ban for leaving too many games.
    Ban,
}

/// Decides whether a player has left too many games, and with which share of the games completed.
/// `None` for a player without games.
#[expect(
    clippy::cast_precision_loss,
    reason = "the counters of the games stay far below the range of an f64"
)]
pub(crate) fn leave_action(
    completed: i64,
    left: i64,
    minimum_games: i64,
    warn_threshold: f64,
    ban_threshold: f64,
) -> Option<(Option<LeaveAction>, f64)> {
    let total = completed + left;
    if total == 0 {
        return None;
    }

    let ratio = if total < minimum_games {
        (completed + (minimum_games - total)) as f64 / minimum_games as f64
    } else {
        completed as f64 / total as f64
    };

    let action = if ratio <= warn_threshold && (ratio > ban_threshold || total < minimum_games) {
        Some(LeaveAction::Warn)
    } else if ratio <= ban_threshold && total >= minimum_games {
        Some(LeaveAction::Ban)
    } else {
        None
    };
    Some((action, completed as f64 / total as f64))
}

fn bans_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:bans")
}

fn counter_key(steam_id: u64, counter: &str) -> String {
    format!("minqlx:players:{steam_id}:{counter}")
}

fn ban_notice(banned: &Entry) -> String {
    if banned.reason.is_empty() {
        format!("You are banned until {}.", banned.expires)
    } else {
        format!("You are banned until {}: {}", banned.expires, banned.reason)
    }
}

/// A counter of the games as the database holds it, `None` if there is none.
fn stored_count(host: &dyn Host, key: &str) -> Result<Option<i64>, HostError> {
    host.get(key)?
        .map(|text| text.trim().parse().map_err(|_| HostError::Database))
        .transpose()
}

/// What the games that a player completed and left lead to, `None` without the cvar or the counters.
fn leave_status(
    host: &dyn Host,
    steam_id: u64,
) -> Result<Option<(Option<LeaveAction>, f64)>, HostError> {
    if cvars::number(host, LEAVER_BAN_CVAR, 0_i64) == 0 {
        return Ok(None);
    }

    let (Some(completed), Some(left)) = (
        stored_count(host, &counter_key(steam_id, "games_completed"))?,
        stored_count(host, &counter_key(steam_id, "games_left"))?,
    ) else {
        return Ok(None);
    };

    Ok(leave_action(
        completed,
        left,
        cvars::number(host, MINIMUM_GAMES_CVAR, DEFAULT_MINIMUM_GAMES),
        cvars::number(host, WARN_THRESHOLD_CVAR, DEFAULT_WARN_THRESHOLD).clamp(0.0, 1.0),
        cvars::number(host, THRESHOLD_CVAR, DEFAULT_THRESHOLD).clamp(0.0, 1.0),
    ))
}

fn is_player_team(team: Team) -> bool {
    matches!(team, Team::Red | Team::Blue)
}

fn playing(host: &dyn Host) -> Vec<PlayerInfo> {
    host.players()
        .into_iter()
        .filter(|player| is_player_team(player.team))
        .collect()
}

fn is_in_progress(host: &dyn Host) -> bool {
    host.game()
        .is_some_and(|game| game.state == Some(GameState::InProgress))
}

fn lift_bans(host: &dyn Host, target: &Target) -> Result<String, HostError> {
    let name = target.display_name();
    let key = bans_key(target.steam_id());
    let bans = timed::active_entries(host, &key)?;
    if bans.is_empty() {
        return Ok(format!("No active bans on ^6{name}^7 found."));
    }
    timed::revoke_entries(host, &key, &bans)?;
    Ok(format!("^6{name}^7 has been unbanned."))
}

fn describe_ban(host: &dyn Host, target: &Target) -> Result<String, HostError> {
    let name = target.display_name();
    let steam_id = target.steam_id();
    Ok(match timed::latest_entry(host, &bans_key(steam_id))? {
        Some(banned) if banned.reason.is_empty() => {
            format!("^6{name}^7 is banned until ^6{}^7.", banned.expires)
        }
        Some(banned) => format!(
            "^6{name}^7 is banned until ^6{}^7 for the following reason:^6 {}",
            banned.expires, banned.reason
        ),
        None if matches!(
            leave_status(host, steam_id)?,
            Some((Some(LeaveAction::Ban), _))
        ) =>
        {
            format!("^6{name} ^7is banned for having left too many games.")
        }
        None => format!("^6{name} ^7is not banned."),
    })
}

/// What the plugin knows about the games that are running.
#[derive(Debug)]
struct Bans {
    players_start: Mutex<Vec<(u64, String)>>,
    pending_warnings: Mutex<HashMap<u64, f64>>,
    departures: RecentDepartures,
    searches: NameSearches,
    timers: Timers,
    warning_delay: Duration,
    remember_delay: Duration,
}

impl Bans {
    fn with_delays(warning_delay: Duration, remember_delay: Duration) -> Self {
        Self {
            players_start: Mutex::default(),
            pending_warnings: Mutex::default(),
            departures: RecentDepartures::default(),
            searches: NameSearches::default(),
            timers: Timers::default(),
            warning_delay,
            remember_delay,
        }
    }
}

impl Bans {
    fn players_start(&self) -> MutexGuard<'_, Vec<(u64, String)>> {
        self.players_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn pending_warnings(&self) -> MutexGuard<'_, HashMap<u64, f64>> {
        self.pending_warnings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn connecting(
        &self,
        host: &dyn Host,
        event: &ConnectEvent,
    ) -> Result<ConnectVerdict, HostError> {
        let Some(player) = host.player(event.client_id) else {
            return Ok(ConnectVerdict::Allow);
        };
        match leave_status(host, player.steam_id)? {
            Some((Some(LeaveAction::Ban), _)) => {
                return Ok(ConnectVerdict::Reject(
                    "You have been banned from this server for leaving too many games.".to_owned(),
                ));
            }
            Some((Some(LeaveAction::Warn), ratio)) => {
                self.pending_warnings().insert(player.steam_id, ratio);
            }
            _ => {}
        }

        Ok(timed::latest_entry(host, &bans_key(player.steam_id))?
            .map_or(ConnectVerdict::Allow, |banned| {
                ConnectVerdict::Reject(ban_notice(&banned))
            }))
    }

    fn deliver_warning(&self, host: &dyn Host, client_id: ClientId, steam_id: u64) {
        if !self.pending_warnings().contains_key(&steam_id) {
            return;
        }
        if host
            .player(client_id)
            .is_none_or(|player| player.steam_id != steam_id)
        {
            return;
        }
        let Some(ratio) = self.pending_warnings().remove(&steam_id) else {
            return;
        };

        let _ = host.tell(
            client_id,
            &format!(
                "^7You have only completed ^6{:.1}^7 percent of your games.",
                ratio * 100.0
            ),
        );
        let _ = host.tell(client_id, "^7If you keep leaving you ^6will^7 be banned.");
    }

    fn left(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        let Some(player) = host.player(event.client_id) else {
            return;
        };
        self.departures.remember(player.steam_id, &player.name);
        if playing(host).len() % 2 != 0 {
            self.players_start()
                .retain(|(steam_id, _)| *steam_id != player.steam_id);
        }
    }

    fn remember_players(&self, host: &dyn Host) {
        let players = playing(host)
            .into_iter()
            .map(|player| (player.steam_id, clean_text(&player.name)))
            .collect();
        *self.players_start() = players;
    }

    fn game_ended(&self, host: &dyn Host, event: &GameEndEvent<'_>) -> Result<(), HostError> {
        if event.aborted {
            self.players_start().clear();
            return Ok(());
        }

        let at_the_end = playing(host)
            .iter()
            .map(|player| player.steam_id)
            .collect::<Vec<_>>();
        let (completed, leavers): (Vec<_>, Vec<_>) = self
            .players_start()
            .iter()
            .cloned()
            .partition(|(steam_id, _)| at_the_end.contains(steam_id));

        for (steam_id, _) in &completed {
            host.incr_by(&counter_key(*steam_id, "games_completed"), 1)?;
        }
        for (steam_id, _) in &leavers {
            host.incr_by(&counter_key(*steam_id, "games_left"), 1)?;
        }

        *self.players_start() = completed;
        if leavers.is_empty() {
            return Ok(());
        }

        let names = leavers
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let _ = host.say(&format!("^7Leavers: ^6{names}"));
        self.players_start().clear();
        Ok(())
    }

    fn team_switched(&self, host: &dyn Host, event: &TeamSwitchEvent) {
        let Some(player) = host.player(event.client_id) else {
            return;
        };

        if is_player_team(event.old_team)
            && event.new_team == Team::Spectator
            && playing(host).len() % 2 == 0
        {
            self.players_start()
                .retain(|(steam_id, _)| *steam_id != player.steam_id);
        }

        if event.old_team == Team::Spectator
            && is_player_team(event.new_team)
            && is_in_progress(host)
        {
            let mut players_start = self.players_start();
            if !players_start
                .iter()
                .any(|(steam_id, _)| *steam_id == player.steam_id)
            {
                players_start.push((player.steam_id, clean_text(&player.name)));
            }
        }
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

    fn ban(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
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
                "^6{name}^7 has permission level {MINIMUM_PERMISSION_TO_BE_PROTECTED} \
                and cannot be banned."
            ));
            return Ok(CommandOutcome::Done);
        }
        let Some(seconds) = timed::length_in_seconds(&format!("{} {}", words[2], words[3])) else {
            return Ok(CommandOutcome::Usage);
        };

        let issued_by = host
            .player(context.caller())
            .map_or(0, |player| player.steam_id);
        let banned = timed::store_entry(
            host,
            &bans_key(target.steam_id()),
            issued_by,
            seconds,
            &words[4..].join(" "),
        )?;

        let kick_reason = format!(
            "has been banned until ^6{}^7: {}",
            banned.expires, banned.reason
        );
        let kicked = target
            .player()
            .is_some_and(|player| host.kick(player.client_id, &kick_reason).is_ok());
        if !kicked {
            context.reply(&format!(
                "^6{name} ^7has been banned. Ban expires on ^6{}^7.",
                banned.expires
            ));
        }
        Ok(CommandOutcome::Done)
    }

    fn unban(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        with_known_player("ban", &self.searches, context, |host, target| {
            lift_bans(host, target)
        })
    }

    fn check(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        with_known_player("ban", &self.searches, context, |host, target| {
            describe_ban(host, target)
        })
    }

    fn forgive(&self, context: &CommandContext<'_>) -> Result<CommandOutcome, HostError> {
        let target = match self.target(context) {
            Ok(target) => target,
            Err(outcome) => return Ok(outcome),
        };
        let (host, name) = (context.host(), target.display_name());
        let steam_id = target.steam_id();

        if !host.exists(&format!("minqlx:players:{steam_id}"))? {
            context.reply(&format!("I do not know ^6{name}^7."));
            return Ok(CommandOutcome::Done);
        }

        let key = counter_key(steam_id, "games_left");
        let leaves = stored_count(host, &key)?.unwrap_or(0);
        if leaves <= 0 {
            context.reply(&format!("^6{name}^7's leaves are already at ^6{leaves}^7."));
            return Ok(CommandOutcome::Done);
        }

        let forgiven = match context.words().get(2) {
            None => 1,
            Some(count) => match count.parse::<i64>() {
                Ok(count) => count,
                Err(_) => {
                    context
                        .reply("Unintelligible number of leaves to forgive. Please use numbers.");
                    return Ok(CommandOutcome::Done);
                }
            },
        };

        let remaining = leaves.saturating_sub(forgiven);
        if remaining <= 0 {
            host.set(&key, "0")?;
            context.reply(&format!("^6{name}^7's leaves have been reduced to ^60^7."));
            return Ok(CommandOutcome::Done);
        }
        host.set(&key, &remaining.to_string())?;
        context.reply(&format!(
            "^6{forgiven}^7 games have been forgiven, putting ^6{name}^7 at ^6{remaining}^7 leaves."
        ));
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

/// Bans players for a while, also across restarts of the server, and optionally for leaving too
/// many games.
#[derive(Debug)]
pub struct Ban {
    bans: Arc<Bans>,
}

impl Default for Ban {
    fn default() -> Self {
        Self {
            bans: Arc::new(Bans::with_delays(WARNING_DELAY, REMEMBER_DELAY)),
        }
    }
}

#[cfg(test)]
impl Ban {
    fn without_delays() -> Self {
        Self {
            bans: Arc::new(Bans::with_delays(Duration::ZERO, Duration::ZERO)),
        }
    }
}

impl Plugin for Ban {
    fn name(&self) -> &str {
        "ban"
    }

    fn init(&self, host: &dyn Host) {
        cvars::create(host, LEAVER_BAN_CVAR, "0");
        cvars::create(host, THRESHOLD_CVAR, &DEFAULT_THRESHOLD.to_string());
        cvars::create(
            host,
            WARN_THRESHOLD_CVAR,
            &DEFAULT_WARN_THRESHOLD.to_string(),
        );
        cvars::create(host, MINIMUM_GAMES_CVAR, &DEFAULT_MINIMUM_GAMES.to_string());

        let bans = || Arc::clone(&self.bans);
        let (ban, unban, check, forgive) = (bans(), bans(), bans(), bans());
        let commands: [(CommandSpec, Arc<dyn CommandHandler>); 4] = [
            (
                CommandSpec::new(["ban"])
                    .with_permission(2)
                    .with_usage("<id> <length> seconds|minutes|hours|days|... [reason]"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| ban.ban(context))
                }),
            ),
            (
                CommandSpec::new(["unban"])
                    .with_permission(2)
                    .with_usage("<id>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| unban.unban(context))
                }),
            ),
            (
                CommandSpec::new(["checkban"]).with_usage("<id>"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| check.check(context))
                }),
            ),
            (
                CommandSpec::new(["forgive"])
                    .with_permission(2)
                    .with_usage("<id> [leaves_to_forgive]"),
                Arc::new(move |context: &CommandContext<'_>| {
                    answered(context, |context| forgive.forgive(context))
                }),
            ),
        ];
        for (spec, handler) in commands {
            if let Err(error) = host.register_command(spec, handler) {
                let _ = host.print(&format!("ban: {error}\n"));
            }
        }
    }

    fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        if event.kind == ClientKind::Bot {
            return ConnectVerdict::Allow;
        }
        self.bans.connecting(host, event).unwrap_or_else(|error| {
            let _ = host.print(&format!("ban: {error}\n"));
            ConnectVerdict::Allow
        })
    }

    fn client_loaded(&self, host: &dyn Host, event: &ClientEvent) {
        let Some(player) = host.player(event.client_id) else {
            return;
        };
        if !self.bans.pending_warnings().contains_key(&player.steam_id) {
            return;
        }
        let (bans, client_id, steam_id) =
            (Arc::clone(&self.bans), event.client_id, player.steam_id);
        self.bans
            .timers
            .after(self.bans.warning_delay, move |host| {
                bans.deliver_warning(host, client_id, steam_id);
            });
    }

    fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        self.bans.left(host, event);
    }

    fn game_countdown(&self, host: &dyn Host) {
        if cvars::number(host, LEAVER_BAN_CVAR, 0_i64) != 0 {
            let _ =
                host.say("Leavers are being kept track of. Repeat offenders ^6will^7 be banned.");
        }
    }

    fn game_start(&self, _host: &dyn Host, _event: &GameStartEvent<'_>) {
        let bans = Arc::clone(&self.bans);
        self.bans
            .timers
            .after(self.bans.remember_delay, move |host| {
                bans.remember_players(host)
            });
    }

    fn game_end(&self, host: &dyn Host, event: &GameEndEvent<'_>) {
        if let Err(error) = self.bans.game_ended(host, event) {
            let _ = host.print(&format!("ban: {error}\n"));
        }
    }

    fn team_switch(&self, host: &dyn Host, event: &TeamSwitchEvent) {
        self.bans.team_switched(host, event);
    }

    fn frame(&self, host: &dyn Host) {
        self.bans.timers.run(host);
        self.bans.searches.frame(host);
    }
}

#[cfg(test)]
mod ban_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientEvent, ClientId, ClientKind, CommandOutcome, ConnectEvent, ConnectVerdict,
        DisconnectEvent, GameEndEvent, GameInfo, GameStartEvent, GameState, Host, PlayerInfo,
        Plugin, Team, TeamSwitchEvent, timed,
    };

    use super::{Ban, LeaveAction, leave_action};

    const ADMIN: u64 = 76_561_198_000_000_001;
    const ADA: u64 = 76_561_198_000_000_002;
    const BOB: u64 = 76_561_198_000_000_003;
    const CY: u64 = 76_561_198_000_000_004;
    const ADMIN_SLOT: ClientId = ClientId::new(1);
    const ADA_SLOT: ClientId = ClientId::new(2);
    const CY_SLOT: ClientId = ClientId::new(3);
    const ADA_BANS: &str = "minqlx:players:76561198000000002:bans";
    const BOB_BANS: &str = "minqlx:players:76561198000000003:bans";
    const ADA_COMPLETED: &str = "minqlx:players:76561198000000002:games_completed";
    const ADA_LEFT: &str = "minqlx:players:76561198000000002:games_left";
    const BOB_LEFT: &str = "minqlx:players:76561198000000003:games_left";

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_cvar("qlx_owner", "42")
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Red))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue))
            .with_text("minqlx:players:76561198000000001:permission", "5")
    }

    fn leaver_server() -> MemoryHost {
        server()
            .with_cvar("qlx_leaverBan", "1")
            .with_cvar("qlx_leaverBanMinimumGames", "15")
            .with_cvar("qlx_leaverBanWarnThreshold", "0.78")
            .with_cvar("qlx_leaverBanThreshold", "0.63")
    }

    fn started(host: &MemoryHost) -> Ban {
        let plugin = Ban::without_delays();
        plugin.init(host);
        plugin
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN_SLOT, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn connect(plugin: &Ban, host: &MemoryHost, kind: ClientKind) -> ConnectVerdict {
        plugin.client_connect(host, &ConnectEvent::new(ADA_SLOT, kind))
    }

    fn in_progress() -> GameInfo {
        let mut game = GameInfo::new("campgrounds", "ca");
        game.state = Some(GameState::InProgress);
        game
    }

    fn game_end(plugin: &Ban, host: &MemoryHost, aborted: bool) {
        plugin.game_end(host, &GameEndEvent::new(aborted, "campgrounds", "", "{}"));
    }

    fn start_the_game(plugin: &Ban, host: &MemoryHost) {
        plugin.game_start(host, &GameStartEvent::new("campgrounds", "ca", "{}"));
        plugin.frame(host);
    }

    fn started_players(plugin: &Ban) -> Vec<u64> {
        plugin
            .bans
            .players_start()
            .iter()
            .map(|(steam_id, _)| *steam_id)
            .collect()
    }

    #[rstest]
    #[case(15, 0, 15, Some((None, 1.0)))]
    #[case(0, 0, 15, None)]
    #[case(14, 1, 15, Some((None, 14.0 / 15.0)))]
    #[case(3, 1, 15, Some((None, 0.75)))]
    #[case(10, 5, 15, Some((Some(LeaveAction::Warn), 10.0 / 15.0)))]
    #[case(9, 6, 15, Some((Some(LeaveAction::Ban), 0.6)))]
    #[case(3, 6, 15, Some((Some(LeaveAction::Warn), 1.0 / 3.0)))]
    #[case(0, 9, 15, Some((Some(LeaveAction::Warn), 0.0)))]
    fn leaving_leads_to_warnings_and_bans(
        #[case] completed: i64,
        #[case] left: i64,
        #[case] minimum: i64,
        #[case] expected: Option<(Option<LeaveAction>, f64)>,
    ) {
        assert_eq!(leave_action(completed, left, minimum, 0.78, 0.63), expected);
    }

    #[test]
    fn the_plugin_registers_its_four_commands_and_creates_its_cvars() {
        let host = server().with_cvar("qlx_leaverBanMinimumGames", "20");
        started(&host);

        assert_eq!(
            host.registered_commands()
                .iter()
                .map(|spec| (spec.names[0].as_str(), spec.permission))
                .collect::<Vec<_>>(),
            [("ban", 2), ("unban", 2), ("checkban", 0), ("forgive", 2)]
        );
        assert_eq!(
            [
                "qlx_leaverBan",
                "qlx_leaverBanThreshold",
                "qlx_leaverBanWarnThreshold",
                "qlx_leaverBanMinimumGames",
            ]
            .map(|name| host.cvar(name)),
            [
                Ok(Some("0".to_owned())),
                Ok(Some("0.63".to_owned())),
                Ok(Some("0.78".to_owned())),
                Ok(Some("20".to_owned())),
            ]
        );
    }

    #[test]
    fn a_connected_player_is_banned_and_kicked() {
        let host = server();
        started(&host);

        let (outcome, replies) = run(&host, "!ban 2 5 minutes spamming a lot");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, Vec::<String>::new());
        let kicks = host.kicks();
        assert_eq!(kicks.len(), 1);
        assert_eq!(kicks[0].0, ADA_SLOT);
        assert!(
            kicks[0].1.starts_with("has been banned until ^6"),
            "{}",
            kicks[0].1
        );
        assert!(kicks[0].1.ends_with("^7: spamming a lot"), "{}", kicks[0].1);
        assert_eq!(
            host.field(&format!("{ADA_BANS}:0"), "reason"),
            Some("spamming a lot".to_owned())
        );
        assert_eq!(
            host.field(&format!("{ADA_BANS}:0"), "issued_by"),
            Some(ADMIN.to_string())
        );
    }

    #[test]
    fn a_player_who_is_not_on_the_server_is_only_banned() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, &format!("!ban {BOB} 1 day"));

        assert_eq!(replies.len(), 1);
        assert!(
            replies[0].starts_with(&format!("^6{BOB} ^7has been banned. Ban expires on ^6")),
            "{}",
            replies[0]
        );
        assert_eq!(host.kicks(), []);
        assert_eq!(
            host.field(&format!("{BOB_BANS}:0"), "reason"),
            Some(String::new())
        );
    }

    #[test]
    fn a_player_who_left_lately_is_banned_by_name() {
        let host = server();
        let plugin = started(&host);
        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "disconnected"));
        host.kick(ADA_SLOT, "")
            .expect("the player should be on the server");

        let (_, replies) = run(&host, "!ban Ada 1 hour");

        assert_eq!(replies.len(), 1);
        assert!(
            replies[0].contains("has been banned. Ban expires on"),
            "{}",
            replies[0]
        );
        assert_eq!(
            timed::active_entries(&host, ADA_BANS).map(|bans| bans.len()),
            Ok(1)
        );
    }

    #[test]
    fn a_player_with_permission_level_five_cannot_be_banned() {
        let host = server().with_text("minqlx:players:76561198000000002:permission", "5");
        started(&host);

        let (_, replies) = run(&host, "!ban 2 1 day");

        assert_eq!(
            replies,
            ["^6^3Ada^7 has permission level 5 and cannot be banned."]
        );
        assert_eq!(host.kicks(), []);
    }

    #[rstest]
    #[case("!ban")]
    #[case("!ban 2 5")]
    #[case("!ban 2 5 parsecs")]
    #[case("!ban 2 0 days")]
    #[case("!unban")]
    #[case("!checkban")]
    #[case("!forgive")]
    fn commands_without_enough_or_with_wrong_arguments_ask_for_usage(#[case] message: &str) {
        let host = server();
        started(&host);

        assert_eq!(run(&host, message).0, CommandOutcome::Usage);
        assert_eq!(host.kicks(), []);
    }

    #[test]
    fn a_client_id_without_a_player_is_answered() {
        let host = server();
        started(&host);

        let (_, replies) = run(&host, "!ban 9 1 day");

        assert_eq!(
            replies,
            ["Invalid client ID. Use either a client ID or a SteamID64."]
        );
    }

    #[test]
    fn commands_stop_for_a_name_that_matches_nobody_on_the_server() {
        let host = server();
        started(&host);

        let (outcome, _) = run(&host, "!ban Nobody 1 day");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.tells().len(), 1);
    }

    #[test]
    fn a_banned_player_can_be_unbanned_and_checked() {
        let host = server();
        started(&host);
        run(&host, &format!("!ban {BOB} 1 day rude"));

        let (_, checked) = run(&host, &format!("!checkban {BOB}"));
        assert_eq!(checked.len(), 1);
        assert!(
            checked[0].starts_with(&format!("^6{BOB}^7 is banned until ^6")),
            "{}",
            checked[0]
        );
        assert!(
            checked[0].ends_with("^7 for the following reason:^6 rude"),
            "{}",
            checked[0]
        );
        assert_eq!(
            run(&host, &format!("!unban {BOB}")).1,
            [format!("^6{BOB}^7 has been unbanned.")]
        );
        assert_eq!(
            run(&host, &format!("!unban {BOB}")).1,
            [format!("No active bans on ^6{BOB}^7 found.")]
        );
        assert_eq!(
            run(&host, &format!("!checkban {BOB}")).1,
            [format!("^6{BOB} ^7is not banned.")]
        );
    }

    #[test]
    fn a_ban_without_a_reason_is_checked_without_one() {
        let host = server();
        started(&host);
        run(&host, &format!("!ban {BOB} 1 day"));

        let (_, checked) = run(&host, &format!("!checkban {BOB}"));

        assert!(checked[0].ends_with("^7."), "{}", checked[0]);
        assert!(!checked[0].contains("reason"), "{}", checked[0]);
    }

    #[test]
    fn a_player_who_left_too_many_games_is_checked_as_banned() {
        let host = leaver_server()
            .with_text(BOB_LEFT, "9")
            .with_text("minqlx:players:76561198000000003:games_completed", "6");
        started(&host);

        assert_eq!(
            run(&host, &format!("!checkban {BOB}")).1,
            [format!(
                "^6{BOB} ^7is banned for having left too many games."
            )]
        );
    }

    #[test]
    fn forgive_takes_back_leaves() {
        let host = server()
            .with_item(&format!("minqlx:players:{BOB}"), "Bob")
            .with_text(BOB_LEFT, "5");
        started(&host);

        assert_eq!(
            run(&host, &format!("!forgive {BOB}")).1,
            [format!(
                "^61^7 games have been forgiven, putting ^6{BOB}^7 at ^64^7 leaves."
            )]
        );
        assert_eq!(host.text(BOB_LEFT), Some("4".to_owned()));
        assert_eq!(
            run(&host, &format!("!forgive {BOB} 2")).1,
            [format!(
                "^62^7 games have been forgiven, putting ^6{BOB}^7 at ^62^7 leaves."
            )]
        );
        assert_eq!(
            run(&host, &format!("!forgive {BOB} 10")).1,
            [format!("^6{BOB}^7's leaves have been reduced to ^60^7.")]
        );
        assert_eq!(host.text(BOB_LEFT), Some("0".to_owned()));
        assert_eq!(
            run(&host, &format!("!forgive {BOB}")).1,
            [format!("^6{BOB}^7's leaves are already at ^60^7.")]
        );
    }

    #[test]
    fn forgive_knows_only_known_players_and_numbers() {
        let host = server()
            .with_item(&format!("minqlx:players:{ADA}"), "Ada")
            .with_text(ADA_LEFT, "5");
        started(&host);

        assert_eq!(
            run(&host, &format!("!forgive {BOB}")).1,
            [format!("I do not know ^6{BOB}^7.")]
        );
        assert_eq!(
            run(&host, "!forgive 2 many").1,
            ["Unintelligible number of leaves to forgive. Please use numbers."]
        );
        assert_eq!(host.text(ADA_LEFT), Some("5".to_owned()));
    }

    #[test]
    fn a_command_tells_the_caller_when_the_database_is_down() {
        let host = server().with_database_down();
        started(&host);

        let (outcome, replies) = run(&host, "!ban 2 1 day");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(replies, ["The database did not answer."]);
        assert_eq!(host.kicks(), []);
    }

    #[test]
    fn a_banned_player_is_turned_away_with_the_expiry_and_the_reason() {
        let host = server();
        let plugin = started(&host);
        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Allow
        );
        let rude = timed::store_entry(&host, ADA_BANS, ADMIN, 600.0, "rude")
            .expect("the entry should be stored");

        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Reject(format!("You are banned until {}: rude", rude.expires))
        );
        assert_eq!(
            connect(&plugin, &host, ClientKind::Bot),
            ConnectVerdict::Allow
        );
    }

    #[test]
    fn a_ban_without_a_reason_has_a_short_notice() {
        let host = server();
        let plugin = started(&host);
        let banned = timed::store_entry(&host, ADA_BANS, ADMIN, 600.0, "")
            .expect("the entry should be stored");

        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Reject(format!("You are banned until {}.", banned.expires))
        );
    }

    #[test]
    fn a_player_who_left_too_many_games_is_turned_away() {
        let host = leaver_server()
            .with_text(ADA_COMPLETED, "9")
            .with_text(ADA_LEFT, "6");
        let plugin = started(&host);

        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Reject(
                "You have been banned from this server for leaving too many games.".to_owned()
            )
        );
    }

    #[test]
    fn a_player_who_cannot_be_checked_is_let_in() {
        let host = server().with_database_down();
        let plugin = started(&host);

        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Allow
        );
        assert_eq!(host.printed().len(), 1);
    }

    #[test]
    fn a_player_close_to_a_leaver_ban_is_warned_once_the_map_is_loaded() {
        let host = leaver_server()
            .with_text(ADA_COMPLETED, "10")
            .with_text(ADA_LEFT, "5");
        let plugin = started(&host);
        let loaded = ClientEvent::new(ADA_SLOT);

        assert_eq!(
            connect(&plugin, &host, ClientKind::Human),
            ConnectVerdict::Allow
        );
        plugin.client_loaded(&host, &loaded);
        plugin.frame(&host);

        assert_eq!(
            host.tells(),
            [
                (
                    ADA_SLOT,
                    "^7You have only completed ^666.7^7 percent of your games.".to_owned()
                ),
                (
                    ADA_SLOT,
                    "^7If you keep leaving you ^6will^7 be banned.".to_owned()
                )
            ]
        );
        plugin.client_loaded(&host, &loaded);
        plugin.frame(&host);
        assert_eq!(host.tells().len(), 2);
    }

    #[test]
    fn a_player_without_a_pending_warning_hears_nothing() {
        let host = leaver_server();
        let plugin = started(&host);

        plugin.client_loaded(&host, &ClientEvent::new(ADA_SLOT));
        plugin.frame(&host);

        assert_eq!(host.tells(), []);
    }

    #[test]
    fn the_countdown_announces_that_leavers_are_tracked() {
        let host = leaver_server();
        let plugin = started(&host);

        plugin.game_countdown(&host);

        assert_eq!(
            host.said(),
            ["Leavers are being kept track of. Repeat offenders ^6will^7 be banned."]
        );
        let quiet = server().with_cvar("qlx_leaverBan", "0");
        plugin.game_countdown(&quiet);
        assert_eq!(quiet.said(), Vec::<String>::new());
    }

    #[test]
    fn a_finished_game_counts_the_completed_games_and_names_the_leavers() {
        let host = leaver_server();
        let plugin = started(&host);
        start_the_game(&plugin, &host);
        assert_eq!(started_players(&plugin), [ADMIN, ADA]);

        game_end(&plugin, &host, false);

        assert_eq!(host.text(ADA_COMPLETED), Some("1".to_owned()));
        assert_eq!(host.said(), Vec::<String>::new());
        assert_eq!(started_players(&plugin), [ADMIN, ADA]);

        host.kick(ADA_SLOT, "").expect("Ada should be there");
        game_end(&plugin, &host, false);

        assert_eq!(host.text(ADA_LEFT), Some("1".to_owned()));
        assert_eq!(host.said(), ["^7Leavers: ^6Ada"]);
        assert_eq!(started_players(&plugin), Vec::<u64>::new());
    }

    #[test]
    fn an_aborted_game_forgets_the_players() {
        let host = leaver_server();
        let plugin = started(&host);
        start_the_game(&plugin, &host);

        game_end(&plugin, &host, true);

        assert_eq!(started_players(&plugin), Vec::<u64>::new());
        assert_eq!(host.text(ADA_COMPLETED), None);
    }

    #[test]
    fn leaving_with_uneven_teams_is_no_leave() {
        let host = server().with_player(PlayerInfo::new(CY_SLOT, "Cy", CY, Team::Red));
        let plugin = started(&host);
        start_the_game(&plugin, &host);

        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "disconnected"));

        assert_eq!(started_players(&plugin), [ADMIN, CY]);
    }

    #[test]
    fn leaving_with_even_teams_is_a_leave() {
        let host = server();
        let plugin = started(&host);
        start_the_game(&plugin, &host);

        plugin.client_disconnect(&host, &DisconnectEvent::new(ADA_SLOT, "disconnected"));

        assert_eq!(started_players(&plugin), [ADMIN, ADA]);
    }

    #[test]
    fn spectating_with_even_teams_is_no_leave() {
        let host = MemoryHost::default()
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Spectator))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue))
            .with_player(PlayerInfo::new(CY_SLOT, "Cy", CY, Team::Red));
        let plugin = started(&host);
        plugin.bans.players_start().extend([
            (ADMIN, "Admin".to_owned()),
            (ADA, "Ada".to_owned()),
            (CY, "Cy".to_owned()),
        ]);
        let switch = TeamSwitchEvent::new(ADMIN_SLOT, Team::Red, Team::Spectator);

        plugin.team_switch(&host, &switch);

        assert_eq!(started_players(&plugin), [ADA, CY]);
    }

    #[test]
    fn spectating_with_uneven_teams_is_a_leave() {
        let host = MemoryHost::default()
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Spectator))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue));
        let plugin = started(&host);
        plugin
            .bans
            .players_start()
            .extend([(ADMIN, "Admin".to_owned()), (ADA, "Ada".to_owned())]);
        let switch = TeamSwitchEvent::new(ADMIN_SLOT, Team::Red, Team::Spectator);

        plugin.team_switch(&host, &switch);

        assert_eq!(started_players(&plugin), [ADMIN, ADA]);
    }

    #[test]
    fn joining_a_running_game_makes_a_player_count_once() {
        let host = server()
            .with_player(PlayerInfo::new(CY_SLOT, "Cy", CY, Team::Blue))
            .with_game(in_progress());
        let plugin = started(&host);
        let joined = TeamSwitchEvent::new(CY_SLOT, Team::Spectator, Team::Blue);

        plugin.team_switch(&host, &joined);
        plugin.team_switch(&host, &joined);

        assert_eq!(started_players(&plugin), [CY]);
    }

    #[test]
    fn joining_before_the_game_runs_does_not_count() {
        let host = server().with_game(GameInfo::new("campgrounds", "ca"));
        let plugin = started(&host);

        plugin.team_switch(
            &host,
            &TeamSwitchEvent::new(ADA_SLOT, Team::Spectator, Team::Blue),
        );

        assert_eq!(started_players(&plugin), Vec::<u64>::new());
    }
}
