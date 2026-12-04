use std::collections::HashMap;

use parking_lot::Mutex;
use pyo3::{intern, types::PyDict};

use super::{
    departures::RecentDepartures,
    register_command, register_hook, target,
    target::{INVALID_CLIENT_ID, Resolution},
    timed_entries,
    timed_entries::Entry,
};
use crate::{
    python,
    python::{
        AbstractChannel, Player, PlayerMethods, Plugin, PythonReturnCodes,
        commands::CommandPriorities, embed::pyshinqlx_client_command, events_enum::EventName,
        plugin::PluginMethods, prelude::*,
    },
};

const STOP_ALL: i32 = PythonReturnCodes::RET_STOP_ALL as i32;
const MINIMUM_PERMISSION_TO_BE_PROTECTED: i32 = 2;

/// Mutes players temporarily, also across server restarts.
#[pyclass(name = "silence", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Silence {
    silenced: Mutex<HashMap<i64, Silenced>>,
    departures: RecentDepartures,
}

type Silenced = Entry;

impl Silenced {
    fn notice(&self) -> String {
        if self.reason.is_empty() {
            format!("You are muted on this server until ^6{}^7.", self.expires)
        } else {
            format!(
                "You are muted on this server until ^6{}^7: {}",
                self.expires, self.reason
            )
        }
    }
}

fn silences_key(steam_id: i64) -> String {
    format!("{}:silences", python::player_key(steam_id))
}

#[pymethods]
impl Silence {
    /// The expiry, the score and the reason of the longest active silence, for other plugins.
    fn is_silenced<'py>(
        slf: &Bound<'py, Self>,
        steam_id: i64,
    ) -> PyResult<Option<(Bound<'py, PyAny>, f64, String)>> {
        timed_entries::latest_entry(&slf.as_super().get_db()?, &silences_key(steam_id))?
            .map(|silenced| {
                Ok((
                    timed_entries::expiry_datetime(slf.py(), &silenced.expires)?,
                    silenced.score,
                    silenced.reason,
                ))
            })
            .transpose()
    }

    fn handle_player_loaded(slf: &Bound<'_, Self>, player: &Bound<'_, Player>) -> PyResult<()> {
        let steam_id = player.get_steam_id();
        let Some(silenced) =
            timed_entries::latest_entry(&slf.as_super().get_db()?, &silences_key(steam_id))?
        else {
            return Ok(());
        };

        let notice = silenced.notice();
        slf.get().silenced.lock().insert(steam_id, silenced);
        player.mute()?;
        player.tell(&notice, None)
    }

    fn handle_player_disconnect(
        &self,
        player: &Bound<'_, Player>,
        _reason: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.departures.remember(player);
        self.silenced.lock().remove(&player.get_steam_id());
        Ok(())
    }

    fn handle_client_command(
        slf: &Bound<'_, Self>,
        player: Option<&Bound<'_, Player>>,
        cmd: &str,
    ) -> PyResult<Option<i32>> {
        let py = slf.py();
        let Some(player) = player else {
            return Ok(None);
        };
        let steam_id = player.get_steam_id();
        let Some(silenced) = slf.get().silenced.lock().get(&steam_id).cloned() else {
            return Ok(None);
        };

        let command = cmd.to_lowercase();
        if !(command.starts_with("say ") || command.starts_with("say_team ")) {
            return Ok(None);
        }

        if timed_entries::now() < silenced.score {
            player.tell(&silenced.notice(), None)?;
        } else {
            slf.get().silenced.lock().remove(&steam_id);
            player.unmute()?;
            let client_command = wrap_pyfunction!(pyshinqlx_client_command, py)?;
            python::defer_next_frame(&client_command, (player.get_id(), cmd))?;
        }
        Ok(Some(STOP_ALL))
    }

    fn handle_userinfo<'py>(
        slf: &Bound<'py, Self>,
        player: &Bound<'py, Player>,
        changed: &Bound<'py, PyDict>,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let py = slf.py();
        let steam_id = player.get_steam_id();
        if !slf.get().silenced.lock().contains_key(&steam_id)
            || !changed.contains(intern!(py, "name"))?
        {
            return Ok(None);
        }

        let current_name = player.get_name();
        changed.set_item(
            intern!(py, "name"),
            current_name
                .strip_suffix("^7")
                .unwrap_or(current_name.as_str()),
        )?;
        Ok(Some(changed.clone()))
    }

    fn cmd_silence(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 4 {
            return target::usage();
        }
        let py = slf.py();
        let target =
            match target::resolve_with_departures(py, player, &msg[1], &slf.get().departures)? {
                Resolution::Target(target) => target,
                Resolution::UnknownClientId => return target::reply(channel, INVALID_CLIENT_ID),
                Resolution::Reported => return target::stop_all(),
            };
        let name = target::display_name(&target)?;
        let steam_id = target.steam_id();
        let database = slf.as_super().get_db()?;

        if database
            .call_method1(
                intern!(py, "has_permission"),
                (steam_id, MINIMUM_PERMISSION_TO_BE_PROTECTED),
            )?
            .is_truthy()?
        {
            return target::reply(
                channel,
                &format!(
                    "^6{name}^7 has permission level {MINIMUM_PERMISSION_TO_BE_PROTECTED} or more \
                    and cannot be silenced."
                ),
            );
        }

        let Some(seconds) = timed_entries::length_in_seconds(&format!("{} {}", msg[2], msg[3]))
        else {
            return target::usage();
        };

        let silenced = timed_entries::store_entry(
            &database,
            &silences_key(steam_id),
            &player.get_steam_id().into_pyobject(py)?.into_any(),
            seconds,
            &msg[4..].join(" "),
        )?;

        let expires = silenced.expires.clone();
        if let Some(target_player) = target.player() {
            slf.get().silenced.lock().insert(steam_id, silenced);
            target_player.cast::<Player>()?.mute()?;
        }
        target::reply(
            channel,
            &format!("^6{name} ^7has been silenced. Silence expires on ^6{expires}^7."),
        )
    }

    fn cmd_unsilence(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 2 {
            return target::usage();
        }
        let py = slf.py();
        let target =
            match target::resolve_with_departures(py, player, &msg[1], &slf.get().departures)? {
                Resolution::Target(target) => target,
                Resolution::UnknownClientId => return target::reply(channel, INVALID_CLIENT_ID),
                Resolution::Reported => return target::stop_all(),
            };
        let name = target::display_name(&target)?;
        let steam_id = target.steam_id();

        let database = slf.as_super().get_db()?;
        let key = silences_key(steam_id);
        let silences = timed_entries::active_entries(&database, &key)?;
        if silences.is_empty() {
            return target::reply(channel, &format!("No active silences on ^6{name}^7 found."));
        }
        timed_entries::revoke_entries(&database, &key, &silences)?;

        slf.get().silenced.lock().remove(&steam_id);
        if let Some(target_player) = target.player() {
            target_player.cast::<Player>()?.unmute()?;
        }
        target::reply(channel, &format!("^6{name}^7 has been unsilenced."))
    }

    fn cmd_checksilence(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 2 {
            return target::usage();
        }
        let py = slf.py();
        let target =
            match target::resolve_with_departures(py, player, &msg[1], &slf.get().departures)? {
                Resolution::Target(target) => target,
                Resolution::UnknownClientId => return target::reply(channel, INVALID_CLIENT_ID),
                Resolution::Reported => return target::stop_all(),
            };
        let name = target::display_name(&target)?;

        let key = silences_key(target.steam_id());
        let message = match timed_entries::latest_entry(&slf.as_super().get_db()?, &key)? {
            Some(silenced) if silenced.reason.is_empty() => {
                format!("^6{name}^7 is silenced until ^6{}^7.", silenced.expires)
            }
            Some(silenced) => format!(
                "^6{name}^7 is silenced until ^6{}^7 for the following reason:^6 {}",
                silenced.expires, silenced.reason
            ),
            None => format!("^6{name} ^7is not silenced."),
        };
        target::reply(channel, &message)
    }
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Silence {
            silenced: Mutex::new(HashMap::new()),
            departures: RecentDepartures::default(),
        }),
    )?;

    for (event, handler, priority) in [
        (
            EventName::PlayerLoaded,
            "handle_player_loaded",
            CommandPriorities::PRI_NORMAL,
        ),
        (
            EventName::PlayerDisconnect,
            "handle_player_disconnect",
            CommandPriorities::PRI_NORMAL,
        ),
        (
            EventName::ClientCommand,
            "handle_client_command",
            CommandPriorities::PRI_HIGH,
        ),
        (
            EventName::Userinfo,
            "handle_userinfo",
            CommandPriorities::PRI_HIGH,
        ),
    ] {
        register_hook(plugin.as_super(), event, handler, priority)?;
    }
    for (name, handler, permission, usage) in [
        (
            "silence",
            "cmd_silence",
            2,
            "<id> <length> seconds|minutes|hours|days|... [reason]",
        ),
        ("unsilence", "cmd_unsilence", 2, "<id>"),
        ("checksilence", "cmd_checksilence", 0, "<id>"),
    ] {
        register_command(plugin.as_super(), &[name], handler, permission, usage, None)?;
    }

    Ok(plugin.into_super())
}

#[cfg(test)]
mod silence_tests {
    use core::ffi::CStr;
    use std::collections::HashMap;

    use pyo3::types::{IntoPyDict, PyDict, PyDictMethods, PyString};
    use rstest::rstest;

    use super::{STOP_ALL, Silence, Silenced, silences_key};
    use crate::{
        python::{
            AbstractChannel, Player, Plugin, PythonReturnCodes,
            native_plugins::{
                test_support,
                test_support::{FakeRedis, REDIS_2, REDIS_5, ServerCommands},
                timed_entries,
            },
            plugin::PluginMethods,
            prelude::*,
            pyshinqlx_setup_fixture::pyshinqlx_setup,
            pyshinqlx_test_support,
            pyshinqlx_test_support::RestoredAttribute,
        },
        test_prelude::*,
    };

    const CALLER_ID: i64 = 1001;
    const TARGET_ID: i64 = 1003;
    const FAR_FUTURE: f64 = 4_000_000_000.0;
    const USAGE: i32 = PythonReturnCodes::RET_USAGE as i32;

    struct Fixtures<'py> {
        plugin: Bound<'py, Silence>,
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

        fn printed(&self) -> Vec<String> {
            self.commands.printed(self.plugin.py())
        }

        fn zsets(&self) -> HashMap<String, HashMap<String, f64>> {
            self.database
                .getattr("zsets")
                .and_then(|zsets| zsets.extract())
                .expect("could not get the sorted sets")
        }

        fn hashes(&self) -> HashMap<String, HashMap<String, String>> {
            self.database
                .getattr("hashes")
                .and_then(|hashes| hashes.extract())
                .expect("could not get the hashes")
        }

        fn silence(&self, steam_id: i64, silence_id: u32, score: f64, expires: &str, reason: &str) {
            let key = silences_key(steam_id);
            self.database
                .getattr("zsets")
                .and_then(|zsets| {
                    zsets
                        .call_method1("setdefault", (&key, PyDict::new(zsets.py())))?
                        .set_item(silence_id.to_string(), score)
                })
                .expect("could not store the score");
            self.database
                .getattr("hashes")
                .and_then(|hashes| {
                    hashes.set_item(
                        format!("{key}:{silence_id}"),
                        [("expires", expires), ("reason", reason)].into_py_dict(hashes.py())?,
                    )
                })
                .expect("could not store the details");
        }

        fn remember(&self, steam_id: i64, score: f64, reason: &str) {
            self.plugin.get().silenced.lock().insert(
                steam_id,
                Silenced {
                    expires: "2096-10-02 12:00:00".to_owned(),
                    score,
                    reason: reason.to_owned(),
                },
            );
        }

        fn remembered(&self, steam_id: i64) -> Option<Silenced> {
            self.plugin.get().silenced.lock().get(&steam_id).cloned()
        }

        fn grant(&self, steam_id: i64, level: i32) {
            self.database
                .getattr("permissions")
                .and_then(|permissions| permissions.set_item(steam_id, level))
                .expect("could not grant the permission");
        }
    }

    fn with_silence<F>(redis: &'static CStr, players: &[(i32, &'static str)], test: F)
    where
        F: FnOnce(Fixtures<'_>),
    {
        with_silence_engine(MockEngineBuilder::default(), redis, players, test);
    }

    fn with_silence_engine<F>(
        engine: MockEngineBuilder,
        redis: &'static CStr,
        players: &[(i32, &'static str)],
        test: F,
    ) where
        F: FnOnce(Fixtures<'_>),
    {
        let connected = [(1, "Caller^7"), (3, "Eve^7")]
            .into_iter()
            .chain(players.iter().copied())
            .collect::<Vec<_>>();
        pyshinqlx_test_support::with_connected_players(engine, &connected, || {
            let commands = ServerCommands::capture();
            Python::attach(|py| {
                let _fake_redis = FakeRedis::install(py, redis);
                let module = test_support::database_module(py);
                let caller = test_support::real_player_with_id(py, 1, CALLER_ID, "Caller^7", "");
                let target = test_support::real_player_with_id(py, 3, TARGET_ID, "Eve^7", "");
                for (name, player) in [("caller", &caller), ("target", &target)] {
                    module
                        .setattr(name, player)
                        .expect("could not publish the player");
                }
                let plugin_class = py.get_type::<Plugin>();
                let _restore_database =
                    RestoredAttribute::capture(plugin_class.as_any(), "database");
                plugin_class
                    .setattr("database", module.getattr("Database").expect("no Database"))
                    .expect("could not set the database");

                let plugin = Bound::new(
                    py,
                    PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Silence {
                        silenced: Default::default(),
                        departures: Default::default(),
                    }),
                )
                .expect("could not create the plugin");
                let database = plugin.as_super().get_db().expect("no database");
                test(Fixtures {
                    plugin,
                    database,
                    channel: pyshinqlx_test_support::recording_channel(py),
                    caller,
                    target,
                    commands,
                });
            });
        });
    }

    fn msg(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[rstest]
    #[case("", "You are muted on this server until ^6soon^7.")]
    #[case("rude", "You are muted on this server until ^6soon^7: rude")]
    fn the_notice_names_the_expiry_and_the_reason(#[case] reason: &str, #[case] expected: &str) {
        let silenced = Silenced {
            expires: "soon".to_owned(),
            score: 1.0,
            reason: reason.to_owned(),
        };

        assert_eq!(silenced.notice(), expected);
    }

    fn leave(fixtures: &Fixtures<'_>, steam_id: i64, name: &str) {
        let player = test_support::real_player_with_id(fixtures.plugin.py(), 9, steam_id, name, "");
        let reason = PyString::new(fixtures.plugin.py(), "quit");
        fixtures
            .plugin
            .get()
            .handle_player_disconnect(&player, reason.as_any())
            .expect("could not handle the disconnect");
    }

    fn silence(fixtures: &Fixtures<'_>, target: &str) -> Option<Option<i32>> {
        Silence::cmd_silence(
            &fixtures.plugin,
            &fixtures.caller,
            msg(&["silence", target, "1", "day"]),
            &fixtures.channel,
        )
        .ok()
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_player_who_left_lately_is_silenced_by_name(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            leave(&fixtures, 76_561, "^1Mallory^7");

            let result = silence(&fixtures, "mall");

            assert_eq!(result, Some(None));
            assert!(fixtures.zsets().contains_key(&silences_key(76_561)));
            let replies = fixtures.replies();
            assert!(
                replies[0].starts_with("^6^1Mallory^7 (^676561^7) ^7has been silenced."),
                "{replies:?}"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn several_players_who_left_are_listed_and_none_is_silenced(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            leave(&fixtures, 76_561, "Mallory^7");
            leave(&fixtures, 76_562, "Mallet^7");

            let result = silence(&fixtures, "mall");

            assert_eq!(result, Some(Some(PythonReturnCodes::RET_STOP_ALL as i32)));
            assert!(fixtures.zsets().is_empty());
            assert_eq!(
                fixtures.printed(),
                [
                    "A total of ^62^7 players matched for mall:",
                    "  76562^6:^7 Mallet\n  76561^6:^7 Mallory"
                ]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_connected_player_goes_before_one_who_left(_pyshinqlx_setup: ()) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("mute 3", 1),
            REDIS_5,
            &[],
            |fixtures| {
                leave(&fixtures, 76_561, "Evelyn^7");

                let result = silence(&fixtures, "eve");

                assert_eq!(result, Some(None));
                assert!(fixtures.zsets().contains_key(&silences_key(TARGET_ID)));
                assert!(!fixtures.zsets().contains_key(&silences_key(76_561)));
            },
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn someone_who_is_back_under_another_name_is_a_connected_player(_pyshinqlx_setup: ()) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("mute 3", 1),
            REDIS_5,
            &[],
            |fixtures| {
                leave(&fixtures, TARGET_ID, "Mallory^7");

                let result = silence(&fixtures, "mallory");

                assert_eq!(result, Some(None));
                assert!(fixtures.remembered(TARGET_ID).is_some());
            },
        );
    }

    #[rstest]
    #[case("cmd_unsilence")]
    #[case("cmd_checksilence")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn an_unknown_client_id_is_reported(_pyshinqlx_setup: (), #[case] command: &str) {
        with_silence(REDIS_5, &[], |fixtures| {
            let command = match command {
                "cmd_unsilence" => Silence::cmd_unsilence,
                _ => Silence::cmd_checksilence,
            };

            let result = command(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["command", "42"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.replies(),
                ["Invalid client ID. Use either a client ID or a SteamID64."]
            );
        });
    }

    #[rstest]
    #[case(&["silence"])]
    #[case(&["silence", "3"])]
    #[case(&["silence", "3", "1"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_without_enough_arguments_asks_for_usage(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
    ) {
        with_silence(REDIS_5, &[], |fixtures| {
            let result = Silence::cmd_silence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(USAGE)));
            assert!(fixtures.zsets().is_empty());
        });
    }

    #[rstest]
    #[case(&["silence", "nobody", "1", "day"])]
    #[case(&["unsilence", "nobody"])]
    #[case(&["checksilence", "nobody"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn commands_stop_all_processing_for_a_name_that_matches_nobody(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
    ) {
        with_silence(REDIS_5, &[], |fixtures| {
            let command = match words[0] {
                "silence" => Silence::cmd_silence,
                "unsilence" => Silence::cmd_unsilence,
                _ => Silence::cmd_checksilence,
            };

            let result = command(
                &fixtures.plugin,
                &fixtures.caller,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(STOP_ALL)));
            assert!(fixtures.zsets().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_of_an_unknown_client_id_replies(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            let result = Silence::cmd_silence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["silence", "9", "1", "day"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.replies(),
                ["Invalid client ID. Use either a client ID or a SteamID64."]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_does_not_touch_players_with_permission_level_two(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.grant(TARGET_ID, 2);

            let result = Silence::cmd_silence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["silence", "3", "1", "day"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.replies(),
                ["^6Eve^7 has permission level 2 or more and cannot be silenced."]
            );
            assert!(fixtures.zsets().is_empty());
        });
    }

    #[rstest]
    #[case(&["silence", "3", "0", "days"])]
    #[case(&["silence", "3", "soon", "days"])]
    #[case(&["silence", "3", "1", "fortnight"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_with_an_invalid_length_asks_for_usage(_pyshinqlx_setup: (), #[case] words: &[&str]) {
        with_silence(REDIS_5, &[], |fixtures| {
            let result = Silence::cmd_silence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(words),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(Some(USAGE)));
            assert!(fixtures.zsets().is_empty());
        });
    }

    #[rstest]
    #[case(REDIS_5, true)]
    #[case(REDIS_2, true)]
    #[case(REDIS_5, false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_stores_the_silence_and_mutes_a_connected_player(
        _pyshinqlx_setup: (),
        #[case] redis: &'static CStr,
        #[case] hset_supports_mapping: bool,
    ) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("mute 3", 1),
            redis,
            &[],
            |fixtures| {
                fixtures
                    .database
                    .setattr("hset_supports_mapping", hset_supports_mapping)
                    .expect("could not configure the database");
                let before = timed_entries::now();

                let result = Silence::cmd_silence(
                    &fixtures.plugin,
                    &fixtures.caller,
                    msg(&["silence", "3", "1", "day", "very", "rude"]),
                    &fixtures.channel,
                );

                assert_eq!(result.ok(), Some(None));
                let key = silences_key(TARGET_ID);
                let score = fixtures.zsets()[&key]["0"];
                assert!((before + 86_400.0..=timed_entries::now() + 86_400.0).contains(&score));
                let details = &fixtures.hashes()[&format!("{key}:0")];
                assert_eq!(details["reason"], "very rude");
                assert_eq!(details["issued_by"], CALLER_ID.to_string());
                assert_eq!(
                    fixtures
                        .remembered(TARGET_ID)
                        .map(|silenced| silenced.reason),
                    Some("very rude".to_owned())
                );
                let replies = fixtures.replies();
                assert_eq!(replies.len(), 1);
                assert!(replies[0].starts_with("^6Eve ^7has been silenced. Silence expires on ^6"));
                assert!(replies[0].ends_with("^7."));
            },
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silence_of_an_offline_steam_id_only_stores_the_silence(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.silence(76_561_198_000_000_099, 0, FAR_FUTURE, "x", "");

            let result = Silence::cmd_silence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["silence", "76561198000000099", "2", "weeks"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            let key = silences_key(76_561_198_000_000_099);
            assert_eq!(fixtures.zsets()[&key].len(), 2);
            assert!(fixtures.hashes().contains_key(&format!("{key}:1")));
            assert!(fixtures.remembered(76_561_198_000_000_099).is_none());
            assert!(fixtures.replies()[0].starts_with("^676561198000000099 ^7has been silenced."));
        });
    }

    #[rstest]
    #[case(&["unsilence"])]
    #[case(&["checksilence"])]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unsilence_and_checksilence_without_a_target_ask_for_usage(
        _pyshinqlx_setup: (),
        #[case] words: &[&str],
    ) {
        with_silence(REDIS_5, &[], |fixtures| {
            for command in [Silence::cmd_unsilence, Silence::cmd_checksilence] {
                let result = command(
                    &fixtures.plugin,
                    &fixtures.caller,
                    msg(words),
                    &fixtures.channel,
                );

                assert_eq!(result.ok(), Some(Some(USAGE)));
            }
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unsilence_without_an_active_silence_says_so(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.silence(TARGET_ID, 0, 1.0, "2000-01-01 00:00:00", "old");

            let result = Silence::cmd_unsilence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["unsilence", "3"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(fixtures.replies(), ["No active silences on ^6Eve^7 found."]);
        });
    }

    #[rstest]
    #[case(REDIS_5)]
    #[case(REDIS_2)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unsilence_lifts_every_active_silence(_pyshinqlx_setup: (), #[case] redis: &'static CStr) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("unmute 3", 1),
            redis,
            &[],
            |fixtures| {
                fixtures.silence(TARGET_ID, 0, FAR_FUTURE, "2096-10-02 12:00:00", "one");
                fixtures.silence(
                    TARGET_ID,
                    1,
                    FAR_FUTURE + 10.0,
                    "2096-10-02 12:00:10",
                    "two",
                );
                fixtures.remember(TARGET_ID, FAR_FUTURE, "one");

                let result = Silence::cmd_unsilence(
                    &fixtures.plugin,
                    &fixtures.caller,
                    msg(&["unsilence", "3"]),
                    &fixtures.channel,
                );

                assert_eq!(result.ok(), Some(None));
                let scores = &fixtures.zsets()[&silences_key(TARGET_ID)];
                assert_eq!(scores["0"], 0.0);
                assert_eq!(scores["1"], 0.0);
                assert!(fixtures.remembered(TARGET_ID).is_none());
                assert_eq!(fixtures.replies(), ["^6Eve^7 has been unsilenced."]);
            },
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn checksilence_reports_the_state_of_a_target(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            for (target, expected) in [
                ("3", "^6Eve ^7is not silenced."),
                (
                    "76561198000000050",
                    "^676561198000000050^7 is silenced until ^62096-10-02 12:00:00^7.",
                ),
                (
                    "76561198000000051",
                    "^676561198000000051^7 is silenced until ^62096-10-02 12:00:00^7 \
                    for the following reason:^6 spam",
                ),
            ] {
                if target.ends_with("50") {
                    fixtures.silence(
                        76_561_198_000_000_050,
                        0,
                        FAR_FUTURE,
                        "2096-10-02 12:00:00",
                        "",
                    );
                } else if target.ends_with("51") {
                    fixtures.silence(
                        76_561_198_000_000_051,
                        0,
                        FAR_FUTURE,
                        "2096-10-02 12:00:00",
                        "spam",
                    );
                }

                let result = Silence::cmd_checksilence(
                    &fixtures.plugin,
                    &fixtures.caller,
                    msg(&["checksilence", target]),
                    &fixtures.channel,
                );

                assert_eq!(result.ok(), Some(None));
                assert_eq!(
                    fixtures.replies().last().map(String::as_str),
                    Some(expected)
                );
            }
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn checksilence_finds_a_player_by_name(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[(2, "Bob")], |fixtures| {
            fixtures.silence(1002, 0, FAR_FUTURE, "2096-10-02 12:00:00", "");

            let result = Silence::cmd_checksilence(
                &fixtures.plugin,
                &fixtures.caller,
                msg(&["checksilence", "bob"]),
                &fixtures.channel,
            );

            assert_eq!(result.ok(), Some(None));
            assert_eq!(
                fixtures.replies(),
                ["^6Bob^7 is silenced until ^62096-10-02 12:00:00^7."]
            );
        });
    }

    #[rstest]
    #[case("", "You are muted on this server until ^62096-10-02 12:00:00^7.")]
    #[case(
        "spam",
        "You are muted on this server until ^62096-10-02 12:00:00^7: spam"
    )]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn loading_a_silenced_player_mutes_and_informs_them(
        _pyshinqlx_setup: (),
        #[case] reason: &str,
        #[case] expected: &str,
    ) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("mute 3", 1),
            REDIS_5,
            &[],
            |fixtures| {
                fixtures.silence(TARGET_ID, 0, FAR_FUTURE, "2096-10-02 12:00:00", reason);

                let result = Silence::handle_player_loaded(&fixtures.plugin, &fixtures.target);

                assert!(result.is_ok());
                assert_eq!(fixtures.printed(), [expected]);
                assert_eq!(
                    fixtures
                        .remembered(TARGET_ID)
                        .map(|silenced| silenced.score),
                    Some(FAR_FUTURE)
                );
            },
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn loading_a_player_without_a_silence_changes_nothing(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            let result = Silence::handle_player_loaded(&fixtures.plugin, &fixtures.target);

            assert!(result.is_ok());
            assert!(fixtures.printed().is_empty());
            assert!(fixtures.remembered(TARGET_ID).is_none());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn disconnecting_forgets_the_silence(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.remember(TARGET_ID, FAR_FUTURE, "");

            let result = fixtures
                .plugin
                .get()
                .handle_player_disconnect(&fixtures.target, &fixtures.channel);

            assert!(result.is_ok());
            assert!(fixtures.remembered(TARGET_ID).is_none());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_commands_of_unknown_or_unsilenced_players_pass(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            assert!(
                Silence::handle_client_command(&fixtures.plugin, None, "say hi")
                    .is_ok_and(|result| result.is_none())
            );
            assert!(
                Silence::handle_client_command(&fixtures.plugin, Some(&fixtures.target), "say hi")
                    .is_ok_and(|result| result.is_none())
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silenced_players_may_use_other_client_commands(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.remember(TARGET_ID, FAR_FUTURE, "");

            let result = Silence::handle_client_command(
                &fixtures.plugin,
                Some(&fixtures.target),
                "team red",
            );

            assert!(result.is_ok_and(|result| result.is_none()));
            assert!(fixtures.printed().is_empty());
        });
    }

    #[rstest]
    #[case("say hello")]
    #[case("SAY hello")]
    #[case("say_team hello")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silenced_players_cannot_chat(_pyshinqlx_setup: (), #[case] command: &str) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.remember(TARGET_ID, FAR_FUTURE, "spam");

            let result =
                Silence::handle_client_command(&fixtures.plugin, Some(&fixtures.target), command);

            assert_eq!(result.ok(), Some(Some(STOP_ALL)));
            assert_eq!(
                fixtures.printed(),
                ["You are muted on this server until ^62096-10-02 12:00:00^7: spam"]
            );
            assert!(fixtures.remembered(TARGET_ID).is_some());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn an_expired_silence_is_lifted_and_the_chat_message_repeated_in_the_next_frame(
        _pyshinqlx_setup: (),
    ) {
        with_silence_engine(
            MockEngineBuilder::default().with_execute_console_command("unmute 3", 1),
            REDIS_5,
            &[],
            |fixtures| {
                fixtures.remember(TARGET_ID, 1.0, "");

                let result = Silence::handle_client_command(
                    &fixtures.plugin,
                    Some(&fixtures.target),
                    "say hello",
                );

                assert_eq!(result.ok(), Some(Some(STOP_ALL)));
                assert!(fixtures.remembered(TARGET_ID).is_none());

                Python::attach(|py| {
                    let queued = py
                        .import("shinqlx")
                        .and_then(|shinqlx| shinqlx.getattr("next_frame_tasks"))
                        .and_then(|tasks| tasks.call_method0("get_nowait"))
                        .expect("the chat message should have been repeated");
                    let (function, args, _kwargs) = queued
                        .extract::<(Bound<'_, PyAny>, (i32, String), Bound<'_, PyAny>)>()
                        .expect("unexpected task");
                    assert!(
                        function
                            .getattr("__name__")
                            .is_ok_and(|name| name.to_string() == "client_command")
                    );
                    assert_eq!(args, (3, "say hello".to_owned()));
                });
                assert!(fixtures.printed().is_empty());
            },
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn silenced_players_cannot_change_their_name(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.remember(TARGET_ID, FAR_FUTURE, "");
            Python::attach(|py| {
                let changed = PyDict::new(py);
                changed.set_item("name", "Mallory").expect("no name");

                let result = Silence::handle_userinfo(&fixtures.plugin, &fixtures.target, &changed);

                let returned = result
                    .expect("the handler failed")
                    .expect("the userinfo should have been changed");
                assert!(
                    returned
                        .get_item("name")
                        .is_ok_and(|name| name.is_some_and(|name| name.to_string() == "Eve"))
                );
            });
        });
    }

    #[rstest]
    #[case(true, false)]
    #[case(false, true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn other_userinfo_changes_pass(
        _pyshinqlx_setup: (),
        #[case] silenced: bool,
        #[case] with_name: bool,
    ) {
        with_silence(REDIS_5, &[], |fixtures| {
            if silenced {
                fixtures.remember(TARGET_ID, FAR_FUTURE, "");
            }
            Python::attach(|py| {
                let changed = PyDict::new(py);
                if with_name {
                    changed.set_item("name", "Mallory").expect("no name");
                } else {
                    changed.set_item("model", "sarge").expect("no model");
                }

                let result = Silence::handle_userinfo(&fixtures.plugin, &fixtures.target, &changed);

                assert!(result.is_ok_and(|result| result.is_none()));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_silenced_gives_other_plugins_the_expiry_the_score_and_the_reason(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            fixtures.silence(TARGET_ID, 0, FAR_FUTURE, "2096-10-02 12:00:00", "rude");

            let result = Silence::is_silenced(&fixtures.plugin, TARGET_ID);

            let (expires, score, reason) = result
                .expect("is_silenced failed")
                .expect("the player should be silenced");
            assert_eq!(reason, "rude");
            assert_eq!(score, FAR_FUTURE);
            assert_eq!(
                expires
                    .call_method1("strftime", ("%Y-%m-%d %H:%M:%S",))
                    .and_then(|expires| expires.extract::<String>())
                    .expect("could not format the expiry"),
                "2096-10-02 12:00:00"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_silenced_is_none_without_an_active_silence(_pyshinqlx_setup: ()) {
        with_silence(REDIS_5, &[], |fixtures| {
            let result = Silence::is_silenced(&fixtures.plugin, TARGET_ID);

            assert!(result.is_ok_and(|silenced| silenced.is_none()));
        });
    }
}

#[cfg(test)]
mod silence_creation_tests {
    use pyo3::intern;
    use rstest::rstest;

    use super::create;
    use crate::{
        python::{
            COMMANDS, EVENT_DISPATCHERS, Plugin,
            commands::CommandInvoker,
            events::{
                ClientCommandDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
                PlayerDisconnectDispatcher, PlayerLoadedDispatcher, UserinfoDispatcher,
            },
            prelude::*,
            pyshinqlx_setup_fixture::pyshinqlx_setup,
            pyshinqlx_test_support,
            pyshinqlx_test_support::RestoredAttribute,
        },
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn creating_the_plugin_registers_the_hooks_and_the_commands(_pyshinqlx_setup: ()) {
        let mut engine = pyshinqlx_test_support::engine_with_cvars(&[("zmq_stats_enable", c"0")]);
        engine.run(|| {
            Python::attach(|py| {
                let module = PyModule::from_code(
                    py,
                    c"
class Database:
    def __init__(self, plugin):
        pass
",
                    c"",
                    c"",
                )
                .expect("could not create the fixtures");
                let plugin_class = py.get_type::<Plugin>();
                let _restore_database =
                    RestoredAttribute::capture(plugin_class.as_any(), "database");
                plugin_class
                    .setattr("database", module.getattr("Database").expect("no Database"))
                    .expect("could not set the database");
                let dispatchers = Bound::new(py, EventDispatcherManager::default())
                    .expect("this should not happen");
                for dispatcher in [
                    py.get_type::<PlayerLoadedDispatcher>(),
                    py.get_type::<PlayerDisconnectDispatcher>(),
                    py.get_type::<ClientCommandDispatcher>(),
                    py.get_type::<UserinfoDispatcher>(),
                ] {
                    dispatchers
                        .add_dispatcher(&dispatcher)
                        .expect("could not add the dispatcher");
                }
                EVENT_DISPATCHERS.store(Some(dispatchers.unbind().into()));
                COMMANDS.store(Some(
                    Py::new(py, CommandInvoker::py_new())
                        .expect("could not create the command invoker")
                        .into(),
                ));

                let plugin = create(py).expect("could not create the plugin");

                let count = |attribute: &str| {
                    plugin
                        .getattr(attribute)
                        .and_then(|items| items.len())
                        .expect("could not count")
                };
                assert_eq!(count("hooks"), 4);
                assert_eq!(count("commands"), 3);
                assert!(plugin.hasattr(intern!(py, "cmd_silence")).unwrap_or(false));
            });
        });
    }
}
