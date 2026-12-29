use core::hint::cold_path;

use rand::RngExt;
use shinqlx_plugin_api as api;
use tap::{TapOptional, TryConv};

use crate::domain::player_control::{PlayerChange, PlayerEvent};
use crate::fixes::reliable_guard::RELIABLE_GUARD;
use crate::fixes::scoreboard_trim::TRIM_COUNTERS;
use crate::fixes::{reliable_guard, scoreboard_trim};
use crate::prelude::*;
use crate::python::prelude::*;
use crate::python::{CUSTOM_COMMAND_HANDLER, PluginCommandEntry};
use crate::rust_plugins::PluginHost;
use crate::{composition, python};

fn print(text: &str) {
    let _ = composition::console().print(text);
}

fn broadcast(command: &str) {
    let _ = composition::console().broadcast(command);
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_send_server_command() {
    if let Some(cmd_args) = composition::command_line().args() {
        broadcast(&format!("{cmd_args}\n"));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_center_print() {
    if let Some(cmd_args) = composition::command_line().args() {
        broadcast(&format!("cp \"{cmd_args}\"\n"));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_regular_print() {
    if let Some(cmd_args) = composition::command_line().args() {
        broadcast(&format!("print \"{cmd_args}\n\"\n"));
    }
}

/// The player in the first argument: a client ID, `id:3`, a Steam ID or a part of the name, as in the
/// commands of the plugins. Tells the console what is wrong with the arguments if there is none.
fn client_id_argument() -> Option<i32> {
    let Ok(maxclients) = composition::players().max_clients() else {
        cold_path();
        return None;
    };
    let command_line = composition::command_line();

    if command_line.argc() < 2 {
        let command_name = command_line.argv(0)?;
        print(&format!("Usage: {command_name} <player> [damage]\n"));
        return None;
    }

    let text = command_line.argv(1)?;
    if let Some(client_id) = text
        .parse::<i32>()
        .ok()
        .filter(|client_id| (0..maxclients).contains(client_id))
    {
        return Some(client_id);
    }

    match api::resolve_reporting(&PluginHost, &text, &|message| {
        print(&format!("{message}\n"));
    }) {
        api::Resolution::Target(api::Target::Connected(player)) => Some(player.client_id.get()),
        api::Resolution::Target(_) => {
            print("The player is currently not active.\n");
            None
        }
        api::Resolution::UnknownClientId => {
            print(&format!("{}\n", api::INVALID_CLIENT_ID));
            None
        }
        _ => None,
    }
}

/// The health of the player, unless the player is not in the game or dead.
fn health_of_active_player(client_id: i32) -> Option<i32> {
    let entity = client_id.try_conv::<GameEntity>().ok()?;
    let health = entity
        .in_use()
        .then(|| entity.get_health())
        .filter(|&health| health > 0);
    if health.is_none() {
        print("The player is currently not active.\n");
    }
    health
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_slap() {
    let Some(client_id) = client_id_argument() else {
        return;
    };
    let command_line = composition::command_line();
    let dmg = if command_line.argc() > 2 {
        command_line
            .argv(2)
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0)
    } else {
        0
    };
    let Some(old_health) = health_of_active_player(client_id) else {
        return;
    };

    print("Slapping...\n");

    #[cfg_attr(
        test,
        allow(
            irrefutable_let_patterns,
            reason = "the conversion is infallible for the mocked types"
        )
    )]
    let Ok(client) = client_id.try_conv::<Client>() else {
        cold_path();
        return;
    };
    let message = if dmg != 0 {
        format!(
            "print \"{}^7 was slapped for {} damage!\n\"\n",
            client.get_name(),
            dmg
        )
    } else {
        format!("print \"{}^7 was slapped\n\"\n", client.get_name())
    };
    broadcast(&message);

    let player_control = composition::player_control();
    let mut rng = rand::rng();
    let velocity = [
        rng.random_range(-1.0..=1.0) * 200.0,
        rng.random_range(-1.0..=1.0) * 200.0,
        300.0,
    ];
    if player_control
        .apply(client_id, PlayerChange::Velocity(velocity))
        .is_err()
    {
        cold_path();
        return;
    }
    if dmg > 0 {
        let _ = player_control.apply(client_id, PlayerChange::Health(old_health - dmg));
        if old_health <= dmg {
            let _ = player_control.apply(client_id, PlayerChange::Event(PlayerEvent::Death));
            return;
        }
    }
    let _ = player_control.apply(client_id, PlayerChange::Event(PlayerEvent::Pain));
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_slay() {
    let Some(client_id) = client_id_argument() else {
        return;
    };
    if health_of_active_player(client_id).is_none() {
        return;
    }

    print("Slaying player...\n");

    #[cfg_attr(
        test,
        allow(
            irrefutable_let_patterns,
            reason = "the conversion is infallible for the mocked types"
        )
    )]
    let Ok(client) = client_id.try_conv::<Client>() else {
        cold_path();
        return;
    };
    broadcast(&format!("print \"{}^7 was slain!\n\"\n", client.get_name()));

    let player_control = composition::player_control();
    let _ = player_control.apply(client_id, PlayerChange::Health(-40));
    let _ = player_control.apply(client_id, PlayerChange::Event(PlayerEvent::Gib));
}

/// Executes a pyshinqlx command as if it were the owner executing it.
/// The output appears in the console.
#[unsafe(no_mangle)]
pub extern "C" fn cmd_py_rcon() {
    let Some(commands) = composition::command_line().args() else {
        cold_path();
        return;
    };

    composition::game_events().rcon(&commands);
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_py_command() {
    CUSTOM_COMMAND_HANDLER
        .load()
        .as_ref()
        .tap_some(|&custom_command_handler| {
            let cmd_args = composition::command_line().args();

            Python::attach(|py| {
                let result = match cmd_args {
                    None => custom_command_handler.call0(py),
                    Some(args) => custom_command_handler.call1(py, (args,)),
                };

                if result.is_err() || result.is_ok_and(|value| python::is_false(value.bind(py))) {
                    print(
                        "The command failed to be executed. pyshinqlx found no handler.
",
                    );
                }
            });
        });
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_restart_python() {
    print(
        "Restarting Python...
",
    );

    let scripting = composition::scripting();
    match scripting.is_initialized() {
        true if scripting.reload().is_ok() => {
            // shinqlx initializes after the first new game starts, but since the game already
            // start, we manually trigger the event to make it initialize properly.
            composition::game_events().new_game(false);
        }
        false if scripting.initialize().is_ok() => {
            // shinqlx initializes after the first new game starts, but since the game already
            // start, we manually trigger the event to make it initialize properly.
            composition::game_events().new_game(false);
        }
        _ => (),
    }
}

/// Prints the counters of the reliable guard, or resets them with the argument `reset`.
#[unsafe(no_mangle)]
pub extern "C" fn cmd_reliable_guard() {
    if asks_for_reset(composition::command_line().args()) {
        RELIABLE_GUARD.reset_stats();
        print(
            "Reliable guard counters reset.
",
        );
        return;
    }

    print(&reliable_guard::status_report());
}

/// Prints how often the scoreboard trim cut a scoreboard, or resets the counters with the argument `reset`.
#[unsafe(no_mangle)]
pub extern "C" fn cmd_scoreboard_trim() {
    if asks_for_reset(composition::command_line().args()) {
        TRIM_COUNTERS.reset();
        print(
            "Scoreboard trim counters reset.
",
        );
        return;
    }

    print(&scoreboard_trim::status_report());
}

fn asks_for_reset(args: Option<String>) -> bool {
    args.is_some_and(|args| args.trim().eq_ignore_ascii_case("reset"))
}

/// One line per command, `name (plugin Plugin, permission 0)  usage`, sorted by plugin and name, then the count.
///
/// `plugin` limits the list to the commands of one plugin, ignoring the case.
fn plugin_commands_listing(
    entries: &[PluginCommandEntry],
    command_prefix: &str,
    plugin: Option<&str>,
) -> String {
    let mut shown: Vec<&PluginCommandEntry> = entries
        .iter()
        .filter(|entry| plugin.is_none_or(|wanted| entry.plugin.eq_ignore_ascii_case(wanted)))
        .collect();
    shown.sort_by_key(|entry| (entry.plugin.to_lowercase(), entry.name.to_lowercase()));

    let lines = shown
        .iter()
        .map(|entry| {
            let usage = if entry.usage.is_empty() {
                String::new()
            } else {
                format!("  {}", entry.usage)
            };
            let prefix = if entry.prefix { command_prefix } else { "" };
            format!(
                "{prefix}{} (plugin {}, permission {}){usage}\n",
                entry.name, entry.plugin, entry.permission
            )
        })
        .collect::<String>();
    format!("{lines}{} plugin commands\n", shown.len())
}

/// Lists the commands of the loaded plugins, or only those of the plugin that is given as the argument.
///
/// The commands run with `qlx <command>`; the list ends with the count, so `ql_rcon` knows where it stops.
#[unsafe(no_mangle)]
pub extern "C" fn cmd_plugin_commands() {
    let argument = composition::command_line().args();
    let plugin = argument
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let command_prefix = composition::cvars()
        .get("qlx_commandPrefix")
        .ok()
        .flatten()
        .unwrap_or_else(|| "!".to_string());
    let listing =
        plugin_commands_listing(&python::plugin_command_entries(), &command_prefix, plugin);
    for line in listing.split_inclusive('\n') {
        print(line);
    }
}

#[cfg(test)]
mod plugin_commands_listing_tests {
    use super::plugin_commands_listing;
    use crate::python::PluginCommandEntry;

    fn entry(name: &str, plugin: &str, permission: i32, usage: &str) -> PluginCommandEntry {
        PluginCommandEntry {
            name: name.to_string(),
            plugin: plugin.to_string(),
            permission,
            usage: usage.to_string(),
            prefix: true,
        }
    }

    #[test]
    fn the_listing_is_sorted_by_plugin_and_name_and_ends_with_the_count() {
        let entries = [
            entry("slap", "fun", 3, "<player> [damage]"),
            entry("ban", "ban", 5, ""),
            entry("unban", "ban", 5, "<player>"),
        ];

        assert_eq!(
            plugin_commands_listing(&entries, "!", None),
            "!ban (plugin ban, permission 5)\n\
            !unban (plugin ban, permission 5)  <player>\n\
            !slap (plugin fun, permission 3)  <player> [damage]\n3 plugin commands\n"
        );
    }

    #[test]
    fn commands_without_the_prefix_are_listed_as_they_are_typed() {
        let mut command = entry("version", "plugin", 0, "");
        command.prefix = false;

        assert_eq!(
            plugin_commands_listing(&[command], "!", None),
            "version (plugin plugin, permission 0)\n1 plugin commands\n"
        );
    }

    #[test]
    fn the_listing_can_be_limited_to_one_plugin_ignoring_the_case() {
        let entries = [entry("slap", "Fun", 3, ""), entry("ban", "ban", 5, "")];

        assert_eq!(
            plugin_commands_listing(&entries, "!", Some("fun")),
            "!slap (plugin Fun, permission 3)\n1 plugin commands\n"
        );
        assert_eq!(
            plugin_commands_listing(&entries, "!", Some("nothing")),
            "0 plugin commands\n"
        );
    }
}

#[cfg(test)]
mod commands_tests {
    use mockall::predicate;
    use pyo3::intern;
    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{
        cmd_center_print, cmd_plugin_commands, cmd_py_command, cmd_py_rcon, cmd_regular_print,
        cmd_reliable_guard, cmd_restart_python, cmd_scoreboard_trim, cmd_send_server_command,
        cmd_slap, cmd_slay,
    };
    use crate::composition::{CommandLineReset, ConsoleReset};
    use crate::domain::player_control::PlayerEvent;
    use crate::domain::players::CLIENT_ACTIVE;
    use crate::domain::scripting::PythonInitializationError;
    use crate::domain::scripting::memory::ScriptingCall;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::ReplacedGlobal;
    use crate::python::{COMMANDS, CUSTOM_COMMAND_HANDLER, pyshinqlx_test_support};
    use crate::test_prelude::*;

    /// Puts the typed command line and a console that remembers its output in place.
    fn typed(line: &str) -> (MemoryConsole, (ConsoleReset, CommandLineReset)) {
        let console = MemoryConsole::default();
        let guards = (
            replace_console(console.clone()),
            replace_command_line(MemoryCommandLine::default().typed(line)),
        );
        (console, guards)
    }

    fn sixteen_players() -> impl Drop {
        replace_players(MemoryPlayers::default().with_max_clients(16))
    }

    #[test]
    #[serial]
    fn cmd_reliable_guard_without_engine_does_nothing_harmful() {
        cmd_reliable_guard();
    }

    #[test]
    #[serial]
    fn cmd_reliable_guard_resets_the_counters() {
        let (console, _guards) = typed("reliable Reset");

        cmd_reliable_guard();

        assert_eq!(console.printed(), ["Reliable guard counters reset.\n"]);
    }

    #[test]
    #[serial]
    fn cmd_reliable_guard_prints_the_counters() {
        let (console, _guards) = typed("reliable");

        cmd_reliable_guard();

        let printed = console.printed();
        assert_eq!(printed.len(), 1);
        assert!(printed[0].starts_with("Reliable guard: "));
    }

    #[test]
    #[serial]
    fn cmd_scoreboard_trim_resets_the_counters() {
        let (console, _guards) = typed("scoreboard reset");

        cmd_scoreboard_trim();

        assert_eq!(console.printed(), ["Scoreboard trim counters reset.\n"]);
    }

    #[test]
    #[serial]
    fn cmd_scoreboard_trim_prints_the_counters() {
        let (console, _guards) = typed("scoreboard");

        cmd_scoreboard_trim();

        let printed = console.printed();
        assert_eq!(printed.len(), 1);
        assert!(printed[0].starts_with("Scoreboard trim: "));
    }

    #[test]
    #[serial]
    fn cmd_plugin_commands_without_plugins_prints_only_the_count() {
        let _commands = ReplacedGlobal::new(&COMMANDS, None);
        let _cvars = replace_cvars(MemoryCvars::default());
        let (console, _guards) = typed("plugincmds ban");

        cmd_plugin_commands();

        assert_eq!(console.printed(), ["0 plugin commands\n"]);
    }

    #[test]
    #[serial]
    fn cmd_send_server_command_with_no_args() {
        let (console, _guards) = typed("cmd");

        cmd_send_server_command();

        assert_eq!(console.broadcasts(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    fn cmd_send_server_command_with_server_command() {
        let (console, _guards) = typed("cmd asdf");

        cmd_send_server_command();

        assert_eq!(console.broadcasts(), ["asdf\n"]);
    }

    #[test]
    #[serial]
    fn cmd_center_print_with_no_args() {
        let (console, _guards) = typed("cp");

        cmd_center_print();

        assert_eq!(console.broadcasts(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    fn cmd_center_print_with_server_command() {
        let (console, _guards) = typed("cp asdf");

        cmd_center_print();

        assert_eq!(console.broadcasts(), ["cp \"asdf\"\n"]);
    }

    #[test]
    #[serial]
    fn cmd_regular_print_with_no_args() {
        let (console, _guards) = typed("print");

        cmd_regular_print();

        assert_eq!(console.broadcasts(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    fn cmd_regular_print_with_server_command() {
        let (console, _guards) = typed("print asdf");

        cmd_regular_print();

        assert_eq!(console.broadcasts(), ["print \"asdf\n\"\n"]);
    }

    #[test]
    #[serial]
    fn cmd_slap_with_no_main_engine() {
        cmd_slap();
    }

    fn controlled_player() -> (MemoryPlayerControl, impl Drop) {
        let control = MemoryPlayerControl::default().with_player(2);
        let reset = replace_player_control(control.clone());
        (control, reset)
    }

    /// The changes after the random velocity of a slap.
    fn applied_after_the_velocity(control: &MemoryPlayerControl) -> Vec<(i32, PlayerChange)> {
        let applied = control.applied();
        assert!(
            matches!(applied.first(), Some((2, PlayerChange::Velocity(velocity))) if velocity[2] == 300.0)
        );
        applied[1..].to_vec()
    }

    #[test]
    #[serial]
    fn cmd_slap_with_too_few_args() {
        let _players = sixteen_players();
        let (console, _guards) = typed("!slap");

        cmd_slap();

        assert_eq!(console.printed(), ["Usage: !slap <player> [damage]\n"]);
    }

    #[rstest]
    #[case("-1", "Invalid client ID. Use either a client ID or a SteamID64.\n")]
    #[case("42", "Invalid client ID. Use either a client ID or a SteamID64.\n")]
    #[case("2147483648", "The player is currently not active.\n")]
    #[case("nobody", "Sorry, but no players matched your tokens: nobody.\n")]
    #[serial]
    fn cmd_slap_with_unusable_player(#[case] player: &str, #[case] answer: &str) {
        let _players = sixteen_players();
        let (console, _guards) = typed(&format!("slap {player}"));

        cmd_slap();

        assert_eq!(console.printed(), [answer]);
    }

    #[test]
    #[serial]
    fn cmd_slap_with_game_entity_not_in_use() {
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(false, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
        assert_eq!(control.applied(), []);
    }

    #[test]
    #[serial]
    fn cmd_slap_with_game_entity_no_health() {
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(0, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
        assert_eq!(control.applied(), []);
    }

    fn slapped_client() -> impl Drop {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(2))
            .return_once(|_| {
                let mut client_mock = MockClient::default();
                client_mock
                    .expect_get_name()
                    .return_const("Slapped Player")
                    .times(1);
                client_mock
            })
            .times(1);
        client_from_ctx
    }

    #[test]
    #[serial]
    fn cmd_slap_with_no_damage_provided_slaps() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped\n\"\n"]
        );
        assert_eq!(
            applied_after_the_velocity(&control),
            [(2, PlayerChange::Event(PlayerEvent::Pain))]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_provided_damage_slaps() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2 1");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped for 1 damage!\n\"\n"]
        );
        assert_eq!(
            applied_after_the_velocity(&control),
            [
                (2, PlayerChange::Health(199)),
                (2, PlayerChange::Event(PlayerEvent::Pain))
            ]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_provided_damage_provided_slaps_and_kills() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2 666");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped for 666 damage!\n\"\n"]
        );
        assert_eq!(
            applied_after_the_velocity(&control),
            [
                (2, PlayerChange::Health(-466)),
                (2, PlayerChange::Event(PlayerEvent::Death))
            ]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_unparseable_provided_damage_slaps() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slap 2 2147483648");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .run(predicate::eq(2), || {
                cmd_slap();
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped\n\"\n"]
        );
        assert_eq!(
            applied_after_the_velocity(&control),
            [(2, PlayerChange::Event(PlayerEvent::Pain))]
        );
    }

    #[test]
    #[serial]
    fn cmd_slay_with_no_main_engine() {
        cmd_slay();
    }

    #[test]
    #[serial]
    fn cmd_slay_with_too_few_args() {
        let _players = sixteen_players();
        let (console, _guards) = typed("!slap");

        cmd_slay();

        assert_eq!(console.printed(), ["Usage: !slap <player> [damage]\n"]);
    }

    #[rstest]
    #[case("-1", "Invalid client ID. Use either a client ID or a SteamID64.\n")]
    #[case("42", "Invalid client ID. Use either a client ID or a SteamID64.\n")]
    #[case("2147483648", "The player is currently not active.\n")]
    #[case("nobody", "Sorry, but no players matched your tokens: nobody.\n")]
    #[serial]
    fn cmd_slay_with_unusable_player(#[case] player: &str, #[case] answer: &str) {
        let _players = sixteen_players();
        let (console, _guards) = typed(&format!("slay {player}"));

        cmd_slay();

        assert_eq!(console.printed(), [answer]);
    }

    fn two_players_on_the_server() -> impl Drop {
        replace_players(
            MemoryPlayers::default()
                .with_max_clients(16)
                .with_client(2, CLIENT_ACTIVE, r"\name\Anarki", 76_561_198_000_000_002)
                .with_entity(2, "Anarki", 1, 0)
                .with_client(5, CLIENT_ACTIVE, r"\name\Anakin", 76_561_198_000_000_005)
                .with_entity(5, "Anakin", 2, 0),
        )
    }

    #[rstest]
    #[case("anar")]
    #[case("id:2")]
    #[case("76561198000000002")]
    #[serial]
    fn cmd_slay_finds_the_player_by_every_form(#[case] player: &str) {
        let _players = two_players_on_the_server();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed(&format!("slay {player}"));

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(0, 1)
            .run(predicate::eq(2), || {
                cmd_slay();
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
        assert_eq!(control.applied(), []);
    }

    #[test]
    #[serial]
    fn cmd_slay_with_a_name_that_several_players_have_lists_them() {
        let _players = two_players_on_the_server();
        let (console, _guards) = typed("slay ana");

        cmd_slay();

        let printed = console.printed();
        assert_eq!(printed.len(), 2);
        assert!(printed[0].starts_with("A total of ^62^7 players matched for ana:"));
        assert!(printed[1].contains("Anarki") && printed[1].contains("Anakin"));
    }

    #[test]
    #[serial]
    fn cmd_slay_with_game_entity_not_in_use() {
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(false, 1)
            .run(predicate::eq(2), || {
                cmd_slay();
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
        assert_eq!(control.applied(), []);
    }

    #[test]
    #[serial]
    fn cmd_slay_with_game_entity_no_health() {
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(0, 1)
            .run(predicate::eq(2), || {
                cmd_slay();
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
        assert_eq!(control.applied(), []);
    }

    #[test]
    #[serial]
    fn cmd_slay_player_is_slain() {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(2))
            .return_once(|_| {
                let mut client_mock = MockClient::default();
                client_mock
                    .expect_get_name()
                    .return_const("Slain Player")
                    .times(1);
                client_mock
            })
            .times(1);
        let _players = sixteen_players();
        let (control, _control) = controlled_player();
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .run(predicate::eq(2), || {
                cmd_slay();
            });

        assert_eq!(console.printed(), ["Slaying player...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slain Player^7 was slain!\n\"\n"]
        );
        assert_eq!(
            control.applied(),
            [
                (2, PlayerChange::Health(-40)),
                (2, PlayerChange::Event(PlayerEvent::Gib))
            ]
        );
    }

    #[test]
    #[serial]
    fn cmd_py_rcon_with_no_args() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (_console, _guards) = typed("qlx");

        cmd_py_rcon();

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn cmd_py_rcon_forwards_args() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (_console, _guards) = typed("qlx !version");

        cmd_py_rcon();

        assert_eq!(events.events(), [GameEvent::Rcon("!version".to_owned())]);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_py_command_with_arguments(_pyshinqlx_setup: ()) {
        let (console, _guards) = typed("pycmd custom parameter");

        Python::attach(|py| {
            let pymodule = PyModule::from_code(
                py,
                cr#"
def handler(params):
    return (params == "custom parameter")
"#,
                c"",
                c"",
            )
            .expect("this should not happen");
            let custom_command_handler = pymodule
                .getattr(intern!(py, "handler"))
                .expect("this should not happen");
            CUSTOM_COMMAND_HANDLER.store(Some(custom_command_handler.unbind().into()));

            cmd_py_command();
        });

        assert_eq!(console.printed(), Vec::<String>::new());
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_py_command_with_no_args(_pyshinqlx_setup: ()) {
        let (console, _guards) = typed("pycmd");

        Python::attach(|py| {
            let custom_command_handler =
                pyshinqlx_test_support::python_function_returning(py, &PyBool::new(py, true));
            CUSTOM_COMMAND_HANDLER.store(Some(custom_command_handler.unbind().into()));

            cmd_py_command();
        });

        assert_eq!(console.printed(), Vec::<String>::new());
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_py_command_returns_error(_pyshinqlx_setup: ()) {
        let (console, _guards) = typed("pycmd");

        Python::attach(|py| {
            let custom_command_handler =
                pyshinqlx_test_support::python_function_raising_exception(py);
            CUSTOM_COMMAND_HANDLER.store(Some(custom_command_handler.unbind().into()));

            cmd_py_command();
        });

        assert_eq!(
            console.printed(),
            ["The command failed to be executed. pyshinqlx found no handler.\n"]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_py_command_returns_false(_pyshinqlx_setup: ()) {
        let (console, _guards) = typed("pycmd");

        Python::attach(|py| {
            let custom_command_handler =
                pyshinqlx_test_support::python_function_returning(py, &PyBool::new(py, false));
            CUSTOM_COMMAND_HANDLER.store(Some(custom_command_handler.unbind().into()));

            cmd_py_command();
        });

        assert_eq!(
            console.printed(),
            ["The command failed to be executed. pyshinqlx found no handler.\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_restart_python_already_initialized() {
        let scripting = MemoryScripting::default().initialized();
        let _scripting = replace_scripting(scripting.clone());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
        assert_eq!(scripting.calls(), [ScriptingCall::Reload]);
        assert_eq!(events.events(), [GameEvent::NewGame { restart: false }]);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_already_initialized_reload_fails() {
        let scripting = MemoryScripting::default()
            .initialized()
            .failing_reload(PythonInitializationError::NotInitializedError);
        let _scripting = replace_scripting(scripting.clone());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
        assert_eq!(scripting.calls(), [ScriptingCall::Reload]);
        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_not_previously_initialized() {
        let scripting = MemoryScripting::default();
        let _scripting = replace_scripting(scripting.clone());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
        assert_eq!(scripting.calls(), [ScriptingCall::Initialize]);
        assert_eq!(events.events(), [GameEvent::NewGame { restart: false }]);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_not_previously_initialized_initialize_fails() {
        let scripting = MemoryScripting::default()
            .failing_initialize(PythonInitializationError::MainScriptError);
        let _scripting = replace_scripting(scripting.clone());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
        assert_eq!(scripting.calls(), [ScriptingCall::Initialize]);
        assert_eq!(events.events(), []);
    }
}
