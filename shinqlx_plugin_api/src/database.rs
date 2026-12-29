//! The database that the Python plugins use, by the type of the values.
//!
//! Every trait stands for what the database can do with one type, so a plugin imports what it
//! needs: a plugin that only reads texts imports [`Strings`], and gets the operations on the keys
//! that every type shares with it, because [`Keyspace`] is a supertrait. A [`Host`](crate::Host)
//! is a [`Database`], and a `&dyn Host` is a `&dyn Database` where a helper wants no more than
//! that.
//!
//! The methods of a host that has no database answer [`HostError::EngineUnavailable`]; one whose
//! database does not answer says [`HostError::Database`].
//!
//! ```
//! use shinqlx_plugin_api::database::{Database, Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::HostError;
//!
//! fn forget_the_player(database: &dyn Database, key: &str) -> Result<bool, HostError> {
//!     database.del(key)
//! }
//!
//! # fn main() -> Result<(), HostError> {
//! let host = MemoryHost::default();
//!
//! host.set("greeting", "hello")?;
//! assert_eq!(host.get("greeting")?, Some("hello".to_owned()));
//! assert_eq!(host.incr_by("visits", 2)?, 2);
//!
//! host.sadd("admins", "76561198000000001")?;
//! assert!(host.sismember("admins", "76561198000000001")?);
//!
//! host.hset("player:1", "name", "Ada")?;
//! assert_eq!(host.hget("player:1", "name")?, Some("Ada".to_owned()));
//!
//! host.zadd("scores", "Ada", 12.0)?;
//! assert_eq!(host.zscore("scores", "Ada")?, Some(12.0));
//!
//! host.rpush("log", "started")?;
//! assert_eq!(host.lrange("log", 0, -1)?, ["started"]);
//!
//! assert_eq!(host.key_type("scores")?, KeyType::SortedSet);
//! assert!(forget_the_player(&host, "player:1")?);
//! assert_eq!(host.key_type("player:1")?, KeyType::Missing);
//! # Ok(())
//! # }
//! ```

use crate::HostError;

/// The type of the value at a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyType {
    /// There is no such key.
    Missing,
    /// A text.
    Text,
    /// A list.
    List,
    /// A set.
    Set,
    /// A sorted set.
    SortedSet,
    /// A hash.
    Hash,
    /// A type that plugins do not use.
    Other,
}

impl KeyType {
    /// The type for the name that Redis gives it: `none`, `string`, `list`, `set`, `zset` or `hash`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "none" => Self::Missing,
            "string" => Self::Text,
            "list" => Self::List,
            "set" => Self::Set,
            "zset" => Self::SortedSet,
            "hash" => Self::Hash,
            _ => Self::Other,
        }
    }

    /// The name that Redis gives the type.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "none",
            Self::Text => "string",
            Self::List => "list",
            Self::Set => "set",
            Self::SortedSet => "zset",
            Self::Hash => "hash",
            Self::Other => "other",
        }
    }
}

/// What a database can do with a key, whatever the type of the value is.
pub trait Keyspace {
    /// Whether the key exists, with a value of any type.
    ///
    /// # Errors
    ///
    /// [`HostError::Database`] if the database does not answer, [`HostError::EngineUnavailable`]
    /// if the host has none.
    fn exists(&self, _key: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the key and its value, `false` if there was none.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn del(&self, _key: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The keys that match the glob pattern (`*`, `?` and `[...]` as in Redis), in no particular
    /// order. The host walks the keys in steps, so a big database does not stop the game, but a
    /// pattern that starts with `*` still looks at every key.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn keys(&self, _pattern: &str) -> Result<Vec<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The type of the value at the key, [`KeyType::Missing`] if there is none.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn key_type(&self, _key: &str) -> Result<KeyType, HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Keys that hold a text.
pub trait Strings: Keyspace {
    /// The text at the key, `None` if there is none.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn get(&self, _key: &str) -> Result<Option<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Stores the text at the key.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn set(&self, _key: &str, _value: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Stores the text at the key only if the key does not exist; `true` if it was stored.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn set_nx(&self, _key: &str, _value: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The texts at the keys, one answer for each key in the order of the keys: `None` where a key
    /// has no text. One call to the database serves all the keys.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn mget(&self, _keys: &[&str]) -> Result<Vec<Option<String>>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Adds the number to the number that the text at the key holds, which is `0` where there is
    /// no key, and gives the new number. `-1` counts down, and the text has to be a whole number
    /// or the call answers [`HostError::Database`].
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn incr_by(&self, _key: &str, _delta: i64) -> Result<i64, HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Keys that hold a set of texts.
pub trait Sets: Keyspace {
    /// Adds the member to the set at the key, `false` if it was a member already.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn sadd(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the member from the set at the key, `false` if it was not a member.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn srem(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The members of the set at the key, in no particular order; none if the key does not exist.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn smembers(&self, _key: &str) -> Result<Vec<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Whether the member is in the set at the key.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn sismember(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Keys that hold a hash, fields with a text each.
pub trait Hashes: Keyspace {
    /// The text of the field in the hash at the key, `None` if there is none.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn hget(&self, _key: &str, _field: &str) -> Result<Option<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Stores the text in the field of the hash at the key, `true` if the field is new.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn hset(&self, _key: &str, _field: &str, _value: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the field from the hash at the key, `false` if there was none.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn hdel(&self, _key: &str, _field: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// All the fields of the hash at the key with their texts, in no particular order; none if the
    /// key does not exist.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn hgetall(&self, _key: &str) -> Result<Vec<(String, String)>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Adds the number to the number that the field of the hash at the key holds, which is `0`
    /// where there is none, and gives the new number.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists), and [`HostError::Database`] if the field holds no whole
    /// number.
    fn hincr_by(&self, _key: &str, _field: &str, _delta: i64) -> Result<i64, HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Keys that hold a list of texts, in the order they were pushed.
///
/// Indexes count from the front of the list; a negative one counts from the back, so `-1` is the
/// last item. A range includes both of its ends, as in Redis.
pub trait Lists: Keyspace {
    /// Puts the text at the front of the list at the key and gives the length of the list.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn lpush(&self, _key: &str, _value: &str) -> Result<usize, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Puts the text at the back of the list at the key and gives the length of the list.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn rpush(&self, _key: &str, _value: &str) -> Result<usize, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The items from `start` to `stop` of the list at the key, none if the key does not exist.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn lrange(&self, _key: &str, _start: i64, _stop: i64) -> Result<Vec<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The items from `start` to `stop` of the lists at all the keys, one list for each key in the
    /// order of the keys, empty where a key does not exist. One call to the database serves all
    /// the keys.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn lrange_many(
        &self,
        _keys: &[&str],
        _start: i64,
        _stop: i64,
    ) -> Result<Vec<Vec<String>>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The item at the index of the list at the key, `None` if the index is out of the list.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn lindex(&self, _key: &str, _index: i64) -> Result<Option<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// How many items the list at the key has, none if the key does not exist.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn llen(&self, _key: &str) -> Result<usize, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Keeps only the items from `start` to `stop` of the list at the key.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn ltrim(&self, _key: &str, _start: i64, _stop: i64) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Keys that hold a sorted set: members that are ordered by a score.
pub trait SortedSets: Keyspace {
    /// Adds the member with the score to the sorted set at the key, or moves it to the score if it
    /// is a member already; `true` if the member is new.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zadd(&self, _key: &str, _member: &str, _score: f64) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the member from the sorted set at the key, `false` if it was not a member.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zrem(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The members with a score from `min` to `max`, both included, and their scores, the lowest
    /// score first; `f64::NEG_INFINITY` and `f64::INFINITY` leave a side open.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zrange_by_score(
        &self,
        _key: &str,
        _min: f64,
        _max: f64,
    ) -> Result<Vec<(String, f64)>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// How many members the sorted set at the key has, none if the key does not exist.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zcard(&self, _key: &str) -> Result<usize, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Adds the number to the score of the member, which is `0` for a member that is not in the
    /// sorted set yet, and gives the new score.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zincr_by(&self, _key: &str, _member: &str, _delta: f64) -> Result<f64, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The members from `start` to `stop` by rank, both included, and their scores, the lowest
    /// score first; a negative rank counts from the highest score.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zrange(&self, _key: &str, _start: i64, _stop: i64) -> Result<Vec<(String, f64)>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// As [`zrange`](SortedSets::zrange), but the highest score comes first, so rank `0` is the
    /// member with the highest score.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zrevrange(
        &self,
        _key: &str,
        _start: i64,
        _stop: i64,
    ) -> Result<Vec<(String, f64)>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The score of the member, `None` if it is not in the sorted set.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zscore(&self, _key: &str, _member: &str) -> Result<Option<f64>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the members with a score from `min` to `max`, both included, and tells how many
    /// there were.
    ///
    /// # Errors
    ///
    /// As [`exists`](Keyspace::exists).
    fn zrem_range_by_score(&self, _key: &str, _min: f64, _max: f64) -> Result<usize, HostError> {
        Err(HostError::EngineUnavailable)
    }
}

/// Everything the database can do, for what wants all of it.
pub trait Database: Keyspace + Strings + Sets + Hashes + Lists + SortedSets {}

impl<T: Keyspace + Strings + Sets + Hashes + Lists + SortedSets + ?Sized> Database for T {}

#[cfg(test)]
mod database_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{Database, Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};
    use crate::HostError;

    #[rstest]
    #[case("none", KeyType::Missing)]
    #[case("string", KeyType::Text)]
    #[case("list", KeyType::List)]
    #[case("set", KeyType::Set)]
    #[case("zset", KeyType::SortedSet)]
    #[case("hash", KeyType::Hash)]
    #[case("stream", KeyType::Other)]
    fn a_type_is_found_by_the_name_of_redis(#[case] name: &str, #[case] expected: KeyType) {
        assert_eq!(KeyType::from_name(name), expected);
        if expected != KeyType::Other {
            assert_eq!(expected.name(), name);
        }
    }

    #[test]
    fn a_database_that_does_nothing_does_not_know_the_type() {
        assert_eq!(Nothing.key_type("key"), Err(HostError::EngineUnavailable));
    }

    struct Nothing;

    impl Keyspace for Nothing {}
    impl Strings for Nothing {}
    impl Sets for Nothing {}
    impl Hashes for Nothing {}
    impl Lists for Nothing {}
    impl SortedSets for Nothing {}

    fn through(database: &dyn Database) -> Result<Option<String>, HostError> {
        database.get("key")
    }

    #[test]
    fn a_database_that_does_nothing_is_not_there() {
        assert_eq!(Nothing.exists("key"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.del("key"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.get("key"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.set("key", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.sadd("key", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.srem("key", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.smembers("key"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.keys("*"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.set_nx("key", "x"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.mget(&["key"]), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.incr_by("key", 1), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.sismember("key", "x"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.hincr_by("key", "f", 1),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.hget("key", "f"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.hset("key", "f", "x"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.hdel("key", "f"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.hgetall("key"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.zadd("key", "m", 1.0),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.zrem("key", "m"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.zrange_by_score("key", 0.0, 1.0),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.zcard("key"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.zincr_by("key", "m", 1.0),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.zrange("key", 0, -1),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.zrevrange("key", 0, -1),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.zscore("key", "m"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.zrem_range_by_score("key", 0.0, 1.0),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.lpush("key", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.rpush("key", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.lrange("key", 0, -1),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Nothing.lrange_many(&["key"], 0, -1),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Nothing.lindex("key", 0), Err(HostError::EngineUnavailable));
        assert_eq!(Nothing.llen("key"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Nothing.ltrim("key", 0, 1),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn what_implements_the_traits_is_a_database() {
        assert_eq!(through(&Nothing), Err(HostError::EngineUnavailable));
    }
}
