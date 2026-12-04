use pyo3::{intern, types::PyTuple};

use super::{
    name_search, register_command, target,
    target::{INVALID_CLIENT_ID, Resolution, Target},
};
use crate::{
    python,
    python::{AbstractChannel, Player, PlayerMethods, Plugin, plugin::PluginMethods, prelude::*},
};

/// Database agnostic way of getting and setting the permissions of players.
#[pyclass(name = "permission", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Permission;

#[pymethods]
impl Permission {
    fn cmd_setperm(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 3 {
            return target::usage();
        }
        let target = match target::resolve_text(slf.py(), player, &msg[1])? {
            Resolution::Target(target) => target,
            Resolution::UnknownClientId => return target::reply(channel, INVALID_CLIENT_ID),
            Resolution::Reported => return target::stop_all(),
        };
        let Some(level) = msg[2]
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|level| (0..=5).contains(level))
        else {
            return target::reply(
                channel,
                "Invalid permission level. Use a level between 0 and 5.",
            );
        };

        slf.as_super().get_db()?.call_method1(
            intern!(slf.py(), "set_permission"),
            (target.steam_id(), level),
        )?;

        target::reply(
            channel,
            &format!(
                "^6{}^7 was given permission level ^6{level}^7.",
                target::display_name(&target)?
            ),
        )
    }

    fn cmd_getperm(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 2 {
            return target::usage();
        }
        let database = slf.as_super().get_db()?;
        let asked = msg[1].clone();
        name_search::with_known_player(
            player,
            channel,
            database,
            &msg[1],
            move |database, channel, target| show_permission(database, channel, target, &asked),
        )
    }

    fn cmd_myperm(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        let steam_id = player.get_steam_id();
        if python::pyshinqlx_owner(slf.py())? == Some(steam_id) {
            return target::reply(channel, "You can do anything to me, master.");
        }

        let permission = slf
            .as_super()
            .get_db()?
            .call_method1(intern!(slf.py(), "get_permission"), (player,))?;
        if permission.is_none() {
            return target::reply(channel, "I do not know you.");
        }

        target::reply(
            channel,
            &format!("You have permission level ^6{}^7.", permission.str()?),
        )
    }
}

fn show_permission(
    database: &Bound<'_, PyAny>,
    channel: &Bound<'_, AbstractChannel>,
    target: &Target<'_>,
    asked: &str,
) -> PyResult<Option<i32>> {
    let py = database.py();
    if python::pyshinqlx_owner(py)? == Some(target.steam_id()) {
        return target::reply(channel, "That's my master.");
    }

    let permission = database.call_method1(intern!(py, "get_permission"), (target.steam_id(),))?;
    if permission.is_none() {
        return target::reply(channel, &format!("I do not know ^6{asked}^7."));
    }

    target::reply(
        channel,
        &format!(
            "^6{}^7 has permission level ^6{}^7.",
            target::display_name(target)?,
            permission.str()?
        ),
    )
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Permission),
    )?;
    let in_game_channels = PyTuple::new(
        py,
        [
            "chat",
            "red_team_chat",
            "blue_team_chat",
            "spectator_chat",
            "free_chat",
            "client_command",
        ],
    )?;

    register_command(
        plugin.as_super(),
        &["setperm"],
        "cmd_setperm",
        5,
        "<id> <level>",
        None,
    )?;
    register_command(
        plugin.as_super(),
        &["getperm"],
        "cmd_getperm",
        5,
        "<id>",
        None,
    )?;
    register_command(
        plugin.as_super(),
        &["myperm"],
        "cmd_myperm",
        0,
        "",
        Some(in_game_channels.into_any()),
    )?;

    Ok(plugin.into_super())
}

#[cfg(test)]
mod permission_tests {
    use core::borrow::BorrowMut;

    use pyo3::intern;
    use rstest::rstest;

    use super::Permission;
    use crate::{
        engine::{
            CVar,
            types::{CVarBuilder, cvar_t},
        },
        python::{
            AbstractChannel, Player, Plugin, PythonReturnCodes,
            native_plugins::test_support::ServerCommands,
            plugin::PluginMethods,
            prelude::*,
            pyshinqlx_setup_fixture::pyshinqlx_setup,
            pyshinqlx_test_support,
            pyshinqlx_test_support::{RestoredAttribute, default_test_player},
        },
        test_prelude::*,
    };

    const OWNER_ID: i64 = 76_561_198_000_000_001;
    const OTHER_ID: i64 = 76_561_198_000_000_002;
    const CALLER_ID: i32 = 30;
    const STOP_ALL: i32 = PythonReturnCodes::RET_STOP_ALL as i32;

    struct Fixtures<'py> {
        plugin: Bound<'py, Permission>,
        channel: Bound<'py, AbstractChannel>,
        database: Bound<'py, PyAny>,
        player: Bound<'py, Player>,
        commands: ServerCommands,
    }

    impl Fixtures<'_> {
        fn replies(&self) -> Vec<String> {
            pyshinqlx_test_support::recorded_replies(&self.channel)
        }

        fn calls(&self) -> Vec<(i64, i32)> {
            self.database
                .getattr("calls")
                .and_then(|calls| calls.extract())
                .expect("could not get calls")
        }

        fn told(&self) -> Vec<String> {
            self.commands.printed(self.plugin.py())
        }

        fn know(&self, steam_id: i64, level: i32) {
            self.database
                .getattr("permissions")
                .and_then(|permissions| permissions.set_item(steam_id, level))
                .expect("could not set permission");
        }
    }

    fn with_fixtures<F>(steam_id_of_caller: i64, players: &[(i32, &'static str)], test: F)
    where
        F: FnOnce(Fixtures<'_>),
    {
        let owner = c"76561198000000001";
        let mut raw_owner_cvar = CVarBuilder::default()
            .string(owner.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");

        let engine = MockEngineBuilder::default().with_find_cvar(
            |cmd| cmd == "qlx_owner",
            move |_| CVar::try_from(raw_owner_cvar.borrow_mut() as *mut cvar_t).ok(),
            0..,
        );
        let players = [players, &[(CALLER_ID, "Caller")]].concat();
        pyshinqlx_test_support::with_connected_players(engine, &players, || {
            let commands = ServerCommands::capture();
            Python::attach(|py| {
                let module = PyModule::from_code(
                    py,
                    c"
class Pipeline:
    def __init__(self, database):
        self.database = database
        self.keys = []

    def lrange(self, key, start, stop):
        self.keys.append(key)

    def execute(self):
        return [self.database.names[key.split(':')[-1]] for key in self.keys]


class Database:
    def __init__(self, plugin):
        self.permissions = {}
        self.calls = []
        self.names = {}

    def smembers(self, key):
        return set(self.names)

    def pipeline(self):
        return Pipeline(self)

    def get_permission(self, who):
        return self.permissions.get(getattr(who, 'steam_id', who))

    def set_permission(self, who, level):
        self.calls.append((who, level))
        self.permissions[who] = level

",
                    c"",
                    c"",
                )
                .expect("could not create fixtures");
                let plugin_class = py.get_type::<Plugin>();
                let _restore_database =
                    RestoredAttribute::capture(plugin_class.as_any(), "database");
                plugin_class
                    .setattr(
                        intern!(py, "database"),
                        module.getattr("Database").expect("no Database"),
                    )
                    .expect("could not set database");

                let plugin = Bound::new(
                    py,
                    PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Permission),
                )
                .expect("could not create plugin");
                let database = plugin.as_super().get_db().expect("could not get database");
                test(Fixtures {
                    plugin,
                    channel: pyshinqlx_test_support::recording_channel(py),
                    database,
                    player: Bound::new(
                        py,
                        Player {
                            id: CALLER_ID,
                            steam_id: steam_id_of_caller,
                            name: "Caller".to_owned().into(),
                            ..default_test_player()
                        },
                    )
                    .expect("could not create player"),
                    commands,
                });
            });
        });
    }

    fn msg(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[rstest]
    #[case(&["setperm"])]
    #[case(&["setperm", "12345678901"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_without_enough_arguments_asks_for_usage(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
    ) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(PythonReturnCodes::RET_USAGE as i32)));
            assert!(fixtures.calls().is_empty());
        });
    }

    #[rstest]
    #[case(&["setperm", "12345678901", "6"], "Invalid permission level. Use a level between 0 and 5.")]
    #[case(&["setperm", "12345678901", "-1"], "Invalid permission level. Use a level between 0 and 5.")]
    #[case(&["setperm", "12345678901", "x"], "Invalid permission level. Use a level between 0 and 5.")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_with_invalid_arguments_replies_and_changes_nothing(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
        #[case] expected: &str,
    ) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), [expected]);
            assert!(fixtures.calls().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_stores_the_level_of_a_steam_id(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["setperm", "76561198000000002", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.calls(), [(OTHER_ID, 3)]);
            assert_eq!(
                fixtures.replies(),
                ["^676561198000000002^7 was given permission level ^63^7."]
            );
        });
    }

    #[rstest]
    #[case(&["getperm"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_without_enough_arguments_asks_for_usage(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
    ) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(PythonReturnCodes::RET_USAGE as i32)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_with_an_unknown_name_tells_the_caller_and_changes_nothing(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["setperm", "abc", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(STOP_ALL)));
            assert_eq!(
                fixtures.told(),
                ["Sorry, but no players matched your tokens: abc."]
            );
            assert!(fixtures.replies().is_empty());
            assert!(fixtures.calls().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_by_name_stores_the_level_of_the_found_player(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[(0, "Ada"), (2, "Bob")], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["setperm", "bob", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.calls(), [(1002, 3)]);
            assert_eq!(
                fixtures.replies(),
                ["^6Bob^7 was given permission level ^63^7."]
            );
            assert!(fixtures.told().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_by_an_ambiguous_name_lists_the_candidates_and_changes_nothing(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[(0, "Bob"), (1, "Bobby")], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["setperm", "bob", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(STOP_ALL)));
            assert_eq!(
                fixtures.told(),
                [
                    "A total of ^62^7 players matched for bob:",
                    "  0^6:^7 Bob\n  1^6:^7 Bobby"
                ]
            );
            assert!(fixtures.replies().is_empty());
            assert!(fixtures.calls().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_by_name_replies_with_the_level_of_the_found_player(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[(0, "Ada"), (2, "Bob")], |fixtures| {
            fixtures.know(1000, 4);

            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["getperm", "ada"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), ["^6Ada^7 has permission level ^64^7."]);
            assert!(fixtures.told().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_with_an_unknown_name_tells_the_caller(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["getperm", "abc"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.told(),
                ["Sorry, but no players matched your tokens: abc."]
            );
            assert!(fixtures.replies().is_empty());
        });
    }

    #[rstest]
    #[case("76561198000000001", "That's my master.")]
    #[case("76561198000000002", "I do not know ^676561198000000002^7.")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_replies_for_invalid_owner_and_unknown_ids(
        _pyshinqlx_setup: (),
        #[case] ident: &str,
        #[case] expected: &str,
    ) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["getperm", ident]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), [expected]);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_replies_with_the_known_level(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            fixtures.know(OTHER_ID, 4);

            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["getperm", "76561198000000002"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.replies(),
                ["^676561198000000002^7 has permission level ^64^7."]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getperm_finds_a_player_who_is_away_by_name(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            fixtures.know(OTHER_ID, 4);
            fixtures
                .database
                .getattr("names")
                .and_then(|names| names.set_item(OTHER_ID.to_string(), ["^1Mallory^7"]))
                .expect("could not store the name");

            let result = Permission::cmd_getperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["getperm", "mall"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert!(fixtures.told().is_empty());
            assert_eq!(
                fixtures.replies(),
                ["^6^1Mallory^7 (^676561198000000002^7)^7 has permission level ^64^7."]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setperm_of_an_unknown_client_id_changes_nothing(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_setperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["setperm", "42", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert!(fixtures.calls().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn myperm_greets_the_owner(_pyshinqlx_setup: ()) {
        with_fixtures(OWNER_ID, &[], |fixtures| {
            let result = Permission::cmd_myperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["myperm"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), ["You can do anything to me, master."]);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn myperm_does_not_know_unregistered_players(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            let result = Permission::cmd_myperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["myperm"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), ["I do not know you."]);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn myperm_replies_with_the_known_level(_pyshinqlx_setup: ()) {
        with_fixtures(OTHER_ID, &[], |fixtures| {
            fixtures.know(OTHER_ID, 2);

            let result = Permission::cmd_myperm(
                &fixtures.plugin,
                &fixtures.player,
                msg(&["myperm"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), ["You have permission level ^62^7."]);
        });
    }
}

#[cfg(test)]
mod permission_registration_tests {
    use pyo3::intern;
    use rstest::rstest;

    use super::create;
    use crate::{
        python::{
            COMMANDS, commands::CommandInvoker, prelude::*,
            pyshinqlx_setup_fixture::pyshinqlx_setup,
        },
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn create_registers_the_permission_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            COMMANDS.store(Some(
                Py::new(py, CommandInvoker::py_new())
                    .expect("could not create command invoker")
                    .into(),
            ));

            let plugin = create(py).expect("could not create plugin");

            let commands = plugin
                .getattr(intern!(py, "commands"))
                .and_then(|commands| commands.len())
                .expect("could not get commands");
            assert_eq!(commands, 3);
        });
    }
}
