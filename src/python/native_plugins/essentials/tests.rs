use core::ffi::CStr;
use core::sync::atomic::Ordering;

use pyo3::types::PyDict;
use rstest::rstest;

use super::sounds::SOUNDS_FLAG;
use super::{Essentials, mappool};
use crate::domain::player_control::PlayerChange;
use crate::engine::types::{CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_YES, team_t};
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
    votes: MemoryPlayerControl,
}

impl Fixtures<'_> {
    fn replies(&self) -> Vec<String> {
        pyshinqlx_test_support::recorded_replies(&self.channel)
    }

    fn told(&self, _player: &Bound<'_, Player>) -> Vec<String> {
        self.commands.printed(self.plugin.py())
    }

    fn forced(&self) -> Vec<bool> {
        self.votes
            .applied()
            .into_iter()
            .filter_map(|(_, change)| match change {
                PlayerChange::Vote(vote) => Some(vote),
                _ => None,
            })
            .collect()
    }
}

fn with_essentials<F>(cvars: &[(&'static str, &'static CStr)], mappool: Option<&str>, test: F)
where
    F: FnOnce(Fixtures<'_>),
{
    with_essentials_engine(pyshinqlx_test_support::memory_cvars(cvars), mappool, test);
}

fn with_vote(cvars: MemoryCvars, active: bool, counts: Option<(i64, i64)>) -> MemoryCvars {
    let (yes, no) = counts.map_or_else(Default::default, |(yes, no)| {
        (yes.to_string(), no.to_string())
    });
    announce(|configstrings| {
        configstrings
            .with(
                CS_VOTE_STRING as u16,
                if active { "map campgrounds" } else { "" },
            )
            .with(CS_VOTE_YES as u16, yes)
            .with(CS_VOTE_NO as u16, no)
    });
    cvars
}

// Configstrings set by `with_vote` and `with_game` wait here until the engine is started; the tests
// are serial.
static PENDING_CONFIGSTRINGS: parking_lot::Mutex<Option<MemoryConfigstrings>> =
    parking_lot::Mutex::new(None);

fn announce(add: impl FnOnce(MemoryConfigstrings) -> MemoryConfigstrings) {
    let mut pending = PENDING_CONFIGSTRINGS.lock();
    *pending = Some(add(pending.take().unwrap_or_default()));
}

const IN_TEAMS: [(i32, &str, team_t); 2] = [
    (1, "Caller^7", team_t::TEAM_RED),
    (3, "Eve^7", team_t::TEAM_BLUE),
];

fn with_essentials_engine<F>(cvars: MemoryCvars, mappool: Option<&str>, test: F)
where
    F: FnOnce(Fixtures<'_>),
{
    with_essentials_players(cvars, &IN_TEAMS, mappool, test);
}

fn with_essentials_players<F>(
    cvars: MemoryCvars,
    players: &[(i32, &'static str, team_t)],
    mappool: Option<&str>,
    test: F,
) where
    F: FnOnce(Fixtures<'_>),
{
    let _configstrings =
        replace_configstrings(PENDING_CONFIGSTRINGS.lock().take().unwrap_or_default());
    pyshinqlx_test_support::with_connected_teamed_players(cvars, players, || {
        let _level = replace_level(MemoryLevel::running().with_vote_time(21));
        let votes = players
            .iter()
            .fold(MemoryPlayerControl::default(), |votes, (id, _, _)| {
                votes.with_player(*id)
            });
        let _votes = replace_player_control(votes.clone());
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
                PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Essentials {
                    vote_count: Default::default(),
                    last_vote: Default::default(),
                    mappool: mappool.map(mappool::parse_mappool),
                }),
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
                votes,
            });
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

const MAPPOOL: &str = "# comment\ncampgrounds|ca\nCampgrounds|ffa\n  overkill | ca\nnot a line\n";

#[test]
fn the_mappool_file_is_parsed_into_maps_and_factories() {
    let mappool = mappool::parse_mappool(MAPPOOL);

    assert_eq!(mappool.len(), 2);
    assert_eq!(mappool["campgrounds"], ["ca", "ffa"]);
    assert_eq!(mappool["overkill"], ["ca"]);
    assert_eq!(
        mappool::mappool_listing(&mappool, 2),
        "  campgrounds               Factories: ca, ffa\n  overkill                  Factories: ca"
    );
}

#[rstest]
#[case("8", "The team size is larger than what the server allows.")]
#[case("1", "The team size is smaller than what the server allows.")]
#[cfg_attr(miri, ignore)]
#[serial]
fn teamsize_votes_beyond_the_limits_are_stopped(
    _pyshinqlx_setup: (),
    #[case] size: &str,
    #[case] expected: &str,
) {
    with_essentials(&VOTE_CVARS, None, |fixtures| {
        let result =
            Essentials::handle_vote_called(&fixtures.plugin, &fixtures.caller, "TeamSize", size);

        assert_eq!(result.ok(), Some(Some(STOP_ALL)));
        assert_eq!(fixtures.told(&fixtures.caller), [expected]);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn teamsize_votes_that_are_no_numbers_are_ignored(_pyshinqlx_setup: ()) {
    with_essentials(&VOTE_CVARS, None, |fixtures| {
        let result =
            Essentials::handle_vote_called(&fixtures.plugin, &fixtures.caller, "teamsize", "x");

        assert_eq!(result.ok(), Some(None));
        assert_eq!(fixtures.plugin.get().vote_count.load(Ordering::SeqCst), 0);
    });
}

#[rstest]
#[case("", &["Available maps and factories:", "  campgrounds               Factories: ca, ffa\n  overkill                  Factories: ca"])]
#[case("unknown", &["This map is not allowed. Use !mappool to see available options."])]
#[case("overkill ffa", &["This factory is not allowed on that map. Use !mappool to see available options."])]
#[cfg_attr(miri, ignore)]
#[serial]
fn map_votes_outside_of_the_mappool_are_stopped(
    _pyshinqlx_setup: (),
    #[case] args: &str,
    #[case] expected: &[&str],
) {
    with_essentials(&VOTE_CVARS, Some(MAPPOOL), |fixtures| {
        let result =
            Essentials::handle_vote_called(&fixtures.plugin, &fixtures.caller, "map", args);

        assert_eq!(result.ok(), Some(Some(STOP_ALL)));
        assert_eq!(fixtures.told(&fixtures.caller), expected);
    });
}

#[rstest]
#[case("Campgrounds ffa")]
#[case("overkill")]
#[cfg_attr(miri, ignore)]
#[serial]
fn map_votes_inside_of_the_mappool_pass_on(_pyshinqlx_setup: (), #[case] args: &str) {
    with_essentials(&NO_VOTEPASS, Some(MAPPOOL), |fixtures| {
        let result =
            Essentials::handle_vote_called(&fixtures.plugin, &fixtures.caller, "map", args);

        assert_eq!(result.ok(), Some(None));
        assert!(fixtures.told(&fixtures.caller).is_empty());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn votes_are_passed_automatically_after_the_delay(_pyshinqlx_setup: ()) {
    let cvars = with_vote(
        pyshinqlx_test_support::memory_cvars(&VOTE_CVARS),
        true,
        Some((2, 0)),
    );
    with_essentials_engine(cvars, None, |fixtures| {
        let py = fixtures.plugin.py();
        let scheduler = py
            .import("shinqlx")
            .and_then(|shinqlx| shinqlx.getattr("frame_tasks"))
            .expect("no frame tasks");
        let before = scheduler
            .getattr("queue")
            .and_then(|queue| queue.len())
            .expect("could not count");

        let result =
            Essentials::handle_vote_called(&fixtures.plugin, &fixtures.caller, "kick", "Eve");

        assert_eq!(result.ok(), Some(None));
        assert_eq!(fixtures.plugin.get().last_vote.load(Ordering::SeqCst), 0);
        assert_eq!(fixtures.plugin.get().vote_count.load(Ordering::SeqCst), 1);
        let queue = scheduler.getattr("queue").expect("no queue");
        assert_eq!(queue.len().expect("no length"), before + 1);
        let task = queue.get_item(before).expect("no task");
        let delay = task.getattr("time").and_then(|time| time.extract::<f64>());
        assert!(delay.is_ok());
        let arguments = task.getattr("argument").expect("no arguments");
        task.getattr("action")
            .and_then(|action| {
                action.call(
                    arguments
                        .cast::<pyo3::types::PyTuple>()
                        .expect("not a tuple"),
                    None,
                )
            })
            .expect("could not run the task");
        scheduler
            .call_method1("cancel", (task,))
            .expect("could not cancel the task");
        assert_eq!(fixtures.forced(), [true, true]);
    });
}

#[rstest]
#[case(false, Some((3, 0)), 0.5, false)]
#[case(true, None, 0.5, false)]
#[case(true, Some((1, 1)), 0.5, false)]
#[case(true, Some((0, 2)), 0.5, false)]
#[case(true, Some((1, 0)), 0.6, false)]
#[case(true, Some((2, 0)), 0.5, true)]
#[case(true, Some((1, 0)), 0.0, true)]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_vote_is_only_forced_when_it_is_leading_and_enough_players_took_part(
    _pyshinqlx_setup: (),
    #[case] active: bool,
    #[case] counts: Option<(i64, i64)>,
    #[case] require: f64,
    #[case] forced: bool,
) {
    let cvars = with_vote(
        pyshinqlx_test_support::memory_cvars(&NO_VOTEPASS),
        active,
        counts,
    );
    with_essentials_engine(cvars, None, |fixtures| {
        let result = Essentials::force(&fixtures.plugin, require, 0);

        assert!(result.is_ok());
        assert_eq!(fixtures.forced().len(), 2 * usize::from(forced));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn an_outdated_vote_is_not_forced(_pyshinqlx_setup: ()) {
    let cvars = with_vote(
        pyshinqlx_test_support::memory_cvars(&NO_VOTEPASS),
        true,
        Some((2, 0)),
    );
    with_essentials_engine(cvars, None, |fixtures| {
        fixtures.plugin.get().last_vote.store(5, Ordering::SeqCst);

        let result = Essentials::force(&fixtures.plugin, 0.0, 4);

        assert!(result.is_ok());
        assert!(fixtures.forced().is_empty());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn nobody_in_the_teams_means_no_forced_vote(_pyshinqlx_setup: ()) {
    let spectators = [
        (1, "Caller^7", team_t::TEAM_SPECTATOR),
        (3, "Eve^7", team_t::TEAM_SPECTATOR),
    ];
    let cvars = with_vote(
        pyshinqlx_test_support::memory_cvars(&NO_VOTEPASS),
        true,
        Some((2, 0)),
    );
    with_essentials_players(cvars, &spectators, None, |fixtures| {
        let result = Essentials::force(&fixtures.plugin, 0.5, 0);

        assert!(result.is_ok());
        assert!(fixtures.forced().is_empty());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn db_without_a_key_asks_for_usage(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials(&NO_VOTEPASS, None, |fixtures| {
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
    with_essentials_engine(cvars, None, |fixtures| {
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

#[rstest]
#[case(None, "No map pool is being enforced. You are free to vote any map.")]
#[case(Some(MAPPOOL), "  campgrounds")]
#[cfg_attr(miri, ignore)]
#[serial]
fn mappool_lists_the_enforced_pool(
    _pyshinqlx_setup: (),
    #[case] mappool: Option<&str>,
    #[case] expected: &str,
) {
    with_essentials(&VOTE_CVARS, mappool, |fixtures| {
        let result = Essentials::cmd_mappool(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["mappool"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(Some(STOP_ALL)));
        let told = fixtures.told(&fixtures.caller);
        assert_eq!(told.len(), 1);
        if mappool.is_some() {
            assert!(told[0].starts_with("campgrounds"));
        } else {
            assert_eq!(told[0], expected);
        }
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn mappool_is_not_listed_when_it_is_not_enforced(_pyshinqlx_setup: ()) {
    with_essentials(&NO_VOTEPASS_UNENFORCED, Some(MAPPOOL), |fixtures| {
        let result = Essentials::cmd_mappool(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["mappool"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(Some(STOP_ALL)));
        assert_eq!(
            fixtures.told(&fixtures.caller),
            ["No map pool is being enforced. You are free to vote any map."]
        );
    });
}

const NO_VOTEPASS_UNENFORCED: [(&str, &CStr); 6] = [
    ("qlx_votepass", c"0"),
    ("qlx_votepassThreshold", c"0.5"),
    ("qlx_teamsizeMinimum", c"2"),
    ("qlx_teamsizeMaximum", c"6"),
    ("qlx_enforceMappool", c"0"),
    ("qlx_commandPrefix", c"!"),
];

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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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
    with_essentials(&VOTE_CVARS, None, |fixtures| {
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

#[rstest]
#[case(true, true, &[])]
#[case(true, false, &[])]
#[case(false, true, &["There is no active vote!"])]
#[cfg_attr(miri, ignore)]
#[serial]
fn yes_and_no_decide_the_active_vote(
    _pyshinqlx_setup: (),
    #[case] active: bool,
    #[case] yes: bool,
    #[case] expected_replies: &[&str],
) {
    let cvars = with_vote(
        pyshinqlx_test_support::memory_cvars(&NO_VOTEPASS),
        active,
        None,
    );
    with_essentials_engine(cvars, None, |fixtures| {
        let handler = if yes {
            Essentials::cmd_yes
        } else {
            Essentials::cmd_no
        };

        let result = handler(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["x"]),
            &fixtures.channel,
        );

        assert_eq!(result.ok(), Some(None));
        assert_eq!(fixtures.replies(), expected_replies);
        assert_eq!(
            fixtures.forced(),
            if active { vec![yes; 2] } else { vec![] }
        );
    });
}
