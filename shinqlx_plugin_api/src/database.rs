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

use crate::HostError;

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
}

/// Everything the database can do, for what wants all of it.
pub trait Database: Keyspace + Strings + Sets + Hashes + SortedSets {}

impl<T: Keyspace + Strings + Sets + Hashes + SortedSets + ?Sized> Database for T {}

#[cfg(test)]
mod database_tests {
    use pretty_assertions::assert_eq;

    use super::{Database, Hashes, Keyspace, Sets, SortedSets, Strings};
    use crate::HostError;

    struct Nothing;

    impl Keyspace for Nothing {}
    impl Strings for Nothing {}
    impl Sets for Nothing {}
    impl Hashes for Nothing {}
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
    }

    #[test]
    fn what_implements_the_traits_is_a_database() {
        assert_eq!(through(&Nothing), Err(HostError::EngineUnavailable));
    }
}
