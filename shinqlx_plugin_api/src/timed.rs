//! Entries with a time limit, such as the bans or the silences of a player.
//!
//! The entries of a player live in a sorted set at a key such as `minqlx:players:<steam id>:silences`:
//! the member is the number of the entry and the score the Unix time at which it expires. The details
//! of an entry (`expires`, `reason`, `issued`, `issued_by`) are a hash at `<key>:<number>`. That is
//! the layout of the Python plugins `ban` and `silence`, so Rust and Python plugins share the data.

use crate::host::{Host, HostError};

const SECONDS_PER_DAY: f64 = 86_400.0;
const UNITS: [(&str, f64); 7] = [
    ("second", 1.0),
    ("minute", 60.0),
    ("hour", 3_600.0),
    ("day", SECONDS_PER_DAY),
    ("week", 7.0 * SECONDS_PER_DAY),
    ("month", 30.0 * SECONDS_PER_DAY),
    ("year", 52.0 * 7.0 * SECONDS_PER_DAY),
];

/// An entry that has not expired yet.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Entry {
    /// When the entry expires, as `2025-12-31 23:59:59` in the time zone of the server.
    pub expires: String,
    /// The Unix time at which the entry expires.
    pub score: f64,
    /// Why the entry was made, empty if no reason was given.
    pub reason: String,
}

impl Entry {
    /// An entry as the database holds it.
    #[must_use]
    pub fn new(expires: impl Into<String>, score: f64, reason: impl Into<String>) -> Self {
        Self {
            expires: expires.into(),
            score,
            reason: reason.into(),
        }
    }
}

/// Converts a length such as `2 days` into seconds. Months count as 30 days and years as 52 weeks.
/// The unit may be in the plural and the text may go on after it, `None` for a length that is
/// not a positive number of one of the units.
#[must_use]
pub fn length_in_seconds(length: &str) -> Option<f64> {
    let length = length.to_lowercase();
    let digits = length.find(|character: char| !character.is_ascii_digit())?;
    let number = length[..digits].parse::<f64>().ok()?;
    let unit = length[digits..].strip_prefix(' ')?;
    let seconds = UNITS
        .iter()
        .find(|(name, _)| unit.starts_with(name))
        .map(|(_, seconds)| *seconds)?;
    (number > 0.0).then_some(number * seconds)
}

/// The Unix time in whole seconds, rounded down.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "Unix times far outside of the i64 range are rejected by the host as out of range"
)]
pub fn whole_seconds(unix_time: f64) -> i64 {
    unix_time.floor() as i64
}

fn time_of(host: &dyn Host, epoch: f64) -> Result<String, HostError> {
    host.local_time(whole_seconds(epoch))
}

/// The numbers and the expiry of the entries under the key that have not expired yet, the one that
/// expires last at the end.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub fn active_entries(host: &dyn Host, key: &str) -> Result<Vec<(String, f64)>, HostError> {
    host.zrange_by_score(key, host.unix_time(), f64::INFINITY)
}

/// The entry under the key that expires last, `None` if there is none that has not expired.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub fn latest_entry(host: &dyn Host, key: &str) -> Result<Option<Entry>, HostError> {
    let entries = active_entries(host, key)?;
    let Some((number, score)) = entries.last() else {
        return Ok(None);
    };

    let details = host.hgetall(&format!("{key}:{number}"))?;
    let detail = |name: &str| {
        details
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.clone())
    };
    Ok(Some(Entry {
        expires: match detail("expires") {
            Some(expires) => expires,
            None => time_of(host, *score)?,
        },
        score: *score,
        reason: detail("reason").unwrap_or_default(),
    }))
}

/// Stores a new entry under the key that lasts for `seconds` from now.
///
/// The details come before the entry, so an entry is never there without them.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer, and [`HostError::EngineUnavailable`] if
/// the host cannot tell the time of the expiry.
pub fn store_entry(
    host: &dyn Host,
    key: &str,
    issued_by: u64,
    seconds: f64,
    reason: &str,
) -> Result<Entry, HostError> {
    let issued_at = host.unix_time();
    let score = issued_at + seconds;
    let expires = time_of(host, score)?;
    let number = host.zcard(key)?;

    let details = format!("{key}:{number}");
    host.hset(&details, "expires", &expires)?;
    host.hset(&details, "reason", reason)?;
    host.hset(&details, "issued", &time_of(host, issued_at)?)?;
    host.hset(&details, "issued_by", &issued_by.to_string())?;
    host.zadd(key, &number.to_string(), score)?;

    Ok(Entry {
        expires,
        score,
        reason: reason.to_owned(),
    })
}

/// Expires the entries at once by lowering their score to zero.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub fn revoke_entries(
    host: &dyn Host,
    key: &str,
    entries: &[(String, f64)],
) -> Result<(), HostError> {
    for (number, score) in entries {
        host.zincr_by(key, number, -score)?;
    }
    Ok(())
}

#[cfg(test)]
mod timed_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{active_entries, latest_entry, length_in_seconds, revoke_entries, store_entry};
    use crate::host::{Host, HostError};
    use crate::testing::MemoryHost;

    const KEY: &str = "minqlx:players:7:silences";

    #[rstest]
    #[case("1 second", Some(1.0))]
    #[case("2 Minutes", Some(120.0))]
    #[case("1 hour", Some(3_600.0))]
    #[case("3 days", Some(259_200.0))]
    #[case("1 week", Some(604_800.0))]
    #[case("1 month", Some(2_592_000.0))]
    #[case("1 year", Some(31_449_600.0))]
    #[case("1 day and more", Some(86_400.0))]
    #[case("0 days", None)]
    #[case("x days", None)]
    #[case("5 parsecs", None)]
    #[case("1day", None)]
    #[case("12", None)]
    #[case("", None)]
    fn lengths_are_converted_to_seconds(#[case] length: &str, #[case] expected: Option<f64>) {
        assert_eq!(length_in_seconds(length), expected);
    }

    #[test]
    fn a_stored_entry_is_the_latest_until_it_expires() {
        let host = MemoryHost::default();

        let stored =
            store_entry(&host, KEY, 42, 3_600.0, "spam").expect("the entry should be stored");
        let latest = latest_entry(&host, KEY).expect("the entry should be read");

        assert_eq!(latest, Some(stored.clone()));
        assert_eq!(stored.reason, "spam");
        assert_eq!(stored.score, host.unix_time() + 3_600.0);
        assert_eq!(
            host.field(&format!("{KEY}:0"), "issued_by"),
            Some("42".to_owned())
        );
        assert_eq!(
            host.field(&format!("{KEY}:0"), "reason"),
            Some("spam".to_owned())
        );
        assert_eq!(
            host.field(&format!("{KEY}:0"), "expires"),
            Some(stored.expires)
        );
    }

    #[test]
    fn the_entry_that_expires_last_is_the_latest() {
        let host = MemoryHost::default();
        store_entry(&host, KEY, 1, 60.0, "short").expect("the entry should be stored");
        store_entry(&host, KEY, 1, 7_200.0, "long").expect("the entry should be stored");
        store_entry(&host, KEY, 1, 600.0, "middle").expect("the entry should be stored");

        let latest = latest_entry(&host, KEY).expect("the entry should be read");

        assert_eq!(latest.map(|entry| entry.reason), Some("long".to_owned()));
        assert_eq!(
            active_entries(&host, KEY).map(|entries| entries.len()),
            Ok(3)
        );
    }

    #[test]
    fn an_entry_that_has_expired_is_not_active() {
        let host = MemoryHost::default().with_scored(KEY, "0", 1_700_000_000.0 - 10.0);

        assert_eq!(active_entries(&host, KEY), Ok(vec![]));
        assert_eq!(latest_entry(&host, KEY), Ok(None));
    }

    #[test]
    fn an_entry_without_details_still_has_an_expiry() {
        let host = MemoryHost::default().with_scored(KEY, "0", 4_102_444_800.0);

        let latest = latest_entry(&host, KEY)
            .expect("the entry should be read")
            .expect("there should be an entry");

        assert_eq!(latest.expires, "2100-01-01 00:00:00");
        assert_eq!(latest.reason, "");
    }

    #[test]
    fn revoked_entries_are_no_longer_active() {
        let host = MemoryHost::default();
        store_entry(&host, KEY, 1, 600.0, "a").expect("the entry should be stored");
        store_entry(&host, KEY, 1, 1_200.0, "b").expect("the entry should be stored");
        let active = active_entries(&host, KEY).expect("the entries should be read");

        assert_eq!(revoke_entries(&host, KEY, &active), Ok(()));

        assert_eq!(active_entries(&host, KEY), Ok(vec![]));
        assert_eq!(host.score(KEY, "0"), Some(0.0));
    }

    #[test]
    fn a_database_that_does_not_answer_is_an_error() {
        let host = MemoryHost::default().with_database_down();

        assert_eq!(active_entries(&host, KEY), Err(HostError::Database));
        assert_eq!(latest_entry(&host, KEY), Err(HostError::Database));
        assert_eq!(
            store_entry(&host, KEY, 1, 60.0, ""),
            Err(HostError::Database)
        );
        assert_eq!(
            revoke_entries(&host, KEY, &[("0".to_owned(), 1.0)]),
            Err(HostError::Database)
        );
    }
}
