use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use pyo3::exceptions::{PyKeyError, PyValueError};

use super::{cvar_flag, cvar_float, cvar_int, rust_entry, timed_entries};
use crate::native_plugins::ban::{LeaveAction, leave_action};
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::{Player, PlayerMethods, Plugin, player_key};

static STARTED: AtomicBool = AtomicBool::new(false);

const LEAVER_BAN_CVAR: &str = "qlx_leaverBan";

fn bans_key(steam_id: i64) -> String {
    format!("{}:bans", player_key(steam_id))
}

fn counter_key(steam_id: i64, counter: &str) -> String {
    format!("{}:{counter}", player_key(steam_id))
}

/// A count as the database returns it: an integer, text or the bytes of text.
fn count_of(value: &Bound<'_, PyAny>) -> PyResult<i64> {
    if let Ok(count) = value.extract::<i64>() {
        return Ok(count);
    }
    let text = value.extract::<String>().or_else(|_| {
        value
            .extract::<Vec<u8>>()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    })?;
    text.trim()
        .parse()
        .map_err(|_| PyValueError::new_err(format!("invalid literal for int(): '{text}'")))
}

fn stored_count(database: &Bound<'_, PyAny>, key: &str) -> PyResult<Option<i64>> {
    let py = database.py();
    match database.get_item(key) {
        Ok(value) => count_of(&value).map(Some),
        Err(err) if err.is_instance_of::<PyKeyError>(py) => Ok(None),
        Err(err) => Err(err),
    }
}

/// The plugin `ban` bans players temporarily and for leaving too many games, written in Rust. It
/// keeps its name and its place in the list of the plugins, but it has no hooks and no commands in
/// Python; only `is_banned` and `leave_status` are left for the Python plugins that ask it.
#[pyclass(name = "ban", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Ban;

#[pymethods]
impl Ban {
    /// The expiry and the reason of the longest active ban of the player, for other plugins.
    fn is_banned<'py>(
        slf: &Bound<'py, Self>,
        steam_id: i64,
    ) -> PyResult<Option<(Bound<'py, PyAny>, String)>> {
        let database = slf.as_super().get_db()?;
        timed_entries::latest_entry(&database, &bans_key(steam_id))?
            .map(|banned| {
                Ok((
                    timed_entries::expiry_datetime(slf.py(), &banned.expires)?,
                    banned.reason,
                ))
            })
            .transpose()
    }

    /// Tells the player the share of the games that they completed and that leaving more will get them banned, for other plugins.
    fn warn_player(_slf: &Bound<'_, Self>, player: &Bound<'_, Player>, ratio: f64) -> PyResult<()> {
        player.tell(
            &format!(
                "^7You have only completed ^6{:.1}^7 percent of your games.",
                ratio * 100.0
            ),
            None,
        )?;
        player.tell("^7If you keep leaving you ^6will^7 be banned.", None)
    }

    /// The action (`"warn"`, `"ban"` or `None`) and the share of completed games, for other plugins.
    fn leave_status(
        slf: &Bound<'_, Self>,
        steam_id: i64,
    ) -> PyResult<Option<(Option<&'static str>, f64)>> {
        if !cvar_flag(LEAVER_BAN_CVAR)? {
            return Ok(None);
        }

        let database = slf.as_super().get_db()?;
        let (Some(completed), Some(left)) = (
            stored_count(&database, &counter_key(steam_id, "games_completed"))?,
            stored_count(&database, &counter_key(steam_id, "games_left"))?,
        ) else {
            return Ok(None);
        };

        Ok(leave_action(
            completed,
            left,
            cvar_int("qlx_leaverBanMinimumGames")?,
            cvar_float("qlx_leaverBanWarnThreshold")?.clamp(0.0, 1.0),
            cvar_float("qlx_leaverBanThreshold")?.clamp(0.0, 1.0),
        )
        .map(|(action, ratio)| match action {
            Some(LeaveAction::Warn) => (Some("warn"), ratio),
            Some(LeaveAction::Ban) => (Some("ban"), ratio),
            None => (None, ratio),
        }))
    }
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::start_plugin(&STARTED, || {
        Arc::new(crate::native_plugins::ban::Ban::default())
    });
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Ban),
    )?;
    Ok(plugin.into_super())
}

#[cfg(test)]
mod ban_tests {
    use core::ffi::CStr;

    use pyo3::types::PyDict;
    use rstest::rstest;

    use super::{Ban, bans_key, count_of, counter_key};
    use crate::engine::types::team_t;
    use crate::python::native_plugins::test_support::{FakeRedis, REDIS_5, ServerCommands};
    use crate::python::native_plugins::{create_native_plugin, has_native_plugin, test_support};
    use crate::python::plugin::PluginMethods;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::RestoredAttribute;
    use crate::python::{Plugin, pyshinqlx_test_support};
    use crate::test_prelude::*;

    const TARGET_ID: i64 = 1003;
    const FAR_FUTURE: f64 = 4_000_000_000.0;
    const LEAVER_CVARS: [(&str, &CStr); 4] = [
        ("qlx_leaverBan", c"1"),
        ("qlx_leaverBanMinimumGames", c"15"),
        ("qlx_leaverBanWarnThreshold", c"0.78"),
        ("qlx_leaverBanThreshold", c"0.63"),
    ];

    fn with_ban<F>(cvars: &'static [(&'static str, &'static CStr)], test: F)
    where
        F: FnOnce(&Bound<'_, Ban>, &Bound<'_, PyAny>),
    {
        pyshinqlx_test_support::with_connected_players(
            pyshinqlx_test_support::memory_cvars(cvars),
            &[],
            || {
                Python::attach(|py| {
                    let _fake_redis = FakeRedis::install(py, REDIS_5);
                    let module = test_support::database_module(py);
                    let plugin_class = py.get_type::<Plugin>();
                    let _restore_database =
                        RestoredAttribute::capture(plugin_class.as_any(), "database");
                    plugin_class
                        .setattr("database", module.getattr("Database").expect("no Database"))
                        .expect("could not set the database");

                    let plugin = Bound::new(
                        py,
                        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Ban),
                    )
                    .expect("could not create the plugin");
                    let database = plugin.as_super().get_db().expect("no database");
                    test(&plugin, &database);
                });
            },
        );
    }

    fn store(database: &Bound<'_, PyAny>, key: &str, value: &str) {
        database
            .getattr("strings")
            .and_then(|strings| strings.set_item(key, value))
            .expect("could not store the value");
    }

    fn ban(database: &Bound<'_, PyAny>, ban_id: u32, score: f64, expires: &str, reason: &str) {
        let key = bans_key(TARGET_ID);
        database
            .getattr("zsets")
            .and_then(|zsets| {
                zsets
                    .call_method1("setdefault", (&key, PyDict::new(zsets.py())))?
                    .set_item(ban_id.to_string(), score)
            })
            .expect("could not store the score");
        database
            .getattr("hashes")
            .and_then(|hashes| {
                let details = PyDict::new(hashes.py());
                details.set_item("expires", expires)?;
                details.set_item("reason", reason)?;
                hashes.set_item(format!("{key}:{ban_id}"), details)
            })
            .expect("could not store the details");
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn warn_player_tells_the_share_of_completed_games(_pyshinqlx_setup: ()) {
        pyshinqlx_test_support::with_connected_teamed_players(
            pyshinqlx_test_support::memory_cvars(&[]),
            &[(3, "Eve^7", team_t::TEAM_SPECTATOR)],
            || {
                let commands = ServerCommands::capture();
                Python::attach(|py| {
                    let plugin = Bound::new(
                        py,
                        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Ban),
                    )
                    .expect("could not create the plugin");
                    let target = test_support::real_player_with_id(py, 3, TARGET_ID, "Eve^7", "");

                    let result = Ban::warn_player(&plugin, &target, 2.0 / 3.0);

                    assert!(result.is_ok());
                    assert_eq!(
                        commands.printed(py),
                        [
                            "^7You have only completed ^666.7^7 percent of your games.",
                            "^7If you keep leaving you ^6will^7 be banned."
                        ]
                    );
                });
            },
        );
    }

    #[test]
    fn the_plugin_ban_is_still_a_native_plugin() {
        assert!(has_native_plugin("ban"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_count_converts_from_integers_text_and_bytes(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let counted = |value: Bound<'_, PyAny>| count_of(&value).ok();

            assert_eq!(
                counted(7_i64.into_pyobject(py).unwrap().into_any()),
                Some(7)
            );
            assert_eq!(
                counted(" 12 ".into_pyobject(py).unwrap().into_any()),
                Some(12)
            );
            assert_eq!(
                counted(pyo3::types::PyBytes::new(py, b"31").into_any()),
                Some(31)
            );
            assert_eq!(counted("x".into_pyobject(py).unwrap().into_any()), None);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands_but_answers_for_other_plugins(
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "ban")
                .expect("ban should be a native plugin")
                .expect("the entry should be made");

            let count = |attribute: &str| {
                plugin
                    .getattr(attribute)
                    .and_then(|items| items.len())
                    .expect("could not count")
            };
            assert_eq!(count("hooks"), 0);
            assert_eq!(count("commands"), 0);
            for method in ["is_banned", "leave_status", "warn_player"] {
                assert!(plugin.hasattr(method).unwrap_or(false));
            }
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_banned_gives_other_plugins_the_expiry_and_the_reason(_pyshinqlx_setup: ()) {
        with_ban(&[], |plugin, database| {
            ban(database, 0, FAR_FUTURE, "2096-10-02 12:00:00", "rude");
            let py = plugin.py();

            let result = Ban::is_banned(plugin, TARGET_ID);

            let (expires, reason) = result
                .expect("is_banned failed")
                .expect("the player should be banned");
            assert_eq!(reason, "rude");
            assert_eq!(
                expires
                    .call_method1("strftime", ("%Y-%m-%d %H:%M:%S",))
                    .and_then(|expires| expires.extract::<String>())
                    .expect("could not format the expiry"),
                "2096-10-02 12:00:00"
            );
            assert!(
                expires
                    .is_instance(
                        &py.import("datetime")
                            .and_then(|datetime| datetime.getattr("datetime"))
                            .expect("no datetime")
                    )
                    .expect("could not check the type")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_banned_is_none_without_an_active_ban(_pyshinqlx_setup: ()) {
        with_ban(&[], |plugin, _database| {
            let result = Ban::is_banned(plugin, TARGET_ID);

            assert!(result.is_ok_and(|banned| banned.is_none()));
        });
    }

    #[rstest]
    #[case("9", "6", Some(("ban", 0.6)))]
    #[case("10", "5", Some(("warn", 10.0 / 15.0)))]
    #[case("15", "0", None)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn leave_status_gives_other_plugins_the_action_and_the_ratio(
        _pyshinqlx_setup: (),
        #[case] completed: &str,
        #[case] left: &str,
        #[case] expected: Option<(&str, f64)>,
    ) {
        with_ban(&LEAVER_CVARS, |plugin, database| {
            store(
                database,
                &counter_key(TARGET_ID, "games_completed"),
                completed,
            );
            store(database, &counter_key(TARGET_ID, "games_left"), left);

            let result = Ban::leave_status(plugin, TARGET_ID);

            let status = result.expect("leave_status failed");
            match expected {
                Some((action, ratio)) => {
                    assert_eq!(status, Some((Some(action), ratio)));
                }
                None => {
                    let (action, ratio) = status.expect("there should be a status");
                    assert_eq!(action, None);
                    assert_eq!(ratio, 1.0);
                }
            }
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn leave_status_is_none_without_games_or_the_leaver_ban(_pyshinqlx_setup: ()) {
        with_ban(&LEAVER_CVARS, |plugin, _database| {
            let result = Ban::leave_status(plugin, TARGET_ID);

            assert!(result.is_ok_and(|status| status.is_none()));
        });
        with_ban(&[("qlx_leaverBan", c"0")], |plugin, database| {
            store(database, &counter_key(TARGET_ID, "games_completed"), "1");
            store(database, &counter_key(TARGET_ID, "games_left"), "9");

            let result = Ban::leave_status(plugin, TARGET_ID);

            assert!(result.is_ok_and(|status| status.is_none()));
        });
    }
}
