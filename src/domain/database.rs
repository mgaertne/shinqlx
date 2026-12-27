//! Port for the database of the plugins.

/// Why the database did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum DatabaseError {
    /// The database is not configured, not reachable or does not answer in time.
    Unavailable,
    /// The database refused the command, for example because the key holds another kind of value.
    Failed,
}

/// The values of the database that the plugins in Rust read and write: texts and sets of texts.
///
/// The keys are the ones the Python plugins use, so both sides see the same data.
pub(crate) trait Database: Send + Sync {
    /// The text at the key, `None` if there is none.
    fn get(&self, key: &str) -> Result<Option<String>, DatabaseError>;

    /// Stores the text at the key.
    fn set(&self, key: &str, value: &str) -> Result<(), DatabaseError>;

    /// Whether the key exists, with a value of any type.
    fn exists(&self, key: &str) -> Result<bool, DatabaseError>;

    /// Removes the key, `false` if there was none.
    fn delete(&self, key: &str) -> Result<bool, DatabaseError>;

    /// Adds the member to the set at the key, `false` if it was a member already.
    fn set_add(&self, key: &str, member: &str) -> Result<bool, DatabaseError>;

    /// Removes the member from the set at the key, `false` if it was not a member.
    fn set_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError>;

    /// The members of the set at the key, in no particular order; none if the key does not exist.
    fn set_members(&self, key: &str) -> Result<Vec<String>, DatabaseError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{Database, DatabaseError};

    #[derive(Debug, Default)]
    struct State {
        texts: BTreeMap<String, String>,
        sets: BTreeMap<String, BTreeSet<String>>,
        down: bool,
    }

    /// A database that lives in memory, so tests need no server. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryDatabase {
        state: Arc<Mutex<State>>,
    }

    impl MemoryDatabase {
        /// A database that cannot be reached.
        pub(crate) fn down() -> Self {
            let database = Self::default();
            database.state.lock().down = true;
            database
        }

        /// Puts the text at the key.
        pub(crate) fn with_text(self, key: &str, value: &str) -> Self {
            self.state
                .lock()
                .texts
                .insert(key.to_owned(), value.to_owned());
            self
        }

        /// Puts the member into the set at the key.
        pub(crate) fn with_member(self, key: &str, member: &str) -> Self {
            self.state
                .lock()
                .sets
                .entry(key.to_owned())
                .or_default()
                .insert(member.to_owned());
            self
        }

        fn up(&self) -> Result<parking_lot::MutexGuard<'_, State>, DatabaseError> {
            let state = self.state.lock();
            if state.down {
                Err(DatabaseError::Unavailable)
            } else {
                Ok(state)
            }
        }
    }

    impl Database for MemoryDatabase {
        fn get(&self, key: &str) -> Result<Option<String>, DatabaseError> {
            Ok(self.up()?.texts.get(key).cloned())
        }

        fn set(&self, key: &str, value: &str) -> Result<(), DatabaseError> {
            self.up()?.texts.insert(key.to_owned(), value.to_owned());
            Ok(())
        }

        fn exists(&self, key: &str) -> Result<bool, DatabaseError> {
            let state = self.up()?;
            Ok(state.texts.contains_key(key) || state.sets.contains_key(key))
        }

        fn delete(&self, key: &str) -> Result<bool, DatabaseError> {
            let mut state = self.up()?;
            let text = state.texts.remove(key).is_some();
            let set = state.sets.remove(key).is_some();
            Ok(text || set)
        }

        fn set_add(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
            Ok(self
                .up()?
                .sets
                .entry(key.to_owned())
                .or_default()
                .insert(member.to_owned()))
        }

        fn set_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
            Ok(self
                .up()?
                .sets
                .get_mut(key)
                .is_some_and(|set| set.remove(member)))
        }

        fn set_members(&self, key: &str) -> Result<Vec<String>, DatabaseError> {
            Ok(self
                .up()?
                .sets
                .get(key)
                .map(|set| set.iter().cloned().collect())
                .unwrap_or_default())
        }
    }

    #[cfg(test)]
    mod memory_database_tests {
        use pretty_assertions::assert_eq;

        use super::{Database, DatabaseError, MemoryDatabase};

        #[test]
        fn a_text_is_read_back_and_removed() {
            let database = MemoryDatabase::default();

            assert_eq!(database.get("a"), Ok(None));
            assert_eq!(database.set("a", "1"), Ok(()));
            assert_eq!(database.get("a"), Ok(Some("1".to_owned())));
            assert_eq!(database.delete("a"), Ok(true));
            assert_eq!(database.delete("a"), Ok(false));
        }

        #[test]
        fn a_set_keeps_its_members_once() {
            let database = MemoryDatabase::default().with_member("s", "x");

            assert_eq!(database.set_add("s", "x"), Ok(false));
            assert_eq!(database.set_add("s", "y"), Ok(true));
            assert_eq!(
                database.set_members("s"),
                Ok(vec!["x".to_owned(), "y".to_owned()])
            );
            assert_eq!(database.set_remove("s", "x"), Ok(true));
            assert_eq!(database.set_remove("s", "x"), Ok(false));
            assert_eq!(database.set_remove("none", "x"), Ok(false));
            assert_eq!(database.set_members("none"), Ok(vec![]));
            assert_eq!(database.delete("s"), Ok(true));
        }

        #[test]
        fn clones_share_their_state_and_a_database_that_is_down_answers_nothing() {
            let database = MemoryDatabase::default().with_text("a", "1");
            let clone = database.clone();
            clone.set("b", "2").expect("memory should store");
            let down = MemoryDatabase::down();

            assert_eq!(database.get("b"), Ok(Some("2".to_owned())));
            assert_eq!(down.get("a"), Err(DatabaseError::Unavailable));
            assert_eq!(down.set("a", "1"), Err(DatabaseError::Unavailable));
            assert_eq!(down.delete("a"), Err(DatabaseError::Unavailable));
            assert_eq!(down.set_add("s", "x"), Err(DatabaseError::Unavailable));
            assert_eq!(down.set_remove("s", "x"), Err(DatabaseError::Unavailable));
            assert_eq!(down.set_members("s"), Err(DatabaseError::Unavailable));
        }
    }
}
