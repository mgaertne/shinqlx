use core::{borrow::BorrowMut, hint::cold_path};

use rand::RngExt;
use tap::{TapOptional, TryConv};

use crate::{
    MAIN_ENGINE, composition,
    engine::{GameAddEvent, types::entity_event_t},
    fixes::{
        reliable_guard, reliable_guard::RELIABLE_GUARD, scoreboard_trim,
        scoreboard_trim::TRIM_COUNTERS,
    },
    prelude::*,
    python,
    python::{CUSTOM_COMMAND_HANDLER, PluginCommandEntry, prelude::*},
};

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

#[unsafe(no_mangle)]
pub extern "C" fn cmd_slap() {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        let Ok(maxclients) = composition::players().max_clients() else {
            cold_path();
            return;
        };

        let argc = composition::command_line().argc();

        if argc < 2 {
            let Some(command_name) = composition::command_line().argv(0) else {
                cold_path();
                return;
            };

            print(&format!("Usage: {command_name} <client_id> [damage]\n"));
            return;
        }

        let Some(passed_client_id_str) = composition::command_line().argv(1) else {
            cold_path();
            return;
        };

        let Ok(client_id) = passed_client_id_str.parse::<i32>() else {
            print(&format!(
                "client_id must be a number between 0 and {}.\n",
                maxclients - 1
            ));
            return;
        };

        if !(0..maxclients).contains(&client_id) {
            print(&format!(
                "client_id must be a number between 0 and {}.\n",
                maxclients - 1
            ));
            return;
        }

        let dmg = if argc > 2 {
            composition::command_line()
                .argv(2)
                .and_then(|value| value.parse::<i32>().ok())
                .unwrap_or(0)
        } else {
            0
        };

        #[cfg_attr(
            test,
            allow(
                irrefutable_let_patterns,
                reason = "the conversion is infallible for the mocked types"
            )
        )]
        let Ok(mut client_entity) = client_id.try_conv::<GameEntity>() else {
            cold_path();
            return;
        };
        if !client_entity.in_use() || client_entity.get_health() <= 0 {
            print("The player is currently not active.\n");
            return;
        }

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

        let mut rng = rand::rng();
        let Ok(mut game_client) = client_entity.get_game_client() else {
            cold_path();
            return;
        };
        game_client.set_velocity((
            rng.random_range(-1.0..=1.0) * 200.0,
            rng.random_range(-1.0..=1.0) * 200.0,
            300.0,
        ));
        if dmg > 0 {
            let old_health = client_entity.get_health();
            client_entity.set_health(old_health - dmg);
            if old_health <= dmg {
                let client_number = client_entity.get_client_number();
                main_engine.game_add_event(
                    client_entity.borrow_mut(),
                    entity_event_t::EV_DEATH1,
                    client_number,
                );
                return;
            }
        }
        main_engine.game_add_event(&mut client_entity, entity_event_t::EV_PAIN, 99);
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn cmd_slay() {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        let Ok(maxclients) = composition::players().max_clients() else {
            cold_path();
            return;
        };

        let argc = composition::command_line().argc();

        if argc < 2 {
            let Some(command_name) = composition::command_line().argv(0) else {
                cold_path();
                return;
            };

            print(&format!("Usage: {command_name} <client_id> [damage]\n"));
            return;
        }

        let Some(passed_client_id_str) = composition::command_line().argv(1) else {
            cold_path();
            return;
        };

        let Ok(client_id) = passed_client_id_str.parse::<i32>() else {
            print(&format!(
                "client_id must be a number between 0 and {}.\n",
                maxclients - 1
            ));
            return;
        };

        if !(0..maxclients).contains(&client_id) {
            print(&format!(
                "client_id must be a number between 0 and {}.\n",
                maxclients - 1
            ));
            return;
        }

        #[cfg_attr(
            test,
            allow(
                irrefutable_let_patterns,
                reason = "the conversion is infallible for the mocked types"
            )
        )]
        let Ok(mut client_entity) = client_id.try_conv::<GameEntity>() else {
            cold_path();
            return;
        };
        if !client_entity.in_use() || client_entity.get_health() <= 0 {
            print("The player is currently not active.\n");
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

        client_entity.set_health(-40);
        let client_number = client_entity.get_client_number();
        main_engine.game_add_event(
            client_entity.borrow_mut(),
            entity_event_t::EV_GIB_PLAYER,
            client_number,
        );
    });
}

/// Executes a pyshinqlx command as if it were the owner executing it.
/// The output appears in the console.
#[unsafe(no_mangle)]
pub extern "C" fn cmd_py_rcon() {
    let Some(commands) = composition::command_line().args() else {
        cold_path();
        return;
    };

    python::rcon_dispatcher(commands);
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

    match pyshinqlx_is_initialized() {
        true if pyshinqlx_reload().is_ok() => {
            // shinqlx initializes after the first new game starts, but since the game already
            // start, we manually trigger the event to make it initialize properly.
            python::new_game_dispatcher(false);
        }
        false if pyshinqlx_initialize().is_ok() => {
            // shinqlx initializes after the first new game starts, but since the game already
            // start, we manually trigger the event to make it initialize properly.
            python::new_game_dispatcher(false);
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
            entry("slap", "fun", 3, "<id> [damage]"),
            entry("ban", "ban", 5, ""),
            entry("unban", "ban", 5, "<id>"),
        ];

        assert_eq!(
            plugin_commands_listing(&entries, "!", None),
            "!ban (plugin ban, permission 5)\n\
            !unban (plugin ban, permission 5)  <id>\n\
            !slap (plugin fun, permission 3)  <id> [damage]\n3 plugin commands\n"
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
    use pyo3::{intern, types::PyBool};
    use rstest::rstest;

    use super::{
        cmd_center_print, cmd_plugin_commands, cmd_py_command, cmd_py_rcon, cmd_regular_print,
        cmd_reliable_guard, cmd_restart_python, cmd_scoreboard_trim, cmd_send_server_command,
        cmd_slap, cmd_slay,
    };
    use crate::{
        composition::{CommandLineReset, ConsoleReset},
        engine::{PythonInitializationError, types::entity_event_t},
        python::{
            COMMANDS, CUSTOM_COMMAND_HANDLER, prelude::*, pyshinqlx_test_support,
            pyshinqlx_test_support::ReplacedGlobal,
        },
        test_prelude::*,
    };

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

    #[test]
    #[serial]
    fn cmd_slap_with_too_few_args() {
        let _players = sixteen_players();
        let (console, _guards) = typed("!slap");

        MockEngineBuilder::default().run(|| {
            cmd_slap();
        });

        assert_eq!(console.printed(), ["Usage: !slap <client_id> [damage]\n"]);
    }

    #[rstest]
    #[case("2147483648")]
    #[case("-1")]
    #[case("42")]
    #[serial]
    fn cmd_slap_with_unusable_client_id(#[case] client_id: &str) {
        let _players = sixteen_players();
        let (console, _guards) = typed(&format!("slap {client_id}"));

        MockEngineBuilder::default().run(|| {
            cmd_slap();
        });

        assert_eq!(
            console.printed(),
            ["client_id must be a number between 0 and 15.\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_game_entity_not_in_use() {
        let _players = sixteen_players();
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(false, 1)
            .run(predicate::eq(2), || {
                MockEngineBuilder::default().run(|| {
                    cmd_slap();
                });
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
    }

    #[test]
    #[serial]
    fn cmd_slap_with_game_entity_no_health() {
        let _players = sixteen_players();
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(0, 1)
            .run(predicate::eq(2), || {
                MockEngineBuilder::default().run(|| {
                    cmd_slap();
                });
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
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
        let (console, _guards) = typed("slap 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .with_game_client(|| {
                let mut game_client_mock = MockGameClient::default();
                game_client_mock
                    .expect_set_velocity::<(f32, f32, f32)>()
                    .times(1);
                Ok(game_client_mock)
            })
            .run(predicate::eq(2), || {
                MockEngineBuilder::default()
                    .configure(|mock_engine| {
                        mock_engine
                            .expect_game_add_event()
                            .withf(|_entity, &entity_event, &event_param| {
                                entity_event == entity_event_t::EV_PAIN && event_param == 99
                            })
                            .times(1);
                    })
                    .run(|| {
                        cmd_slap();
                    });
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped\n\"\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_provided_damage_slaps() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (console, _guards) = typed("slap 2 1");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1..)
            .with_set_health(predicate::eq(199), 1)
            .with_game_client(|| {
                let mut game_client_mock = MockGameClient::default();
                game_client_mock
                    .expect_set_velocity::<(f32, f32, f32)>()
                    .times(1);
                Ok(game_client_mock)
            })
            .run(predicate::eq(2), || {
                MockEngineBuilder::default()
                    .configure(|mock_engine| {
                        mock_engine
                            .expect_game_add_event()
                            .withf(|_entity, &entity_event, &event_param| {
                                entity_event == entity_event_t::EV_PAIN && event_param == 99
                            })
                            .times(1);
                    })
                    .run(|| {
                        cmd_slap();
                    });
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped for 1 damage!\n\"\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_provided_damage_provided_slaps_and_kills() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (console, _guards) = typed("slap 2 666");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1..)
            .with_set_health(predicate::eq(-466), 1)
            .with_client_number(42, 1)
            .with_game_client(|| {
                let mut game_client_mock = MockGameClient::default();
                game_client_mock
                    .expect_set_velocity::<(f32, f32, f32)>()
                    .times(1);
                Ok(game_client_mock)
            })
            .run(predicate::eq(2), || {
                MockEngineBuilder::default()
                    .configure(|mock_engine| {
                        mock_engine
                            .expect_game_add_event()
                            .withf(|_entity, &entity_event, &event_param| {
                                entity_event == entity_event_t::EV_DEATH1 && event_param == 42
                            })
                            .times(1);
                    })
                    .run(|| {
                        cmd_slap();
                    });
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped for 666 damage!\n\"\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_slap_with_unparseable_provided_damage_slaps() {
        let _client = slapped_client();
        let _players = sixteen_players();
        let (console, _guards) = typed("slap 2 2147483648");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .with_game_client(|| {
                let mut game_client_mock = MockGameClient::default();
                game_client_mock
                    .expect_set_velocity::<(f32, f32, f32)>()
                    .times(1);
                Ok(game_client_mock)
            })
            .run(predicate::eq(2), || {
                MockEngineBuilder::default()
                    .configure(|mock_engine| {
                        mock_engine
                            .expect_game_add_event()
                            .withf(|_entity, &entity_event, &event_param| {
                                entity_event == entity_event_t::EV_PAIN && event_param == 99
                            })
                            .times(1);
                    })
                    .run(|| {
                        cmd_slap();
                    });
            });

        assert_eq!(console.printed(), ["Slapping...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slapped Player^7 was slapped\n\"\n"]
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

        MockEngineBuilder::default().run(|| {
            cmd_slay();
        });

        assert_eq!(console.printed(), ["Usage: !slap <client_id> [damage]\n"]);
    }

    #[rstest]
    #[case("2147483648")]
    #[case("-1")]
    #[case("42")]
    #[serial]
    fn cmd_slay_with_unusable_client_id(#[case] client_id: &str) {
        let _players = sixteen_players();
        let (console, _guards) = typed(&format!("slay {client_id}"));

        MockEngineBuilder::default().run(|| {
            cmd_slay();
        });

        assert_eq!(
            console.printed(),
            ["client_id must be a number between 0 and 15.\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_slay_with_game_entity_not_in_use() {
        let _players = sixteen_players();
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(false, 1)
            .run(predicate::eq(2), || {
                MockEngineBuilder::default().run(|| {
                    cmd_slay();
                });
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
    }

    #[test]
    #[serial]
    fn cmd_slay_with_game_entity_no_health() {
        let _players = sixteen_players();
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(0, 1)
            .run(predicate::eq(2), || {
                MockEngineBuilder::default().run(|| {
                    cmd_slay();
                });
            });

        assert_eq!(console.printed(), ["The player is currently not active.\n"]);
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
        let (console, _guards) = typed("slay 2");

        MockGameEntityBuilder::default()
            .with_in_use(true, 1)
            .with_health(200, 1)
            .with_set_health(predicate::lt(0), 1)
            .with_client_number(42, 1)
            .run(predicate::eq(2), || {
                MockEngineBuilder::default()
                    .configure(|mock_engine| {
                        mock_engine
                            .expect_game_add_event()
                            .withf(|_entity, &entity_event, &event_param| {
                                entity_event == entity_event_t::EV_GIB_PLAYER && event_param == 42
                            })
                            .times(1);
                    })
                    .run(|| {
                        cmd_slay();
                    });
            });

        assert_eq!(console.printed(), ["Slaying player...\n"]);
        assert_eq!(
            console.broadcasts(),
            ["print \"Slain Player^7 was slain!\n\"\n"]
        );
    }

    #[test]
    #[serial]
    fn cmd_py_rcon_with_no_args() {
        let rcon_dispatcher_ctx = rcon_dispatcher_context();
        rcon_dispatcher_ctx.expect::<&str>().times(0);
        let (_console, _guards) = typed("qlx");

        cmd_py_rcon();
    }

    #[test]
    #[serial]
    fn cmd_py_rcon_forwards_args() {
        let rcon_dispatcher_ctx = rcon_dispatcher_context();
        rcon_dispatcher_ctx
            .expect::<String>()
            .with(predicate::eq("!version".to_string()))
            .times(1);
        let (_console, _guards) = typed("qlx !version");

        cmd_py_rcon();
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
        let pyshinqlx_is_initialized_ctx = pyshinqlx_is_initialized_context();
        pyshinqlx_is_initialized_ctx
            .expect()
            .return_const(true)
            .times(1);
        let pyshinqlx_reload_ctx = pyshinqlx_reload_context();
        pyshinqlx_reload_ctx.expect().return_const(Ok(())).times(1);
        let new_game_dispatcher_ctx = new_game_dispatcher_context();
        new_game_dispatcher_ctx
            .expect()
            .with(predicate::eq(false))
            .times(1);
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_already_initialized_reload_fails() {
        let pyshinqlx_is_initialized_ctx = pyshinqlx_is_initialized_context();
        pyshinqlx_is_initialized_ctx
            .expect()
            .return_const(true)
            .times(1);
        let pyshinqlx_reload_ctx = pyshinqlx_reload_context();
        pyshinqlx_reload_ctx
            .expect()
            .return_const(Err(PythonInitializationError::NotInitializedError))
            .times(1);
        let new_game_dispatcher_ctx = new_game_dispatcher_context();
        new_game_dispatcher_ctx.expect().times(0);
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_not_previously_initialized() {
        let pyshinqlx_is_initialized_ctx = pyshinqlx_is_initialized_context();
        pyshinqlx_is_initialized_ctx
            .expect()
            .return_const(false)
            .times(1);
        let pyshinqlx_initialize_ctx = pyshinqlx_initialize_context();
        pyshinqlx_initialize_ctx
            .expect()
            .return_const(Ok(()))
            .times(1);
        let new_game_dispatcher_ctx = new_game_dispatcher_context();
        new_game_dispatcher_ctx
            .expect()
            .with(predicate::eq(false))
            .times(1);
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
    }

    #[test]
    #[serial]
    fn cmd_restart_python_not_previously_initialized_initialize_fails() {
        let pyshinqlx_is_initialized_ctx = pyshinqlx_is_initialized_context();
        pyshinqlx_is_initialized_ctx
            .expect()
            .return_const(false)
            .times(1);
        let pyshinqlx_initialize_ctx = pyshinqlx_initialize_context();
        pyshinqlx_initialize_ctx
            .expect()
            .return_const(Err(PythonInitializationError::MainScriptError))
            .times(1);
        let new_game_dispatcher_ctx = new_game_dispatcher_context();
        new_game_dispatcher_ctx.expect().times(0);
        let (console, _guards) = typed("pyrestart");

        cmd_restart_python();

        assert_eq!(console.printed(), ["Restarting Python...\n"]);
    }
}
