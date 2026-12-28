use core::ffi::CStr;

use pyo3::types::PyDict;
use rstest::rstest;

use super::Essentials;
use super::sounds::SOUNDS_FLAG;
use crate::engine::types::team_t;
use crate::python::native_plugins::test_support;
use crate::python::native_plugins::test_support::{FakeRedis, REDIS_5, ServerCommands};
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
use crate::python::pyshinqlx_test_support::{RestoredAttribute, default_test_player_info};
use crate::python::{
    AbstractChannel, Player, PlayerInfo, Plugin, PythonReturnCodes, pyshinqlx_test_support,
};
use crate::test_prelude::*;

const STOP_ALL: i32 = PythonReturnCodes::RET_STOP_ALL as i32;
const USAGE: i32 = PythonReturnCodes::RET_USAGE as i32;
const CALLER_ID: i64 = 1001;
const TARGET_ID: i64 = 1003;

struct Fixtures<'py> {
    plugin: Bound<'py, Essentials>,
    database: Bound<'py, PyAny>,
    channel: Bound<'py, AbstractChannel>,
    caller: Bound<'py, Player>,
    target: Bound<'py, Player>,
    commands: ServerCommands,
}

impl Fixtures<'_> {
    fn replies(&self) -> Vec<String> {
        pyshinqlx_test_support::recorded_replies(&self.channel)
    }

    fn told(&self, _player: &Bound<'_, Player>) -> Vec<String> {
        self.commands.printed(self.plugin.py())
    }
}

fn with_essentials<F>(cvars: &[(&'static str, &'static CStr)], test: F)
where
    F: FnOnce(Fixtures<'_>),
{
    with_essentials_engine(pyshinqlx_test_support::memory_cvars(cvars), test);
}

const IN_TEAMS: [(i32, &str, team_t); 2] = [
    (1, "Caller^7", team_t::TEAM_RED),
    (3, "Eve^7", team_t::TEAM_BLUE),
];

fn with_essentials_engine<F>(cvars: MemoryCvars, test: F)
where
    F: FnOnce(Fixtures<'_>),
{
    with_essentials_players(cvars, &IN_TEAMS, test);
}

fn with_essentials_players<F>(cvars: MemoryCvars, players: &[(i32, &'static str, team_t)], test: F)
where
    F: FnOnce(Fixtures<'_>),
{
    pyshinqlx_test_support::with_connected_teamed_players(cvars, players, || {
        let commands = ServerCommands::capture();
        Python::attach(|py| {
            let _fake_redis = FakeRedis::install(py, REDIS_5);
            let module = test_support::database_module(py);
            let plugin_class = py.get_type::<Plugin>();
            let _restore_database = RestoredAttribute::capture(plugin_class.as_any(), "database");
            plugin_class
                .setattr("database", module.getattr("Database").expect("no Database"))
                .expect("could not set the database");

            let plugin = Bound::new(
                py,
                PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Essentials),
            )
            .expect("could not create the plugin");
            let database = plugin.as_super().get_db().expect("no database");
            let caller = test_support::real_player_with_id(py, 1, CALLER_ID, "Caller^7", "1.1.1.1");
            let target = test_support::real_player_with_id(py, 3, TARGET_ID, "Eve^7", "");
            for (player, team) in [(&caller, team_t::TEAM_RED), (&target, team_t::TEAM_BLUE)] {
                *player.get().player_info.write() = PlayerInfo {
                    team: team.0,
                    ..default_test_player_info()
                };
            }
            test(Fixtures {
                plugin,
                database,
                channel: pyshinqlx_test_support::recording_channel(py),
                caller,
                target,
                commands,
            });
            pyshinqlx_test_support::drop_pending_frame_tasks(py);
        });
    });
}

fn msg(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

const VOTE_CVARS: [(&str, &CStr); 7] = [
    ("qlx_owner", c"76561198000000009"),
    ("qlx_votepass", c"1"),
    ("qlx_votepassThreshold", c"0.5"),
    ("qlx_teamsizeMinimum", c"2"),
    ("qlx_teamsizeMaximum", c"6"),
    ("qlx_enforceMappool", c"1"),
    ("qlx_commandPrefix", c"!"),
];

const NO_VOTEPASS: [(&str, &CStr); 7] = [
    ("qlx_owner", c"76561198000000009"),
    ("qlx_votepass", c"0"),
    ("qlx_votepassThreshold", c"0.5"),
    ("qlx_teamsizeMinimum", c"2"),
    ("qlx_teamsizeMaximum", c"6"),
    ("qlx_enforceMappool", c"1"),
    ("qlx_commandPrefix", c"!"),
];

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn db_without_a_key_asks_for_usage(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let result = Essentials::cmd_db(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["db"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(Some(USAGE)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn db_reports_missing_keys(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let result = Essentials::cmd_db(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["db", "nothing"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(None));
        assert_eq!(
            fixtures.replies(),
            ["The key is not present in the database."]
        );
    });
}

#[rstest]
#[case("string", "value")]
#[case("list", "['b', 'a']")]
#[case("set", "{'x'}")]
#[case("zset", "[('m', 2.0)]")]
#[case("hash", "{'k': 'v'}")]
#[cfg_attr(miri, ignore)]
#[serial]
fn db_prints_the_value_depending_on_its_type(
    _pyshinqlx_setup: (),
    #[case] kind: &str,
    #[case] expected: &str,
) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let py = fixtures.plugin.py();
        let store = |attribute: &str, value: Bound<'_, PyAny>| {
            fixtures
                .database
                .getattr(attribute)
                .and_then(|items| items.set_item("key", value))
                .expect("could not store");
        };
        match kind {
            "string" => store(
                "strings",
                "value".into_pyobject(py).expect("str").into_any(),
            ),
            "list" => store(
                "lists",
                vec!["b", "a"].into_pyobject(py).expect("list").into_any(),
            ),
            "set" => store(
                "sets",
                pyo3::types::PySet::new(py, ["x"]).expect("set").into_any(),
            ),
            "zset" => {
                let scores = PyDict::new(py);
                scores.set_item("m", 2.0).expect("score");
                store("zsets", scores.into_any());
            }
            _ => {
                let hash = PyDict::new(py);
                hash.set_item("k", "v").expect("field");
                store("hashes", hash.into_any());
            }
        }

        let result = Essentials::cmd_db(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["db", "key"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(None));
        assert_eq!(fixtures.replies(), [expected]);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn db_reports_the_error_of_a_failing_lookup_and_passes_it_on(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let py = fixtures.plugin.py();
        fixtures
            .database
            .setattr(
                "type",
                py.eval(
                    c"lambda key: (_ for _ in ()).throw(ValueError('boom'))",
                    None,
                    None,
                )
                .expect("could not build the failing lookup"),
            )
            .expect("could not replace type");

        let result = Essentials::cmd_db(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["db", "key"]),
            &fixtures.channel,
        );

        assert!(result.is_err_and(|err| err.is_instance_of::<pyo3::exceptions::PyValueError>(py)));
        assert_eq!(fixtures.replies(), ["^1ValueError^7: boom"]);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn help_tells_about_the_version(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let result = Essentials::cmd_help(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["help"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(Some(STOP_ALL)));
        let told = fixtures.told(&fixtures.caller);
        assert_eq!(told.len(), 2);
        assert!(told[0].starts_with("shinqlx: ^6"));
        assert!(told[1].contains("github.com/mgaertne/shinqlx"));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn rcon_without_a_command_asks_for_usage(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, |fixtures| {
        let result = Essentials::cmd_rcon(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["rcon"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(Some(USAGE)));
    });
}

#[rstest]
#[case(&["rcon", "status"], "status")]
#[case(&["rcon", "say", "hello", "world"], "say hello world")]
#[cfg_attr(miri, ignore)]
#[serial]
fn rcon_runs_the_command_with_the_output_redirected(
    _pyshinqlx_setup: (),
    #[case] words: &[&str],
    #[case] expected: &'static str,
) {
    let _console = replace_console(MemoryConsole::default().expecting(expected, 1));
    let cvars = pyshinqlx_test_support::memory_cvars(&NO_VOTEPASS);
    with_essentials_engine(cvars, |fixtures| {
        let result = Essentials::cmd_rcon(
            &fixtures.plugin,
            &fixtures.caller,
            msg(words),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(None));
        assert_eq!(fixtures.replies(), [""]);
    });
}

type Handler = fn(
    &Bound<'_, Essentials>,
    &Bound<'_, Player>,
    Vec<String>,
    &Bound<'_, AbstractChannel>,
) -> PyResult<Option<i32>>;

fn handler(name: &str) -> Handler {
    match name {
        "sound" => Essentials::cmd_sound,
        "music" => Essentials::cmd_music,
        other => panic!("no handler for {other}"),
    }
}

impl Fixtures<'_> {
    fn run(&self, name: &str, caller: &Bound<'_, Player>, words: &[&str]) -> Option<Option<i32>> {
        handler(name)(&self.plugin, caller, msg(words), &self.channel).ok()
    }
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn sounds_toggles_the_flag_of_the_player(_pyshinqlx_setup: ()) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        let toggle = || {
            Essentials::cmd_enable_sounds(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["sounds"]),
                &fixtures.channel,
            )
        };

        assert_eq!(toggle().ok(), Some(Some(STOP_ALL)));
        assert_eq!(toggle().ok(), Some(Some(STOP_ALL)));

        assert_eq!(
            fixtures.told(&fixtures.caller),
            [
                "Sounds have been disabled. Use ^6!sounds^7 to enable them again.",
                "Sounds have been enabled. Use ^6!sounds^7 to disable them again."
            ]
        );
    });
}

#[rstest]
#[case("sound", "playSound boom")]
#[case("music", "playMusic boom")]
#[cfg_attr(miri, ignore)]
#[serial]
fn sounds_are_played_for_everybody_who_enabled_them(
    _pyshinqlx_setup: (),
    #[case] command: &str,
    #[case] played: &str,
) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        let result = fixtures.run(command, &fixtures.caller, &[command, "boom"]);

        assert_eq!(result, Some(Some(STOP_ALL)));
        assert_eq!(fixtures.commands.sent(), [played, played]);
    });
}

#[rstest]
#[case("sound", "playSound boom")]
#[case("music", "playMusic boom")]
#[cfg_attr(miri, ignore)]
#[serial]
fn sounds_skip_players_who_disabled_them(
    _pyshinqlx_setup: (),
    #[case] command: &str,
    #[case] played: &str,
) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        fixtures
            .database
            .call_method1("set_flag", (&fixtures.target, SOUNDS_FLAG, false))
            .expect("could not set the flag");

        let result = fixtures.run(command, &fixtures.caller, &[command, "boom"]);

        assert_eq!(result, Some(Some(STOP_ALL)));
        assert_eq!(fixtures.commands.sent(), [played]);
    });
}

#[rstest]
#[case("sound")]
#[case("music")]
#[cfg_attr(miri, ignore)]
#[serial]
fn sounds_are_refused_for_players_who_disabled_them(_pyshinqlx_setup: (), #[case] command: &str) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        fixtures
            .database
            .call_method1("set_flag", (&fixtures.caller, SOUNDS_FLAG, false))
            .expect("could not set the flag");

        let result = fixtures.run(command, &fixtures.caller, &[command, "boom"]);

        assert_eq!(result, Some(Some(STOP_ALL)));
        assert_eq!(
            fixtures.told(&fixtures.caller),
            ["Sounds are disabled. Use ^6!sounds^7 to enable them again."]
        );
        assert!(
            fixtures
                .commands
                .sent()
                .iter()
                .all(|command| command.starts_with("print"))
        );
    });
}

#[rstest]
#[case("sound", "music/bad")]
#[case("music", "sound/bad")]
#[cfg_attr(miri, ignore)]
#[serial]
fn invalid_sounds_are_reported_only_to_the_caller(
    _pyshinqlx_setup: (),
    #[case] command: &str,
    #[case] path: &str,
) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        let result = fixtures.run(command, &fixtures.caller, &[command, path]);

        assert_eq!(result, Some(Some(STOP_ALL)));
        assert_eq!(fixtures.told(&fixtures.caller), ["Invalid sound."]);
        assert!(
            fixtures
                .commands
                .sent()
                .iter()
                .all(|command| command.starts_with("print"))
        );
    });
}

#[rstest]
#[case(true, "stopsound", &["clearSounds"])]
#[case(true, "stopmusic", &["stopMusic"])]
#[case(false, "stopsound", &[])]
#[case(false, "stopmusic", &[])]
#[cfg_attr(miri, ignore)]
#[serial]
fn stopping_sounds_respects_the_flag(
    _pyshinqlx_setup: (),
    #[case] enabled: bool,
    #[case] command: &str,
    #[case] expected: &[&str],
) {
    with_essentials(&VOTE_CVARS, |fixtures| {
        fixtures
            .database
            .call_method1("set_flag", (&fixtures.caller, SOUNDS_FLAG, enabled))
            .expect("could not set the flag");
        let handler = if command == "stopsound" {
            Essentials::cmd_stopsound
        } else {
            Essentials::cmd_stopmusic
        };

        let result = handler(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&[command]),
            &fixtures.channel,
        );

        assert_eq!(
            result.ok(),
            Some(if enabled { None } else { Some(STOP_ALL) })
        );
        let sent = fixtures.commands.sent();
        let non_print = sent
            .iter()
            .filter(|command| !command.starts_with("print"))
            .map(String::as_str)
            .collect::<Vec<_>>();
        assert_eq!(non_print, expected);
    });
}
