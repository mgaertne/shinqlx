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
