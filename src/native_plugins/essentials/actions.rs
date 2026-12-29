//! The commands of `essentials` that act on players and on the game.
//!
//! A player is given by the client ID or a part of the name. The commands run the console commands
//! of the server, as the Python plugin did, and answer in the channel they came from.

use alloc::sync::Arc;

use rand::RngExt;
use shinqlx_plugin_api::{
    CommandContext, CommandHandler, CommandOutcome, CommandSpec, GameState, Host, HostError,
    PlayerInfo, Resolution, Target, Team,
};

use crate::native_plugins::answers::tell_privately;

pub(super) type Command = (CommandSpec, Arc<dyn CommandHandler>);
type PlayerAction = fn(&dyn Host, &PlayerInfo) -> Result<(), HostError>;

const INVALID_ID: &str = "Invalid ID.";
const NO_GAME: &str = "There is no game running.";

fn team_name(team: Team) -> &'static str {
    match team {
        Team::Red => "red",
        Team::Blue => "blue",
        Team::Spectator => "spectator",
        _ => "free",
    }
}

fn finished(context: &CommandContext<'_>, result: Result<(), HostError>) -> CommandOutcome {
    if let Err(error) = result {
        context.reply(&format!("^1{error}"));
    }
    CommandOutcome::Done
}

/// The connected player that `text` names, or the outcome that ends the command when nobody is
/// named: the caller is told in a private message if `to_caller`, otherwise in the channel.
fn named_player(
    context: &CommandContext<'_>,
    text: &str,
    invalid: &str,
    to_caller: bool,
) -> Result<PlayerInfo, CommandOutcome> {
    match context.resolve(text) {
        Resolution::Target(Target::Connected(player)) => Ok(player),
        Resolution::Reported => Err(CommandOutcome::StopAll),
        _ if to_caller => {
            context.tell_caller(invalid);
            Err(CommandOutcome::StopAll)
        }
        _ => {
            context.reply(invalid);
            Err(CommandOutcome::Done)
        }
    }
}

fn act_on_player(context: &CommandContext<'_>, action: PlayerAction) -> CommandOutcome {
    let Some(text) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    match named_player(context, text, INVALID_ID, false) {
        Ok(player) => finished(context, action(context.host(), &player)),
        Err(outcome) => outcome,
    }
}

fn on_player(
    names: impl IntoIterator<Item = &'static str>,
    permission: i32,
    action: PlayerAction,
) -> Command {
    (
        CommandSpec::new(names)
            .with_permission(permission)
            .with_usage("<player>"),
        Arc::new(move |context: &CommandContext<'_>| act_on_player(context, action)),
    )
}

fn put(host: &dyn Host, player: &PlayerInfo, team: &str) -> Result<(), HostError> {
    host.execute(&format!("put {} {team}", player.client_id))
}

fn console(
    names: impl IntoIterator<Item = &'static str>,
    permission: i32,
    command: &'static str,
) -> Command {
    (
        CommandSpec::new(names).with_permission(permission),
        Arc::new(move |context: &CommandContext<'_>| {
            finished(context, context.host().execute(command))
        }),
    )
}

fn slap(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let Some(text) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let player = match named_player(context, text, INVALID_ID, true) {
        Ok(player) => player,
        Err(outcome) => return outcome,
    };

    let damage = match context.words().get(2).map(|damage| damage.parse::<i32>()) {
        None => 0,
        Some(Ok(damage)) => damage,
        Some(Err(_)) => {
            return tell_privately(context, "Invalid damage value.");
        }
    };
    let result = host.execute(&format!("slap {} {damage}", player.client_id));
    finished(context, result);
    CommandOutcome::StopAll
}

fn slay(context: &CommandContext<'_>) -> CommandOutcome {
    let Some(text) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let player = match named_player(context, text, INVALID_ID, true) {
        Ok(player) => player,
        Err(outcome) => return outcome,
    };
    finished(
        context,
        context
            .host()
            .execute(&format!("slay {}", player.client_id)),
    );
    CommandOutcome::StopAll
}

fn kick(context: &CommandContext<'_>) -> CommandOutcome {
    let reason = context.words().get(2..).unwrap_or_default().join(" ");
    let Some(text) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    match named_player(context, text, INVALID_ID, false) {
        Ok(player) => finished(context, context.host().kick(player.client_id, &reason)),
        Err(outcome) => outcome,
    }
}

fn mute(context: &CommandContext<'_>) -> CommandOutcome {
    let Some(text) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    match named_player(context, text, INVALID_ID, false) {
        Ok(player) if player.client_id == context.caller() => {
            context.reply("I refuse.");
            CommandOutcome::Done
        }
        Ok(player) => finished(
            context,
            context
                .host()
                .execute(&format!("mute {}", player.client_id)),
        ),
        Err(outcome) => outcome,
    }
}

fn switch(context: &CommandContext<'_>) -> CommandOutcome {
    let [_, first, second, ..] = context.words() else {
        return CommandOutcome::Usage;
    };
    let first = match named_player(context, first, "The first ID is invalid.", false) {
        Ok(player) => player,
        Err(outcome) => return outcome,
    };
    let second = match named_player(context, second, "The second ID is invalid.", false) {
        Ok(player) => player,
        Err(outcome) => return outcome,
    };
    if first.team == second.team {
        context.reply("Both players are on the same team.");
        return CommandOutcome::Done;
    }

    let host = context.host();
    let result = host
        .execute(&format!(
            "put {} {}",
            first.client_id,
            team_name(second.team)
        ))
        .and_then(|()| {
            host.execute(&format!(
                "put {} {}",
                second.client_id,
                team_name(first.team)
            ))
        });
    finished(context, result)
}

fn random(context: &CommandContext<'_>) -> CommandOutcome {
    let Some(limit) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let Ok(limit @ 1..) = limit.parse::<i64>() else {
        return tell_privately(context, "Invalid upper limit. Use a positive integer.");
    };

    let number = rand::rng().random_range(1..=limit);
    context.reply(&format!("^3Random number is: ^5{number}"));
    CommandOutcome::Done
}

fn change_lock(context: &CommandContext<'_>, command: &str) -> CommandOutcome {
    let team = match context.words().get(1) {
        None => None,
        Some(team) => match team
            .chars()
            .next()
            .map(|initial| initial.to_ascii_lowercase())
        {
            Some('s') => Some("spectator"),
            Some('r') => Some("red"),
            Some('b') => Some("blue"),
            _ => {
                return tell_privately(context, "Invalid team.");
            }
        },
    };
    let command = team.map_or_else(|| command.to_owned(), |team| format!("{command} {team}"));
    finished(context, context.host().execute(&command))
}

enum Phase {
    NoGame,
    Warmup,
    Running,
}

fn phase(host: &dyn Host) -> Phase {
    match host.game() {
        None => Phase::NoGame,
        Some(game) if game.state == Some(GameState::Warmup) => Phase::Warmup,
        Some(_) => Phase::Running,
    }
}

fn allready(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    match phase(host) {
        Phase::NoGame => context.reply(NO_GAME),
        Phase::Warmup => return finished(context, host.execute("allready")),
        Phase::Running => context.reply("But the game's already in progress, you silly goose!"),
    }
    CommandOutcome::Done
}

fn abort(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    match phase(host) {
        Phase::NoGame => context.reply(NO_GAME),
        Phase::Warmup => context.reply("But the game isn't even on, you doofus!"),
        Phase::Running => return finished(context, host.execute("map_restart")),
    }
    CommandOutcome::Done
}

fn change_map(context: &CommandContext<'_>) -> CommandOutcome {
    let words = context.words();
    let Some(map) = words.get(1) else {
        return CommandOutcome::Usage;
    };
    for (name, value) in [("new_map", Some(map)), ("factory", words.get(2))] {
        if value.is_some_and(|value| value.contains([';', '"'])) {
            context.reply(&format!(
                "{name} must not contain ';', '\"' or line breaks."
            ));
            return CommandOutcome::Done;
        }
    }

    let command = words.get(2).map_or_else(
        || format!("map {map}"),
        |factory| format!("map {map} {factory}"),
    );
    finished(context, context.host().execute(&command))
}

fn teamsize(context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let Some(size) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let Ok(size) = size.parse::<i32>() else {
        context.reply("^7Unintelligible size.");
        return CommandOutcome::Done;
    };
    if matches!(phase(host), Phase::NoGame) {
        context.reply(NO_GAME);
        return CommandOutcome::Done;
    }

    if let Err(error) = host.set_cvar("teamsize", &size.to_string()) {
        return finished(context, Err(error));
    }
    let caller = host
        .player(context.caller())
        .map(|player| player.name)
        .unwrap_or_default();
    let _ = host.say(&format!(
        "The teamsize has been set to ^6{size}^7 by {caller}."
    ));
    CommandOutcome::StopAll
}

/// The commands, to be registered with the host.
pub(super) fn commands() -> Vec<Command> {
    vec![
        console(["shuffle"], 1, "forceshuffle"),
        console(["pause", "timeout"], 1, "pause"),
        console(["unpause", "timein"], 1, "unpause"),
        (
            CommandSpec::new(["slap"])
                .with_permission(2)
                .with_usage("<player> [damage]"),
            Arc::new(slap),
        ),
        (
            CommandSpec::new(["slay"])
                .with_permission(2)
                .with_usage("<player>"),
            Arc::new(slay),
        ),
        (
            CommandSpec::new(["kick"])
                .with_permission(2)
                .with_usage("<player>"),
            Arc::new(kick),
        ),
        on_player(["kickban", "tempban"], 2, |host, player| {
            host.execute(&format!("tempban {}", player.client_id))
        }),
        (
            CommandSpec::new(["random"])
                .with_permission(1)
                .with_usage("<limit>"),
            Arc::new(random),
        ),
        (
            CommandSpec::new(["switch"])
                .with_permission(1)
                .with_usage("<player> <player>"),
            Arc::new(switch),
        ),
        on_player(["red"], 1, |host, player| put(host, player, "red")),
        on_player(["blue"], 1, |host, player| put(host, player, "blue")),
        on_player(["spectate", "spec", "spectator"], 1, |host, player| {
            put(host, player, "spectator")
        }),
        on_player(["free"], 1, |host, player| put(host, player, "free")),
        on_player(["addmod"], 5, |host, player| {
            host.execute(&format!("addmod {}", player.client_id))
        }),
        on_player(["addadmin"], 5, |host, player| {
            host.execute(&format!("addadmin {}", player.client_id))
        }),
        on_player(["demote"], 5, |host, player| {
            host.execute(&format!("demote {}", player.client_id))
        }),
        (
            CommandSpec::new(["mute"])
                .with_permission(1)
                .with_usage("<player>"),
            Arc::new(mute),
        ),
        on_player(["unmute"], 1, |host, player| {
            host.execute(&format!("unmute {}", player.client_id))
        }),
        (
            CommandSpec::new(["lock"])
                .with_permission(1)
                .with_usage("[team]"),
            Arc::new(|context: &CommandContext<'_>| change_lock(context, "lock")),
        ),
        (
            CommandSpec::new(["unlock"])
                .with_permission(1)
                .with_usage("[team]"),
            Arc::new(|context: &CommandContext<'_>| change_lock(context, "unlock")),
        ),
        (
            CommandSpec::new(["allready"]).with_permission(2),
            Arc::new(allready),
        ),
        (
            CommandSpec::new(["abort"]).with_permission(2),
            Arc::new(abort),
        ),
        (
            CommandSpec::new(["map", "changemap"])
                .with_permission(2)
                .with_usage("<mapname> [factory]"),
            Arc::new(change_map),
        ),
        (
            CommandSpec::new(["teamsize", "ts"])
                .with_permission(2)
                .with_usage("<size>"),
            Arc::new(teamsize),
        ),
    ]
}

#[cfg(test)]
mod actions_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, CommandOutcome, GameInfo, GameState, Host, PlayerInfo, Plugin, Team,
    };

    use super::super::Essentials;

    const ADMIN: u64 = 76_561_198_000_000_001;
    const ADA: u64 = 76_561_198_000_000_002;
    const BOB: u64 = 76_561_198_000_000_003;
    const ADMIN_SLOT: ClientId = ClientId::new(1);
    const ADA_SLOT: ClientId = ClientId::new(2);
    const BOB_SLOT: ClientId = ClientId::new(3);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(ADMIN_SLOT, "Admin", ADMIN, Team::Red))
            .with_player(PlayerInfo::new(ADA_SLOT, "^3Ada^7", ADA, Team::Blue))
            .with_player(PlayerInfo::new(BOB_SLOT, "Bob", BOB, Team::Red))
            .with_text("minqlx:players:76561198000000001:permission", "5")
    }

    fn game(state: Option<GameState>) -> GameInfo {
        let mut game = GameInfo::new("campgrounds", "ca");
        game.state = state;
        game
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        if host.registered_commands().is_empty() {
            Essentials::default().init(host);
        }
        let run = host
            .run_command(ADMIN_SLOT, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    #[rstest]
    #[case("!shuffle", "forceshuffle")]
    #[case("!pause", "pause")]
    #[case("!timeout", "pause")]
    #[case("!unpause", "unpause")]
    #[case("!timein", "unpause")]
    #[case("!lock", "lock")]
    #[case("!unlock", "unlock")]
    #[case("!lock s", "lock spectator")]
    #[case("!lock Red", "lock red")]
    #[case("!unlock blue", "unlock blue")]
    #[case("!tempban ada", "tempban 2")]
    #[case("!kickban 2", "tempban 2")]
    #[case("!red ada", "put 2 red")]
    #[case("!blue bob", "put 3 blue")]
    #[case("!spec 3", "put 3 spectator")]
    #[case("!spectator bob", "put 3 spectator")]
    #[case("!free ada", "put 2 free")]
    #[case("!addmod ada", "addmod 2")]
    #[case("!addadmin ada", "addadmin 2")]
    #[case("!demote ada", "demote 2")]
    #[case("!unmute ada", "unmute 2")]
    #[case("!mute ada", "mute 2")]
    #[case("!map campgrounds", "map campgrounds")]
    #[case("!changemap campgrounds ffa", "map campgrounds ffa")]
    fn the_commands_run_the_console_command_of_the_python_plugin(
        #[case] message: &str,
        #[case] expected: &str,
    ) {
        let host = server();

        let (outcome, replies) = run(&host, message);

        assert_eq!(host.executed(), vec![expected.to_owned()]);
        assert_eq!(replies, Vec::<String>::new());
        assert_eq!(outcome, CommandOutcome::Done);
    }

    #[test]
    fn the_commands_are_registered_with_the_permissions_and_aliases_of_the_python_plugin() {
        let host = server();
        let plugin = Essentials::default();
        plugin.init(&host);

        let mut registered: Vec<(String, i32)> = host
            .registered_commands()
            .iter()
            .map(|spec| (spec.names.join("|"), spec.permission))
            .collect();
        registered.sort();

        for expected in [
            ("abort", 2),
            ("addadmin", 5),
            ("addmod", 5),
            ("allready", 2),
            ("blue", 1),
            ("demote", 5),
            ("free", 1),
            ("kick", 2),
            ("kickban|tempban", 2),
            ("lock", 1),
            ("map|changemap", 2),
            ("mute", 1),
            ("pause|timeout", 1),
            ("random", 1),
            ("red", 1),
            ("shuffle", 1),
            ("slap", 2),
            ("slay", 2),
            ("spectate|spec|spectator", 1),
            ("switch", 1),
            ("teamsize|ts", 2),
            ("unlock", 1),
            ("unmute", 1),
            ("unpause|timein", 1),
        ] {
            assert!(
                registered.contains(&(expected.0.to_owned(), expected.1)),
                "{expected:?} is not registered"
            );
        }
    }

    #[rstest]
    #[case("!kick")]
    #[case("!kickban")]
    #[case("!red")]
    #[case("!mute")]
    #[case("!slap")]
    #[case("!slay")]
    #[case("!switch ada")]
    #[case("!random")]
    #[case("!map")]
    #[case("!teamsize")]
    #[case("!addmod")]
    fn commands_without_their_arguments_ask_for_the_usage(#[case] message: &str) {
        let host = server().with_game(game(Some(GameState::InProgress)));

        let (outcome, _) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Usage);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[rstest]
    #[case("!kick 9")]
    #[case("!red 76561198000000042")]
    #[case("!mute 40")]
    #[case("!demote 7")]
    fn an_id_that_nobody_has_is_invalid_in_the_channel(#[case] message: &str) {
        let host = server();

        let (outcome, replies) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec!["Invalid ID.".to_owned()]);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    fn a_name_that_nobody_has_is_reported_to_the_caller() {
        let host = server();

        let (outcome, _) = run(&host, "!kick zed");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tell_texts(),
            vec!["Sorry, but no players matched your tokens: zed.".to_owned()]
        );
        assert_eq!(host.kicks(), vec![]);
    }

    #[test]
    fn kick_removes_the_player_with_the_reason() {
        let host = server();

        let (outcome, _) = run(&host, "!kick ada being rude to everybody");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(
            host.kicks(),
            vec![(ADA_SLOT, "being rude to everybody".to_owned())]
        );
    }

    #[test]
    fn kick_without_a_reason_has_an_empty_one() {
        let host = server();

        run(&host, "!kick 2");

        assert_eq!(host.kicks(), vec![(ADA_SLOT, String::new())]);
    }

    #[rstest]
    #[case("!slap ada", "slap 2 0")]
    #[case("!slap ada 25", "slap 2 25")]
    #[case("!slap bob -5", "slap 3 -5")]
    fn slap_hurts_the_player_and_ends_the_command(#[case] message: &str, #[case] expected: &str) {
        let host = server();

        let (outcome, _) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.executed(), vec![expected.to_owned()]);
    }

    #[test]
    fn slap_tells_the_caller_about_a_damage_that_is_no_number() {
        let host = server();

        let (outcome, _) = run(&host, "!slap ada lots");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.tell_texts(), vec!["Invalid damage value.".to_owned()]);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[rstest]
    #[case("!slap ada lots", "Invalid damage value.")]
    #[case("!random lots", "Invalid upper limit. Use a positive integer.")]
    #[case("!lock green", "Invalid team.")]
    #[case("!slap 40", "Invalid ID.")]
    #[case("!slap nobody", "Sorry, but no players matched your tokens: nobody.")]
    fn the_console_is_told_what_is_wrong_in_its_own_channel(
        #[case] message: &str,
        #[case] expected: &str,
    ) {
        let host = server();
        Essentials::default().init(&host);

        let run = host
            .run_command(ClientId::new(-1), Channel::Console, message)
            .expect("the command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert_eq!(run.replies.last().map(String::as_str), Some(expected));
        assert!(host.tells().is_empty());
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    fn slap_and_slay_tell_the_caller_about_an_invalid_id() {
        let host = server();

        let (slapped, _) = run(&host, "!slap 9");
        let (slain, _) = run(&host, "!slay 9");

        assert_eq!(
            (slapped, slain),
            (CommandOutcome::StopAll, CommandOutcome::StopAll)
        );
        assert_eq!(host.tell_texts(), vec!["Invalid ID.".to_owned(); 2]);
    }

    #[test]
    fn slay_kills_the_player_and_ends_the_command() {
        let host = server();

        let (outcome, _) = run(&host, "!slay bob");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.executed(), vec!["slay 3".to_owned()]);
    }

    #[test]
    fn muting_oneself_is_refused() {
        let host = server();

        let (outcome, replies) = run(&host, "!mute admin");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec!["I refuse.".to_owned()]);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    fn switch_swaps_the_teams_of_two_players() {
        let host = server();

        let (outcome, _) = run(&host, "!switch ada bob");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(
            host.executed(),
            vec!["put 2 red".to_owned(), "put 3 blue".to_owned()]
        );
    }

    #[test]
    fn switch_does_nothing_for_players_in_the_same_team() {
        let host = server();

        let (_, replies) = run(&host, "!switch admin bob");

        assert_eq!(
            replies,
            vec!["Both players are on the same team.".to_owned()]
        );
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[rstest]
    #[case("!switch 9 bob", "The first ID is invalid.")]
    #[case("!switch ada 9", "The second ID is invalid.")]
    fn switch_names_the_invalid_id(#[case] message: &str, #[case] expected: &str) {
        let host = server();

        let (_, replies) = run(&host, message);

        assert_eq!(replies, vec![expected.to_owned()]);
    }

    #[test]
    fn random_announces_a_number_up_to_the_limit() {
        let host = server();

        let (outcome, replies) = run(&host, "!random 1");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec!["^3Random number is: ^51".to_owned()]);
    }

    #[rstest]
    #[case("0")]
    #[case("-3")]
    #[case("many")]
    fn random_needs_a_positive_limit(#[case] limit: &str) {
        let host = server();

        let (outcome, _) = run(&host, &format!("!random {limit}"));

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.tell_texts(),
            vec!["Invalid upper limit. Use a positive integer.".to_owned()]
        );
    }

    #[test]
    fn locking_an_unknown_team_is_refused() {
        let host = server();

        let (outcome, _) = run(&host, "!lock yellow");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.tell_texts(), vec!["Invalid team.".to_owned()]);
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[rstest]
    #[case(None, "There is no game running.", None)]
    #[case(
        Some(GameState::InProgress),
        "But the game's already in progress, you silly goose!",
        None
    )]
    #[case(
        Some(GameState::Countdown),
        "But the game's already in progress, you silly goose!",
        None
    )]
    #[case(Some(GameState::Warmup), "", Some("allready"))]
    fn allready_only_works_during_warmup(
        #[case] state: Option<GameState>,
        #[case] reply: &str,
        #[case] executed: Option<&str>,
    ) {
        let host = state.map_or_else(server, |state| server().with_game(game(Some(state))));

        let (_, replies) = run(&host, "!allready");

        assert_eq!(replies.first().map(String::as_str).unwrap_or(""), reply);
        assert_eq!(
            host.executed(),
            executed.map(str::to_owned).into_iter().collect::<Vec<_>>()
        );
    }

    #[rstest]
    #[case(None, "There is no game running.", None)]
    #[case(
        Some(GameState::Warmup),
        "But the game isn't even on, you doofus!",
        None
    )]
    #[case(Some(GameState::InProgress), "", Some("map_restart"))]
    fn abort_only_works_during_a_game(
        #[case] state: Option<GameState>,
        #[case] reply: &str,
        #[case] executed: Option<&str>,
    ) {
        let host = state.map_or_else(server, |state| server().with_game(game(Some(state))));

        let (_, replies) = run(&host, "!abort");

        assert_eq!(replies.first().map(String::as_str).unwrap_or(""), reply);
        assert_eq!(
            host.executed(),
            executed.map(str::to_owned).into_iter().collect::<Vec<_>>()
        );
    }

    #[rstest]
    #[case("!map a;quit", "new_map")]
    #[case("!map campgrounds ca\"x", "factory")]
    fn a_map_with_a_separator_is_refused(#[case] message: &str, #[case] name: &str) {
        let host = server();

        let (_, replies) = run(&host, message);

        assert_eq!(
            replies,
            vec![format!("{name} must not contain ';', '\"' or line breaks.")]
        );
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    fn teamsize_sets_the_size_and_announces_it() {
        let host = server().with_game(game(Some(GameState::InProgress)));

        let (outcome, _) = run(&host, "!ts 4");

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(
            host.said(),
            vec!["The teamsize has been set to ^64^7 by Admin.".to_owned()]
        );
        assert_eq!(host.cvar("teamsize"), Ok(Some("4".to_owned())));
    }

    #[rstest]
    #[case("!teamsize big", "^7Unintelligible size.")]
    #[case("!teamsize 4", "There is no game running.")]
    fn teamsize_reports_problems(#[case] message: &str, #[case] expected: &str) {
        let host = server();

        let (outcome, replies) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, vec![expected.to_owned()]);
        assert_eq!(host.said(), Vec::<String>::new());
    }
}
