use core::hint::cold_path;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use pyo3::exceptions::PyValueError;
use pyo3::intern;
use pyo3::types::IntoPyDict;

use crate::python::prelude::*;

const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// The latest active entry of a sorted set of timed entries, such as the bans or silences of a player.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    pub(super) expires: String,
    pub(super) score: f64,
    pub(super) reason: String,
}

pub(super) fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

pub(super) fn local_time(epoch: f64) -> PyResult<String> {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "epochs far outside of the i64 range are rejected as out of range below"
    )]
    Timestamp::from_second(epoch.floor() as i64)
        .map(|time| {
            time.to_zoned_datetime(TimeZone::system())
                .strftime(TIME_FORMAT)
                .to_string()
        })
        .map_err(|_| {
            cold_path();
            PyValueError::new_err("timestamp out of range for platform time_t")
        })
}

pub(super) fn expiry_datetime<'py>(py: Python<'py>, expires: &str) -> PyResult<Bound<'py, PyAny>> {
    py.import(intern!(py, "datetime"))?
        .getattr(intern!(py, "datetime"))?
        .call_method1(intern!(py, "strptime"), (expires, TIME_FORMAT))
}

/// The ids and expiries of the entries under `key` that have not yet expired, the latest last.
pub(super) fn active_entries(
    database: &Bound<'_, PyAny>,
    key: &str,
) -> PyResult<Vec<(String, f64)>> {
    let py = database.py();
    database
        .call_method(
            intern!(py, "zrangebyscore"),
            (key, now(), "+inf"),
            Some(&[("withscores", true)].into_py_dict(py)?),
        )?
        .extract()
}

pub(super) fn latest_entry(database: &Bound<'_, PyAny>, key: &str) -> PyResult<Option<Entry>> {
    let py = database.py();
    let entries = active_entries(database, key)?;
    let Some((entry_id, score)) = entries.last() else {
        return Ok(None);
    };

    let details = database
        .call_method1(intern!(py, "hgetall"), (format!("{key}:{entry_id}"),))?
        .extract::<HashMap<String, String>>()?;
    Ok(Some(Entry {
        expires: match details.get("expires") {
            Some(expires) => expires.clone(),
            None => local_time(*score)?,
        },
        score: *score,
        reason: details.get("reason").cloned().unwrap_or_default(),
    }))
}

#[cfg(test)]
mod timed_entries_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyValueError;
    use pyo3::types::PyDict;
    use rstest::rstest;

    use super::{Entry, active_entries, expiry_datetime, latest_entry, local_time, now};
    use crate::python::native_plugins::test_support;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::*;

    const KEY: &str = "sample:bans";
    const FAR_FUTURE: f64 = 4_000_000_000.0;

    fn database(py: Python<'_>) -> Bound<'_, PyAny> {
        test_support::database_module(py)
            .getattr("Database")
            .and_then(|class| class.call1((py.None(),)))
            .expect("could not create the database")
    }

    fn store(database: &Bound<'_, PyAny>, entry_id: &str, score: f64, details: &[(&str, &str)]) {
        let py = database.py();
        database
            .getattr("zsets")
            .and_then(|zsets| {
                zsets
                    .call_method1("setdefault", (KEY, PyDict::new(py)))?
                    .set_item(entry_id, score)
            })
            .expect("could not store the score");
        if details.is_empty() {
            return;
        }
        let stored = PyDict::new(py);
        for (key, value) in details {
            stored
                .set_item(key, value)
                .expect("could not set the detail");
        }
        database
            .getattr("hashes")
            .and_then(|hashes| hashes.set_item(format!("{KEY}:{entry_id}"), stored))
            .expect("could not store the details");
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads the clock of the system, which Miri does not allow"
    )]
    fn now_is_a_recent_unix_time() {
        assert!(now() > 1_700_000_000.0);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads the time zone of the system, which Miri does not allow"
    )]
    fn local_time_writes_the_date_and_the_time() {
        let text = local_time(0.0).expect("the epoch is in range");

        assert_eq!(text.len(), 19);
        assert_eq!(text.as_bytes()[4], b'-');
        assert_eq!(text.as_bytes()[10], b' ');
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn local_time_refuses_an_epoch_out_of_range(_pyshinqlx_setup: ()) {
        let error = local_time(f64::MAX).expect_err("the epoch is out of range");

        Python::attach(|py| assert!(error.is_instance_of::<PyValueError>(py)));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn expiry_datetime_reads_the_stored_text(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let parsed = expiry_datetime(py, "2030-01-02 03:04:05").expect("the text is a date");

            assert_eq!(
                parsed
                    .getattr("year")
                    .and_then(|year| year.extract::<i32>())
                    .expect("no year"),
                2030
            );
            assert!(expiry_datetime(py, "tomorrow").is_err());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn active_entries_leave_out_the_expired_ones(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let database = database(py);
            store(&database, "1", 1.0, &[]);
            store(&database, "2", FAR_FUTURE, &[]);

            assert_eq!(
                active_entries(&database, KEY).expect("could not read the entries"),
                [("2".to_owned(), FAR_FUTURE)]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn latest_entry_is_none_without_active_entries(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let database = database(py);
            store(&database, "1", 1.0, &[("reason", "long ago")]);

            assert_eq!(latest_entry(&database, KEY).expect("no answer"), None);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn latest_entry_gives_the_stored_details(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let database = database(py);
            store(
                &database,
                "7",
                FAR_FUTURE,
                &[("expires", "2096-10-02 07:06:40"), ("reason", "spam")],
            );

            assert_eq!(
                latest_entry(&database, KEY).expect("no answer"),
                Some(Entry {
                    expires: "2096-10-02 07:06:40".to_owned(),
                    score: FAR_FUTURE,
                    reason: "spam".to_owned(),
                })
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn latest_entry_without_an_expiry_reads_it_from_the_score(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let database = database(py);
            store(&database, "7", FAR_FUTURE, &[("reason", "spam")]);

            let entry = latest_entry(&database, KEY)
                .expect("no answer")
                .expect("there is an entry");

            assert_eq!(
                entry.expires,
                local_time(FAR_FUTURE).expect("the score is in range")
            );
            assert_eq!(entry.reason, "spam");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn latest_entry_without_details_has_no_reason(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let database = database(py);
            store(&database, "7", FAR_FUTURE, &[]);

            let entry = latest_entry(&database, KEY)
                .expect("no answer")
                .expect("there is an entry");

            assert_eq!(entry.reason, "");
            assert_eq!(entry.score, FAR_FUTURE);
        });
    }
}
