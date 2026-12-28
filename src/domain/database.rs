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

/// The type of the value at a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyKind {
    Missing,
    Text,
    List,
    Set,
    SortedSet,
    Hash,
    Other,
}

impl KeyKind {
    /// The kind for the name that Redis gives the type of a key.
    pub(crate) fn from_name(name: &str) -> Self {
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
}

/// The values of the database that the plugins in Rust read and write: texts and sets of texts.
///
/// The keys are the ones the Python plugins use, so both sides see the same data.
pub(crate) trait Database: Send + Sync {
    /// The text at the key, `None` if there is none.
    fn get(&self, key: &str) -> Result<Option<String>, DatabaseError>;

    /// Stores the text at the key.
    fn set(&self, key: &str, value: &str) -> Result<(), DatabaseError>;

    /// Stores the text at the key only if the key does not exist, `true` if it was stored.
    fn set_if_absent(&self, key: &str, value: &str) -> Result<bool, DatabaseError>;

    /// The texts at the keys, in the order of the keys, `None` where a key has no text.
    fn get_many(&self, keys: &[&str]) -> Result<Vec<Option<String>>, DatabaseError>;

    /// Adds the number to the whole number at the key, `0` where there is none, and gives the new
    /// number; [`DatabaseError::Failed`] if the text is no whole number.
    fn increment(&self, key: &str, delta: i64) -> Result<i64, DatabaseError>;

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

    /// Whether the member is in the set at the key.
    fn set_contains(&self, key: &str, member: &str) -> Result<bool, DatabaseError>;

    /// Adds the number to the whole number in the field of the hash at the key, `0` where there is
    /// none, and gives the new number; [`DatabaseError::Failed`] if the field is no whole number.
    fn hash_increment(&self, key: &str, field: &str, delta: i64) -> Result<i64, DatabaseError>;

    /// The keys that match the glob pattern, in no particular order.
    fn keys(&self, pattern: &str) -> Result<Vec<String>, DatabaseError>;

    /// The type of the value at the key.
    fn key_kind(&self, key: &str) -> Result<KeyKind, DatabaseError>;

    /// The text of the field in the hash at the key, `None` if there is none.
    fn hash_get(&self, key: &str, field: &str) -> Result<Option<String>, DatabaseError>;

    /// Stores the text in the field of the hash at the key, `true` if the field is new.
    fn hash_set(&self, key: &str, field: &str, value: &str) -> Result<bool, DatabaseError>;

    /// Removes the field from the hash at the key, `false` if there was none.
    fn hash_delete(&self, key: &str, field: &str) -> Result<bool, DatabaseError>;

    /// All the fields of the hash at the key with their texts; none if the key does not exist.
    fn hash_all(&self, key: &str) -> Result<Vec<(String, String)>, DatabaseError>;

    /// Puts the text at the front of the list at the key and gives the new length.
    fn list_push_front(&self, key: &str, value: &str) -> Result<usize, DatabaseError>;

    /// Puts the text at the back of the list at the key and gives the new length.
    fn list_push_back(&self, key: &str, value: &str) -> Result<usize, DatabaseError>;

    /// The items from `start` to `stop` of the list at the key, both included; a negative index
    /// counts from the back.
    fn list_range(&self, key: &str, start: i64, stop: i64) -> Result<Vec<String>, DatabaseError>;

    /// The items from `start` to `stop` of the lists at all the keys, one list for each key, in
    /// one call to the database.
    fn list_range_many(
        &self,
        keys: &[&str],
        start: i64,
        stop: i64,
    ) -> Result<Vec<Vec<String>>, DatabaseError>;

    /// The item at the index of the list at the key, `None` if the index is out of the list.
    fn list_get(&self, key: &str, index: i64) -> Result<Option<String>, DatabaseError>;

    /// How many items the list at the key has.
    fn list_len(&self, key: &str) -> Result<usize, DatabaseError>;

    /// Keeps only the items from `start` to `stop` of the list at the key.
    fn list_trim(&self, key: &str, start: i64, stop: i64) -> Result<(), DatabaseError>;

    /// Adds the member with the score to the sorted set at the key or moves it, `true` if the
    /// member is new.
    fn sorted_add(&self, key: &str, member: &str, score: f64) -> Result<bool, DatabaseError>;

    /// Removes the member from the sorted set at the key, `false` if it was not a member.
    fn sorted_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError>;

    /// The members with a score from `min` to `max`, both included, the lowest score first.
    fn sorted_range_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<Vec<(String, f64)>, DatabaseError>;

    /// How many members the sorted set at the key has.
    fn sorted_len(&self, key: &str) -> Result<usize, DatabaseError>;

    /// Adds the number to the score of the member, `0` for a new member, and gives the new score.
    fn sorted_increment(&self, key: &str, member: &str, delta: f64) -> Result<f64, DatabaseError>;

    /// The members from `start` to `stop` by rank, both included, with their scores, the lowest
    /// score first; a negative rank counts from the highest score.
    fn sorted_range(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, DatabaseError>;

    /// As [`sorted_range`](Database::sorted_range), the highest score first.
    fn sorted_range_reversed(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, DatabaseError>;

    /// The score of the member, `None` if it is not in the sorted set.
    fn sorted_score(&self, key: &str, member: &str) -> Result<Option<f64>, DatabaseError>;

    /// Removes the members with a score from `min` to `max`, both included, and counts them.
    fn sorted_remove_range_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<usize, DatabaseError>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{Database, DatabaseError, KeyKind};

    #[derive(Debug, Default)]
    struct State {
        texts: BTreeMap<String, String>,
        sets: BTreeMap<String, BTreeSet<String>>,
        hashes: BTreeMap<String, BTreeMap<String, String>>,
        lists: BTreeMap<String, Vec<String>>,
        sorted: BTreeMap<String, Vec<(String, f64)>>,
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

        /// Puts the field into the hash at the key.
        pub(crate) fn with_field(self, key: &str, field: &str, value: &str) -> Self {
            self.state
                .lock()
                .hashes
                .entry(key.to_owned())
                .or_default()
                .insert(field.to_owned(), value.to_owned());
            self
        }

        /// Puts the item at the back of the list at the key.
        pub(crate) fn with_item(self, key: &str, item: &str) -> Self {
            self.state
                .lock()
                .lists
                .entry(key.to_owned())
                .or_default()
                .push(item.to_owned());
            self
        }

        /// Puts the member with the score into the sorted set at the key.
        pub(crate) fn with_scored(self, key: &str, member: &str, score: f64) -> Self {
            put_scored(
                self.state.lock().sorted.entry(key.to_owned()).or_default(),
                member,
                score,
            );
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

        fn set_if_absent(&self, key: &str, value: &str) -> Result<bool, DatabaseError> {
            let mut state = self.up()?;
            let taken = state.texts.contains_key(key)
                || state.sets.contains_key(key)
                || state.hashes.contains_key(key)
                || state.lists.contains_key(key)
                || state.sorted.contains_key(key);
            if !taken {
                state.texts.insert(key.to_owned(), value.to_owned());
            }
            Ok(!taken)
        }

        fn get_many(&self, keys: &[&str]) -> Result<Vec<Option<String>>, DatabaseError> {
            let state = self.up()?;
            Ok(keys
                .iter()
                .map(|key| state.texts.get(*key).cloned())
                .collect())
        }

        fn increment(&self, key: &str, delta: i64) -> Result<i64, DatabaseError> {
            let mut state = self.up()?;
            let current = match state.texts.get(key) {
                Some(text) => text.parse::<i64>().map_err(|_| DatabaseError::Failed)?,
                None => 0,
            };
            let number = current.checked_add(delta).ok_or(DatabaseError::Failed)?;
            state.texts.insert(key.to_owned(), number.to_string());
            Ok(number)
        }

        fn exists(&self, key: &str) -> Result<bool, DatabaseError> {
            let state = self.up()?;
            Ok(state.texts.contains_key(key)
                || state.sets.contains_key(key)
                || state.hashes.contains_key(key)
                || state.lists.contains_key(key)
                || state.sorted.contains_key(key))
        }

        fn delete(&self, key: &str) -> Result<bool, DatabaseError> {
            let mut state = self.up()?;
            let text = state.texts.remove(key).is_some();
            let set = state.sets.remove(key).is_some();
            let hash = state.hashes.remove(key).is_some();
            let list = state.lists.remove(key).is_some();
            let sorted = state.sorted.remove(key).is_some();
            Ok(text || set || hash || list || sorted)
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

        fn set_contains(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
            Ok(self
                .up()?
                .sets
                .get(key)
                .is_some_and(|set| set.contains(member)))
        }

        fn hash_increment(&self, key: &str, field: &str, delta: i64) -> Result<i64, DatabaseError> {
            let mut state = self.up()?;
            let fields = state.hashes.entry(key.to_owned()).or_default();
            let current = match fields.get(field) {
                Some(text) => text.parse::<i64>().map_err(|_| DatabaseError::Failed)?,
                None => 0,
            };
            let number = current.checked_add(delta).ok_or(DatabaseError::Failed)?;
            fields.insert(field.to_owned(), number.to_string());
            Ok(number)
        }

        fn key_kind(&self, key: &str) -> Result<KeyKind, DatabaseError> {
            let state = self.up()?;
            Ok(if state.texts.contains_key(key) {
                KeyKind::Text
            } else if state.sets.contains_key(key) {
                KeyKind::Set
            } else if state.hashes.contains_key(key) {
                KeyKind::Hash
            } else if state.lists.contains_key(key) {
                KeyKind::List
            } else if state.sorted.contains_key(key) {
                KeyKind::SortedSet
            } else {
                KeyKind::Missing
            })
        }

        fn keys(&self, pattern: &str) -> Result<Vec<String>, DatabaseError> {
            let state = self.up()?;
            Ok(state
                .texts
                .keys()
                .chain(state.sets.keys())
                .chain(state.hashes.keys())
                .chain(state.lists.keys())
                .chain(state.sorted.keys())
                .filter(|key| glob_matches(pattern, key))
                .cloned()
                .collect())
        }

        fn hash_get(&self, key: &str, field: &str) -> Result<Option<String>, DatabaseError> {
            Ok(self
                .up()?
                .hashes
                .get(key)
                .and_then(|fields| fields.get(field))
                .cloned())
        }

        fn hash_set(&self, key: &str, field: &str, value: &str) -> Result<bool, DatabaseError> {
            Ok(self
                .up()?
                .hashes
                .entry(key.to_owned())
                .or_default()
                .insert(field.to_owned(), value.to_owned())
                .is_none())
        }

        fn hash_delete(&self, key: &str, field: &str) -> Result<bool, DatabaseError> {
            let mut state = self.up()?;
            let Some(fields) = state.hashes.get_mut(key) else {
                return Ok(false);
            };
            let removed = fields.remove(field).is_some();
            if fields.is_empty() {
                state.hashes.remove(key);
            }
            Ok(removed)
        }

        fn hash_all(&self, key: &str) -> Result<Vec<(String, String)>, DatabaseError> {
            Ok(self
                .up()?
                .hashes
                .get(key)
                .map(|fields| {
                    fields
                        .iter()
                        .map(|(field, value)| (field.clone(), value.clone()))
                        .collect()
                })
                .unwrap_or_default())
        }

        fn list_push_front(&self, key: &str, value: &str) -> Result<usize, DatabaseError> {
            let mut state = self.up()?;
            let items = state.lists.entry(key.to_owned()).or_default();
            items.insert(0, value.to_owned());
            Ok(items.len())
        }

        fn list_push_back(&self, key: &str, value: &str) -> Result<usize, DatabaseError> {
            let mut state = self.up()?;
            let items = state.lists.entry(key.to_owned()).or_default();
            items.push(value.to_owned());
            Ok(items.len())
        }

        fn list_range(
            &self,
            key: &str,
            start: i64,
            stop: i64,
        ) -> Result<Vec<String>, DatabaseError> {
            Ok(self
                .up()?
                .lists
                .get(key)
                .map(|items| items[list_window(items.len(), start, stop)].to_vec())
                .unwrap_or_default())
        }

        fn list_range_many(
            &self,
            keys: &[&str],
            start: i64,
            stop: i64,
        ) -> Result<Vec<Vec<String>>, DatabaseError> {
            let state = self.up()?;
            Ok(keys
                .iter()
                .map(|key| {
                    state
                        .lists
                        .get(*key)
                        .map(|items| items[list_window(items.len(), start, stop)].to_vec())
                        .unwrap_or_default()
                })
                .collect())
        }

        fn list_get(&self, key: &str, index: i64) -> Result<Option<String>, DatabaseError> {
            Ok(self.up()?.lists.get(key).and_then(|items| {
                let at = if index < 0 {
                    items
                        .len()
                        .checked_sub(usize::try_from(index.unsigned_abs()).ok()?)?
                } else {
                    usize::try_from(index).ok()?
                };
                items.get(at).cloned()
            }))
        }

        fn list_len(&self, key: &str) -> Result<usize, DatabaseError> {
            Ok(self.up()?.lists.get(key).map_or(0, Vec::len))
        }

        fn list_trim(&self, key: &str, start: i64, stop: i64) -> Result<(), DatabaseError> {
            let mut state = self.up()?;
            if let Some(items) = state.lists.get_mut(key) {
                let window = list_window(items.len(), start, stop);
                *items = items[window].to_vec();
                if items.is_empty() {
                    state.lists.remove(key);
                }
            }
            Ok(())
        }

        fn sorted_add(&self, key: &str, member: &str, score: f64) -> Result<bool, DatabaseError> {
            Ok(put_scored(
                self.up()?.sorted.entry(key.to_owned()).or_default(),
                member,
                score,
            ))
        }

        fn sorted_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
            let mut state = self.up()?;
            let Some(members) = state.sorted.get_mut(key) else {
                return Ok(false);
            };
            let before = members.len();
            members.retain(|(name, _)| name != member);
            let removed = members.len() < before;
            if members.is_empty() {
                state.sorted.remove(key);
            }
            Ok(removed)
        }

        fn sorted_range_by_score(
            &self,
            key: &str,
            min: f64,
            max: f64,
        ) -> Result<Vec<(String, f64)>, DatabaseError> {
            Ok(self
                .up()?
                .sorted
                .get(key)
                .into_iter()
                .flatten()
                .filter(|(_, score)| (min..=max).contains(score))
                .cloned()
                .collect())
        }

        fn sorted_len(&self, key: &str) -> Result<usize, DatabaseError> {
            Ok(self.up()?.sorted.get(key).map_or(0, Vec::len))
        }

        fn sorted_increment(
            &self,
            key: &str,
            member: &str,
            delta: f64,
        ) -> Result<f64, DatabaseError> {
            let mut state = self.up()?;
            let members = state.sorted.entry(key.to_owned()).or_default();
            let current = members
                .iter()
                .find(|(name, _)| name == member)
                .map_or(0.0, |(_, score)| *score);
            let score = current + delta;
            put_scored(members, member, score);
            Ok(score)
        }

        fn sorted_range(
            &self,
            key: &str,
            start: i64,
            stop: i64,
        ) -> Result<Vec<(String, f64)>, DatabaseError> {
            Ok(self
                .up()?
                .sorted
                .get(key)
                .map(|members| members[list_window(members.len(), start, stop)].to_vec())
                .unwrap_or_default())
        }

        fn sorted_range_reversed(
            &self,
            key: &str,
            start: i64,
            stop: i64,
        ) -> Result<Vec<(String, f64)>, DatabaseError> {
            Ok(self
                .up()?
                .sorted
                .get(key)
                .map(|members| {
                    let mut highest_first = members.clone();
                    highest_first.reverse();
                    highest_first[list_window(members.len(), start, stop)].to_vec()
                })
                .unwrap_or_default())
        }

        fn sorted_score(&self, key: &str, member: &str) -> Result<Option<f64>, DatabaseError> {
            Ok(self.up()?.sorted.get(key).and_then(|members| {
                members
                    .iter()
                    .find(|(name, _)| name == member)
                    .map(|(_, score)| *score)
            }))
        }

        fn sorted_remove_range_by_score(
            &self,
            key: &str,
            min: f64,
            max: f64,
        ) -> Result<usize, DatabaseError> {
            let mut state = self.up()?;
            let Some(members) = state.sorted.get_mut(key) else {
                return Ok(0);
            };
            let before = members.len();
            members.retain(|(_, score)| !(min..=max).contains(score));
            let removed = before - members.len();
            if members.is_empty() {
                state.sorted.remove(key);
            }
            Ok(removed)
        }
    }

    /// The part of a list of the length that `start` to `stop` name, both included, where a
    /// negative index counts from the back; empty if they name nothing.
    pub(crate) fn list_window(length: usize, start: i64, stop: i64) -> core::ops::Range<usize> {
        let length = i64::try_from(length).unwrap_or(i64::MAX);
        let first = if start < 0 {
            (length + start).max(0)
        } else {
            start
        };
        let last = if stop < 0 {
            length + stop
        } else {
            stop.min(length - 1)
        };
        if first > last || first >= length {
            return 0..0;
        }
        usize::try_from(first).unwrap_or_default()..usize::try_from(last + 1).unwrap_or_default()
    }

    /// Puts the member at the score, in the order of the scores and then of the names; `true` if
    /// the member is new.
    fn put_scored(members: &mut Vec<(String, f64)>, member: &str, score: f64) -> bool {
        let known = members.len();
        members.retain(|(name, _)| name != member);
        let is_new = members.len() == known;
        members.push((member.to_owned(), score));
        members.sort_by(|(name, first), (other, second)| {
            first.total_cmp(second).then_with(|| name.cmp(other))
        });
        is_new
    }

    /// Whether the text matches the pattern, where `*` stands for any text and `?` for any
    /// character.
    pub(crate) fn glob_matches(pattern: &str, text: &str) -> bool {
        fn matches(pattern: &[char], text: &[char]) -> bool {
            match pattern.split_first() {
                None => text.is_empty(),
                Some((&'*', rest)) => {
                    (0..=text.len()).any(|skipped| matches(rest, &text[skipped..]))
                }
                Some((&'?', rest)) => text
                    .split_first()
                    .is_some_and(|(_, tail)| matches(rest, tail)),
                Some((expected, rest)) => text
                    .split_first()
                    .is_some_and(|(found, tail)| found == expected && matches(rest, tail)),
            }
        }
        matches(
            &pattern.chars().collect::<Vec<_>>(),
            &text.chars().collect::<Vec<_>>(),
        )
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
        fn a_number_is_counted_and_several_texts_are_read_at_once() {
            let database = MemoryDatabase::default()
                .with_text("a", "1")
                .with_text("word", "x");

            assert_eq!(database.increment("a", 4), Ok(5));
            assert_eq!(database.increment("new", -1), Ok(-1));
            assert_eq!(database.increment("word", 1), Err(DatabaseError::Failed));
            assert_eq!(
                database.increment("a", i64::MAX),
                Err(DatabaseError::Failed)
            );
            assert_eq!(database.set_if_absent("a", "other"), Ok(false));
            assert_eq!(database.set_if_absent("fresh", "first"), Ok(true));
            assert_eq!(
                database.get_many(&["word", "none", "fresh"]),
                Ok(vec![Some("x".to_owned()), None, Some("first".to_owned())])
            );
            assert_eq!(database.get_many(&[]), Ok(vec![]));
        }

        #[test]
        fn a_member_and_a_counter_in_a_hash_are_found() {
            let database = MemoryDatabase::default().with_member("s", "x");

            assert_eq!(database.set_contains("s", "x"), Ok(true));
            assert_eq!(database.set_contains("s", "y"), Ok(false));
            assert_eq!(database.set_contains("none", "x"), Ok(false));
            assert_eq!(database.hash_increment("h", "kills", 2), Ok(2));
            assert_eq!(database.hash_increment("h", "kills", 3), Ok(5));
            assert_eq!(database.hash_set("h", "name", "bob"), Ok(true));
            assert_eq!(
                database.hash_increment("h", "name", 1),
                Err(DatabaseError::Failed)
            );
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
            assert_eq!(down.exists("a"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.set_if_absent("a", "1"),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.get_many(&["a"]), Err(DatabaseError::Unavailable));
            assert_eq!(down.increment("a", 1), Err(DatabaseError::Unavailable));
            assert_eq!(down.set_contains("s", "x"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.hash_increment("h", "f", 1),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.keys("*"), Err(DatabaseError::Unavailable));
            assert_eq!(down.hash_get("h", "f"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.hash_set("h", "f", "v"),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.hash_delete("h", "f"), Err(DatabaseError::Unavailable));
            assert_eq!(down.hash_all("h"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.list_push_front("l", "x"),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(
                down.list_push_back("l", "x"),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.list_range("l", 0, -1), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.list_range_many(&["l"], 0, -1),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.list_get("l", 0), Err(DatabaseError::Unavailable));
            assert_eq!(down.list_len("l"), Err(DatabaseError::Unavailable));
            assert_eq!(down.list_trim("l", 0, 1), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.sorted_add("z", "m", 1.0),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(
                down.sorted_remove("z", "m"),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(
                down.sorted_range_by_score("z", 0.0, 1.0),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.sorted_len("z"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.sorted_increment("z", "m", 1.0),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(
                down.sorted_range("z", 0, -1),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(
                down.sorted_range_reversed("z", 0, -1),
                Err(DatabaseError::Unavailable)
            );
            assert_eq!(down.sorted_score("z", "m"), Err(DatabaseError::Unavailable));
            assert_eq!(
                down.sorted_remove_range_by_score("z", 0.0, 1.0),
                Err(DatabaseError::Unavailable)
            );
        }

        #[test]
        fn a_hash_keeps_its_fields() {
            let database = MemoryDatabase::default().with_field("h", "a", "1");

            assert_eq!(database.hash_get("h", "a"), Ok(Some("1".to_owned())));
            assert_eq!(database.hash_get("h", "none"), Ok(None));
            assert_eq!(database.hash_set("h", "a", "2"), Ok(false));
            assert_eq!(database.hash_set("h", "b", "3"), Ok(true));
            assert_eq!(
                database.hash_all("h"),
                Ok(vec![
                    ("a".to_owned(), "2".to_owned()),
                    ("b".to_owned(), "3".to_owned())
                ])
            );
            assert_eq!(database.hash_all("none"), Ok(vec![]));
            assert_eq!(database.hash_delete("h", "a"), Ok(true));
            assert_eq!(database.hash_delete("h", "a"), Ok(false));
            assert_eq!(database.hash_delete("none", "a"), Ok(false));
            assert_eq!(database.hash_delete("h", "b"), Ok(true));
            assert_eq!(database.exists("h"), Ok(false));
        }

        #[test]
        fn a_list_is_pushed_read_and_trimmed() {
            let database = MemoryDatabase::default().with_item("l", "b");

            assert_eq!(database.list_push_front("l", "a"), Ok(2));
            assert_eq!(database.list_push_back("l", "c"), Ok(3));
            assert_eq!(database.list_len("l"), Ok(3));
            assert_eq!(database.list_len("none"), Ok(0));
            assert_eq!(
                database.list_range("l", 0, -1),
                Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
            );
            assert_eq!(database.list_range("l", 1, 1), Ok(vec!["b".to_owned()]));
            assert_eq!(database.list_range("l", 5, 9), Ok(vec![]));
            assert_eq!(database.list_range("none", 0, -1), Ok(vec![]));
            assert_eq!(
                database.list_range_many(&["l", "none"], 0, 0),
                Ok(vec![vec!["a".to_owned()], vec![]])
            );
            assert_eq!(database.list_range_many(&[], 0, -1), Ok(vec![]));
            assert_eq!(database.list_get("l", -1), Ok(Some("c".to_owned())));
            assert_eq!(database.list_get("l", 3), Ok(None));
            assert_eq!(database.list_get("l", -4), Ok(None));
            assert_eq!(database.list_trim("l", 1, 1), Ok(()));
            assert_eq!(database.list_range("l", 0, -1), Ok(vec!["b".to_owned()]));
            assert_eq!(database.list_trim("l", 4, 9), Ok(()));
            assert_eq!(database.exists("l"), Ok(false));
        }

        #[test]
        fn a_sorted_set_orders_its_members_by_score() {
            let database = MemoryDatabase::default().with_scored("z", "late", 30.0);

            assert_eq!(database.sorted_add("z", "early", 10.0), Ok(true));
            assert_eq!(database.sorted_add("z", "late", 20.0), Ok(false));
            assert_eq!(database.sorted_len("z"), Ok(2));
            assert_eq!(database.sorted_len("none"), Ok(0));
            assert_eq!(
                database.sorted_range_by_score("z", 15.0, f64::INFINITY),
                Ok(vec![("late".to_owned(), 20.0)])
            );
            assert_eq!(database.sorted_range_by_score("none", 0.0, 1.0), Ok(vec![]));
            assert_eq!(database.sorted_remove("z", "late"), Ok(true));
            assert_eq!(database.sorted_remove("z", "late"), Ok(false));
            assert_eq!(database.sorted_remove("none", "late"), Ok(false));
            assert_eq!(database.sorted_remove("z", "early"), Ok(true));
            assert_eq!(database.exists("z"), Ok(false));
        }

        #[test]
        fn a_sorted_set_is_ranked_scored_and_counted_up() {
            let database = MemoryDatabase::default()
                .with_scored("z", "low", 1.0)
                .with_scored("z", "mid", 5.0)
                .with_scored("z", "high", 9.0);

            assert_eq!(
                database.sorted_range("z", 0, 1),
                Ok(vec![("low".to_owned(), 1.0), ("mid".to_owned(), 5.0)])
            );
            assert_eq!(
                database.sorted_range_reversed("z", 0, 0),
                Ok(vec![("high".to_owned(), 9.0)])
            );
            assert_eq!(database.sorted_range("none", 0, -1), Ok(vec![]));
            assert_eq!(database.sorted_score("z", "mid"), Ok(Some(5.0)));
            assert_eq!(database.sorted_score("z", "none"), Ok(None));
            assert_eq!(database.sorted_increment("z", "mid", 10.0), Ok(15.0));
            assert_eq!(database.sorted_increment("z", "new", 2.5), Ok(2.5));
            assert_eq!(database.sorted_remove_range_by_score("z", 0.0, 3.0), Ok(2));
            assert_eq!(database.sorted_remove_range_by_score("z", 0.0, 3.0), Ok(0));
            assert_eq!(
                database.sorted_remove_range_by_score("none", 0.0, 3.0),
                Ok(0)
            );
            assert_eq!(database.sorted_len("z"), Ok(2));
        }

        #[test]
        fn the_keys_of_every_type_are_found_by_a_pattern() {
            let database = MemoryDatabase::default()
                .with_text("q:a", "1")
                .with_member("q:s", "x")
                .with_field("q:h", "f", "v")
                .with_scored("q:z", "m", 1.0);

            let mut found = database.keys("q:?").unwrap_or_default();
            found.sort();

            assert_eq!(found, ["q:a", "q:h", "q:s", "q:z"]);
            assert_eq!(database.keys("*:z"), Ok(vec!["q:z".to_owned()]));
            assert_eq!(database.keys("other*"), Ok(vec![]));
        }
    }
}
