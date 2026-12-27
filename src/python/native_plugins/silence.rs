use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use super::{rust_entry, timed_entries};
use crate::python;
use crate::python::Plugin;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;

static STARTED: AtomicBool = AtomicBool::new(false);

fn silences_key(steam_id: i64) -> String {
    format!("{}:silences", python::player_key(steam_id))
}

/// The plugin `silence` mutes players temporarily, written in Rust. It keeps its name and its place
/// in the list of the plugins, but it has no hooks and no commands in Python; only `is_silenced` is
/// left for the Python plugins that ask it.
#[pyclass(name = "silence", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Silence;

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
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::start_plugin(&STARTED, || {
        Arc::new(crate::native_plugins::silence::Silence::default())
    });
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Silence),
    )?;
    Ok(plugin.into_super())
}

#[cfg(test)]
mod silence_tests {
    use pyo3::intern;
    use pyo3::types::{IntoPyDict, PyDict};
    use rstest::rstest;

    use super::{Silence, silences_key};
    use crate::python::native_plugins::test_support::{FakeRedis, REDIS_5};
    use crate::python::native_plugins::{create_native_plugin, has_native_plugin, test_support};
    use crate::python::plugin::PluginMethods;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::pyshinqlx_test_support::RestoredAttribute;
    use crate::python::{Plugin, pyshinqlx_test_support};
    use crate::test_prelude::*;

    const TARGET_ID: i64 = 1003;
    const FAR_FUTURE: f64 = 4_000_000_000.0;

    fn with_silence<F>(test: F)
    where
        F: FnOnce(&Bound<'_, Silence>, &Bound<'_, PyAny>),
    {
        pyshinqlx_test_support::with_connected_players(MemoryCvars::default(), &[], || {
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
                    PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Silence),
                )
                .expect("could not create the plugin");
                let database = plugin.as_super().get_db().expect("no database");
                test(&plugin, &database);
            });
        });
    }

    fn silence(
        database: &Bound<'_, PyAny>,
        silence_id: u32,
        score: f64,
        expires: &str,
        reason: &str,
    ) {
        let key = silences_key(TARGET_ID);
        database
            .getattr("zsets")
            .and_then(|zsets| {
                zsets
                    .call_method1("setdefault", (&key, PyDict::new(zsets.py())))?
                    .set_item(silence_id.to_string(), score)
            })
            .expect("could not store the score");
        database
            .getattr("hashes")
            .and_then(|hashes| {
                hashes.set_item(
                    format!("{key}:{silence_id}"),
                    [("expires", expires), ("reason", reason)].into_py_dict(hashes.py())?,
                )
            })
            .expect("could not store the details");
    }

    #[test]
    fn the_plugin_silence_is_still_a_native_plugin() {
        assert!(has_native_plugin("silence"));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_the_plugin_has_no_hooks_and_no_commands_but_answers_is_silenced(
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, "silence")
                .expect("silence should be a native plugin")
                .expect("the entry should be made");

            let count = |attribute: &str| {
                plugin
                    .getattr(attribute)
                    .and_then(|items| items.len())
                    .expect("could not count")
            };
            assert_eq!(count("hooks"), 0);
            assert_eq!(count("commands"), 0);
            assert!(plugin.hasattr(intern!(py, "is_silenced")).unwrap_or(false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_silenced_gives_other_plugins_the_expiry_the_score_and_the_reason(_pyshinqlx_setup: ()) {
        with_silence(|plugin, database| {
            silence(database, 0, FAR_FUTURE, "2096-10-02 12:00:00", "rude");

            let result = Silence::is_silenced(plugin, TARGET_ID);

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
        with_silence(|plugin, _database| {
            let result = Silence::is_silenced(plugin, TARGET_ID);

            assert!(result.is_ok_and(|silenced| silenced.is_none()));
        });
    }
}
