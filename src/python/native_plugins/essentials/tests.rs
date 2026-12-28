use core::ffi::CStr;

use rstest::rstest;

use super::Essentials;
use crate::engine::types::team_t;
use crate::python::native_plugins::test_support;
use crate::python::native_plugins::test_support::{FakeRedis, REDIS_5, ServerCommands};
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

struct Fixtures<'py> {
    plugin: Bound<'py, Essentials>,
    channel: Bound<'py, AbstractChannel>,
    caller: Bound<'py, Player>,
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
            let caller = test_support::real_player_with_id(py, 1, CALLER_ID, "Caller^7", "1.1.1.1");
            *caller.get().player_info.write() = PlayerInfo {
                team: team_t::TEAM_RED.0,
                ..default_test_player_info()
            };
            test(Fixtures {
                plugin,
                channel: pyshinqlx_test_support::recording_channel(py),
                caller,
                commands,
            });
            pyshinqlx_test_support::drop_pending_frame_tasks(py);
        });
    });
}

fn msg(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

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
