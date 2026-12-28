//! The database of the plugins in Redis, for the plugins in Rust.
//!
//! The address, the database number, the password and the Unix socket come from the same cvars as
//! for the Python plugins (`qlx_redisAddress`, `qlx_redisDatabase`, `qlx_redisPassword`,
//! `qlx_redisUnixSocket`), and `qlx_database` has to name Redis. The connection is made on first
//! use. Every step waits one second at most, so a database that does not answer cannot stop the
//! server for longer.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use core::time::Duration;
use std::path::PathBuf;

use parking_lot::Mutex;
use redis::{
    Client, Commands, Connection, ConnectionAddr, IntoConnectionInfo, RedisConnectionInfo,
    RedisError,
};

use crate::composition;
use crate::domain::cvar::CvarStore;
use crate::domain::database::{Database, DatabaseError, KeyKind};

const TIMEOUT: Duration = Duration::from_secs(1);
const DEFAULT_PORT: &str = "6379";

/// Where and how to reach Redis, as the `qlx_redis*` cvars configure it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Settings {
    address: String,
    database: i64,
    unix_socket: bool,
    password: String,
}

impl Settings {
    /// The settings of the cvars, `None` if Redis is not the database or a cvar is not usable.
    fn from_cvars(cvars: &dyn CvarStore) -> Option<Self> {
        let value = |name: &str| cvars.get(name).ok().flatten();
        value("qlx_database")?
            .eq_ignore_ascii_case("redis")
            .then_some(())?;
        Some(Self {
            address: value("qlx_redisAddress")?,
            database: value("qlx_redisDatabase")?.parse().ok()?,
            unix_socket: value("qlx_redisUnixSocket")
                .is_some_and(|flag| !flag.is_empty() && flag != "0"),
            password: value("qlx_redisPassword")?,
        })
    }

    fn address(&self) -> Option<ConnectionAddr> {
        if self.unix_socket {
            return Some(ConnectionAddr::Unix(PathBuf::from(&self.address)));
        }
        let (host, port) = self
            .address
            .split_once(':')
            .unwrap_or((&self.address, DEFAULT_PORT));
        let port = if port.is_empty() { DEFAULT_PORT } else { port };
        Some(ConnectionAddr::Tcp(host.to_owned(), port.parse().ok()?))
    }

    fn connect(&self, timeout: Duration) -> Result<Connection, DatabaseError> {
        let mut redis = RedisConnectionInfo::default().set_db(self.database);
        if !self.password.is_empty() {
            redis = redis.set_password(&self.password);
        }
        let info = self
            .address()
            .ok_or(DatabaseError::Unavailable)?
            .into_connection_info()
            .map_err(|_| DatabaseError::Unavailable)?
            .set_redis_settings(redis);
        let connection = Client::open(info)
            .and_then(|client| client.get_connection_with_timeout(timeout))
            .map_err(|_| DatabaseError::Unavailable)?;
        connection
            .set_read_timeout(Some(timeout))
            .and_then(|()| connection.set_write_timeout(Some(timeout)))
            .map_err(|_| DatabaseError::Unavailable)?;
        Ok(connection)
    }
}

type Connector = Box<dyn Fn() -> Result<Connection, DatabaseError> + Send + Sync>;

/// A connection to Redis that is made when it is first needed and again after it was lost.
pub(crate) struct RedisDatabase {
    connect: Connector,
    connection: Mutex<Option<Connection>>,
}

impl core::fmt::Debug for RedisDatabase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RedisDatabase")
            .field("connected", &self.connection.lock().is_some())
            .finish_non_exhaustive()
    }
}

impl RedisDatabase {
    /// A database that reads the cvars each time it has to connect.
    pub(crate) fn configured_by_cvars() -> Self {
        Self::connecting_with(Box::new(|| {
            Settings::from_cvars(&*composition::cvars())
                .ok_or(DatabaseError::Unavailable)?
                .connect(TIMEOUT)
        }))
    }

    fn connecting_with(connect: Connector) -> Self {
        Self {
            connect,
            connection: Mutex::new(None),
        }
    }

    /// Runs the command; a connection that was lost is made again once.
    fn run<T>(
        &self,
        command: impl Fn(&mut Connection) -> Result<T, RedisError>,
    ) -> Result<T, DatabaseError> {
        let mut slot = self.connection.lock();
        let mut connection = match slot.take() {
            Some(connection) => connection,
            None => (self.connect)()?,
        };
        match command(&mut connection) {
            Ok(value) => {
                *slot = Some(connection);
                Ok(value)
            }
            Err(error) if is_lost(&error) => {
                let mut fresh = (self.connect)()?;
                let result = command(&mut fresh).map_err(|error| failure(&error));
                if result.is_ok() {
                    *slot = Some(fresh);
                }
                result
            }
            Err(error) => {
                if !is_unusable(&error) {
                    *slot = Some(connection);
                }
                Err(failure(&error))
            }
        }
    }
}

/// The connection is gone, so a new one may help. A timeout is not retried: the wait would double.
fn is_lost(error: &RedisError) -> bool {
    (error.is_io_error() || error.is_connection_dropped()) && !error.is_timeout()
}

/// The connection may hold an answer that nobody reads, or none at all.
fn is_unusable(error: &RedisError) -> bool {
    error.is_io_error() || error.is_connection_dropped()
}

fn failure(error: &RedisError) -> DatabaseError {
    if is_unusable(error) {
        DatabaseError::Unavailable
    } else {
        DatabaseError::Failed
    }
}

impl Database for RedisDatabase {
    fn get(&self, key: &str) -> Result<Option<String>, DatabaseError> {
        self.run(|connection| connection.get(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), DatabaseError> {
        self.run(|connection| connection.set(key, value))
    }

    fn set_if_absent(&self, key: &str, value: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.set_nx::<_, _, bool>(key, value))
    }

    fn get_many(&self, keys: &[&str]) -> Result<Vec<Option<String>>, DatabaseError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        self.run(|connection| connection.mget(keys))
    }

    fn increment(&self, key: &str, delta: i64) -> Result<i64, DatabaseError> {
        self.run(|connection| connection.incr(key, delta))
    }

    fn exists(&self, key: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.exists::<_, bool>(key))
    }

    fn delete(&self, key: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.del::<_, i64>(key))
            .map(|removed| removed > 0)
    }

    fn set_add(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.sadd::<_, _, i64>(key, member))
            .map(|added| added > 0)
    }

    fn set_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.srem::<_, _, i64>(key, member))
            .map(|removed| removed > 0)
    }

    fn set_members(&self, key: &str) -> Result<Vec<String>, DatabaseError> {
        self.run(|connection| connection.smembers(key))
    }

    fn set_contains(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.sismember(key, member))
    }

    fn hash_increment(&self, key: &str, field: &str, delta: i64) -> Result<i64, DatabaseError> {
        self.run(|connection| connection.hincr(key, field, delta))
    }

    fn key_kind(&self, key: &str) -> Result<KeyKind, DatabaseError> {
        self.run(|connection| {
            let name: String = redis::cmd("TYPE").arg(key).query(connection)?;
            Ok(KeyKind::from_name(&name))
        })
    }

    fn keys(&self, pattern: &str) -> Result<Vec<String>, DatabaseError> {
        self.run(|connection| {
            let mut found = BTreeSet::new();
            let mut cursor = 0_u64;
            loop {
                let (next, batch): (u64, Vec<String>) = redis::cmd("SCAN")
                    .arg(cursor)
                    .arg("MATCH")
                    .arg(pattern)
                    .arg("COUNT")
                    .arg(SCAN_STEP)
                    .query(connection)?;
                found.extend(batch);
                if next == 0 {
                    return Ok(found.into_iter().collect());
                }
                cursor = next;
            }
        })
    }

    fn hash_get(&self, key: &str, field: &str) -> Result<Option<String>, DatabaseError> {
        self.run(|connection| connection.hget(key, field))
    }

    fn hash_set(&self, key: &str, field: &str, value: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.hset::<_, _, _, i64>(key, field, value))
            .map(|added| added > 0)
    }

    fn hash_delete(&self, key: &str, field: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.hdel::<_, _, i64>(key, field))
            .map(|removed| removed > 0)
    }

    fn hash_all(&self, key: &str) -> Result<Vec<(String, String)>, DatabaseError> {
        self.run(|connection| connection.hgetall::<_, BTreeMap<String, String>>(key))
            .map(|fields| fields.into_iter().collect())
    }

    fn list_push_front(&self, key: &str, value: &str) -> Result<usize, DatabaseError> {
        self.run(|connection| connection.lpush(key, value))
    }

    fn list_push_back(&self, key: &str, value: &str) -> Result<usize, DatabaseError> {
        self.run(|connection| connection.rpush(key, value))
    }

    fn list_range(&self, key: &str, start: i64, stop: i64) -> Result<Vec<String>, DatabaseError> {
        self.run(|connection| {
            connection.lrange(
                key,
                isize::try_from(start).unwrap_or(isize::MAX),
                isize::try_from(stop).unwrap_or(isize::MAX),
            )
        })
    }

    fn list_range_many(
        &self,
        keys: &[&str],
        start: i64,
        stop: i64,
    ) -> Result<Vec<Vec<String>>, DatabaseError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let (start, stop) = (rank(start), rank(stop));
        self.run(|connection| {
            let mut pipeline = redis::pipe();
            for key in keys {
                pipeline.lrange(*key, start, stop);
            }
            pipeline.query::<Vec<Vec<String>>>(connection)
        })
    }

    fn list_get(&self, key: &str, index: i64) -> Result<Option<String>, DatabaseError> {
        self.run(|connection| connection.lindex(key, isize::try_from(index).unwrap_or(isize::MAX)))
    }

    fn list_len(&self, key: &str) -> Result<usize, DatabaseError> {
        self.run(|connection| connection.llen(key))
    }

    fn list_trim(&self, key: &str, start: i64, stop: i64) -> Result<(), DatabaseError> {
        self.run(|connection| {
            connection.ltrim(
                key,
                isize::try_from(start).unwrap_or(isize::MAX),
                isize::try_from(stop).unwrap_or(isize::MAX),
            )
        })
    }

    fn sorted_add(&self, key: &str, member: &str, score: f64) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.zadd::<_, _, _, i64>(key, member, score))
            .map(|added| added > 0)
    }

    fn sorted_remove(&self, key: &str, member: &str) -> Result<bool, DatabaseError> {
        self.run(|connection| connection.zrem::<_, _, i64>(key, member))
            .map(|removed| removed > 0)
    }

    fn sorted_range_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<Vec<(String, f64)>, DatabaseError> {
        let (min, max) = (score_bound(min), score_bound(max));
        self.run(|connection| {
            connection.zrangebyscore_withscores::<_, _, _, Vec<(String, f64)>>(key, &min, &max)
        })
    }

    fn sorted_len(&self, key: &str) -> Result<usize, DatabaseError> {
        self.run(|connection| connection.zcard(key))
    }

    fn sorted_increment(&self, key: &str, member: &str, delta: f64) -> Result<f64, DatabaseError> {
        self.run(|connection| connection.zincr(key, member, delta))
    }

    fn sorted_range(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, DatabaseError> {
        let (start, stop) = (rank(start), rank(stop));
        self.run(|connection| connection.zrange_withscores(key, start, stop))
    }

    fn sorted_range_reversed(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, DatabaseError> {
        let (start, stop) = (rank(start), rank(stop));
        self.run(|connection| connection.zrevrange_withscores(key, start, stop))
    }

    fn sorted_score(&self, key: &str, member: &str) -> Result<Option<f64>, DatabaseError> {
        self.run(|connection| connection.zscore(key, member))
    }

    fn sorted_remove_range_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<usize, DatabaseError> {
        let (min, max) = (score_bound(min), score_bound(max));
        self.run(|connection| connection.zrembyscore(key, &min, &max))
    }
}

/// How many keys a step of the scan looks at, so a big database does not stop the game.
const SCAN_STEP: u32 = 500;

/// A rank as the client of Redis takes it.
fn rank(index: i64) -> isize {
    isize::try_from(index).unwrap_or(if index < 0 { isize::MIN } else { isize::MAX })
}

/// A bound of a range of scores as Redis writes it; the infinities leave the side open.
fn score_bound(score: f64) -> String {
    if score == f64::INFINITY {
        "+inf".to_owned()
    } else if score == f64::NEG_INFINITY {
        "-inf".to_owned()
    } else {
        score.to_string()
    }
}

#[cfg(test)]
mod fake_redis {
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::sync::Arc;
    use core::net::SocketAddr;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use parking_lot::Mutex;

    use crate::domain::database::memory::{glob_matches, list_window};

    fn parse_index(text: &str) -> i64 {
        text.parse().unwrap_or_default()
    }

    #[derive(Debug, Default)]
    struct Store {
        texts: BTreeMap<(i64, String), String>,
        sets: BTreeMap<(i64, String), BTreeSet<String>>,
        hashes: BTreeMap<(i64, String), BTreeMap<String, String>>,
        lists: BTreeMap<(i64, String), Vec<String>>,
        sorted: BTreeMap<(i64, String), Vec<(String, f64)>>,
    }

    /// A server on the loopback interface that speaks as much of Redis as the adapter needs.
    pub(super) struct FakeRedis {
        address: SocketAddr,
        store: Arc<Mutex<Store>>,
        connections: Arc<AtomicUsize>,
        hang_ups: Arc<AtomicUsize>,
    }

    impl FakeRedis {
        pub(super) fn start(password: &'static str) -> Self {
            let listener =
                TcpListener::bind("127.0.0.1:0").expect("a loopback port should be free");
            let address = listener.local_addr().expect("the listener has an address");
            let fake = Self {
                address,
                store: Arc::default(),
                connections: Arc::default(),
                hang_ups: Arc::default(),
            };
            let (store, connections, hang_ups) = (
                Arc::clone(&fake.store),
                Arc::clone(&fake.connections),
                Arc::clone(&fake.hang_ups),
            );
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    connections.fetch_add(1, Ordering::SeqCst);
                    let (store, hang_ups) = (Arc::clone(&store), Arc::clone(&hang_ups));
                    thread::spawn(move || serve(stream, password, &store, &hang_ups));
                }
            });
            fake
        }

        pub(super) fn address(&self) -> String {
            self.address.to_string()
        }

        /// How many connections were made.
        pub(super) fn connections(&self) -> usize {
            self.connections.load(Ordering::SeqCst)
        }

        /// Closes the connection that sends the next command, without an answer.
        pub(super) fn hang_up_once(&self) {
            self.hang_ups.fetch_add(1, Ordering::SeqCst);
        }

        pub(super) fn text(&self, database: i64, key: &str) -> Option<String> {
            self.store
                .lock()
                .texts
                .get(&(database, key.to_owned()))
                .cloned()
        }
    }

    fn read_command(reader: &mut BufReader<TcpStream>) -> Option<Vec<String>> {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let count: usize = line.trim().strip_prefix('*')?.parse().ok()?;
        let mut arguments = Vec::new();
        for _ in 0..count {
            line.clear();
            reader.read_line(&mut line).ok()?;
            let length: usize = line.trim().strip_prefix('$')?.parse().ok()?;
            let mut bytes = vec![0; length + 2];
            reader.read_exact(&mut bytes).ok()?;
            bytes.truncate(length);
            arguments.push(String::from_utf8(bytes).ok()?);
        }
        Some(arguments)
    }

    fn bulk(text: &str) -> String {
        format!("${}\r\n{text}\r\n", text.len())
    }

    fn serve(stream: TcpStream, password: &str, store: &Mutex<Store>, hang_ups: &AtomicUsize) {
        let Ok(mut writer) = stream.try_clone() else {
            return;
        };
        let mut reader = BufReader::new(stream);
        let (mut database, mut authenticated) = (0_i64, password.is_empty());
        while let Some(arguments) = read_command(&mut reader) {
            if hang_ups
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                    left.checked_sub(1)
                })
                .is_ok()
            {
                return;
            }
            let command = arguments[0].to_ascii_uppercase();
            let key = arguments.get(1).cloned().unwrap_or_default();
            let slot = (database, key.clone());
            let mut store = store.lock();
            let answer = match command.as_str() {
                "AUTH" if arguments.last().is_some_and(|given| given == password) => {
                    authenticated = true;
                    "+OK\r\n".to_owned()
                }
                "AUTH" => "-WRONGPASS invalid username-password pair\r\n".to_owned(),
                _ if !authenticated => "-NOAUTH Authentication required.\r\n".to_owned(),
                "SELECT" => {
                    database = key.parse().unwrap_or_default();
                    "+OK\r\n".to_owned()
                }
                "CLIENT" => "+OK\r\n".to_owned(),
                "GET" if store.sets.contains_key(&slot) => {
                    "-WRONGTYPE Operation against a key holding the wrong kind of value\r\n"
                        .to_owned()
                }
                "GET" => store
                    .texts
                    .get(&slot)
                    .map_or("$-1\r\n".to_owned(), |text| bulk(text)),
                "SET" => {
                    store.texts.insert(slot, arguments[2].clone());
                    "+OK\r\n".to_owned()
                }
                "SETNX" => {
                    let taken = store.texts.contains_key(&slot)
                        || store.sets.contains_key(&slot)
                        || store.hashes.contains_key(&slot)
                        || store.lists.contains_key(&slot)
                        || store.sorted.contains_key(&slot);
                    if !taken {
                        store.texts.insert(slot, arguments[2].clone());
                    }
                    format!(":{}\r\n", i32::from(!taken))
                }
                "MGET" => {
                    let keys = &arguments[1..];
                    keys.iter()
                        .fold(format!("*{}\r\n", keys.len()), |out, key| {
                            out + &store
                                .texts
                                .get(&(database, key.clone()))
                                .map_or("$-1\r\n".to_owned(), |text| bulk(text))
                        })
                }
                "INCRBY" => {
                    let delta: i64 = arguments[2].parse().unwrap_or_default();
                    let current = store
                        .texts
                        .get(&slot)
                        .map_or(Ok(0), |text| text.parse::<i64>());
                    match current.ok().and_then(|number| number.checked_add(delta)) {
                        Some(number) => {
                            store.texts.insert(slot, number.to_string());
                            format!(":{number}\r\n")
                        }
                        None => "-ERR value is not an integer or out of range\r\n".to_owned(),
                    }
                }
                "SISMEMBER" => {
                    let member = store
                        .sets
                        .get(&slot)
                        .is_some_and(|set| set.contains(&arguments[2]));
                    format!(":{}\r\n", i32::from(member))
                }
                "HINCRBY" => {
                    let delta: i64 = arguments[3].parse().unwrap_or_default();
                    let fields = store.hashes.entry(slot).or_default();
                    let current = fields
                        .get(&arguments[2])
                        .map_or(Ok(0), |text| text.parse::<i64>());
                    match current.ok().and_then(|number| number.checked_add(delta)) {
                        Some(number) => {
                            fields.insert(arguments[2].clone(), number.to_string());
                            format!(":{number}\r\n")
                        }
                        None => "-ERR hash value is not an integer\r\n".to_owned(),
                    }
                }
                "EXISTS" => {
                    let exists = store.texts.contains_key(&slot)
                        || store.sets.contains_key(&slot)
                        || store.hashes.contains_key(&slot)
                        || store.lists.contains_key(&slot)
                        || store.sorted.contains_key(&slot);
                    format!(":{}\r\n", i32::from(exists))
                }
                "DEL" => {
                    let removed = store.texts.remove(&slot).is_some()
                        | store.sets.remove(&slot).is_some()
                        | store.hashes.remove(&slot).is_some()
                        | store.lists.remove(&slot).is_some()
                        | store.sorted.remove(&slot).is_some();
                    format!(":{}\r\n", i32::from(removed))
                }
                "SCAN" => {
                    let pattern = &arguments[3];
                    let keys: Vec<_> = store
                        .texts
                        .keys()
                        .chain(store.sets.keys())
                        .chain(store.hashes.keys())
                        .chain(store.lists.keys())
                        .chain(store.sorted.keys())
                        .filter(|(index, name)| *index == database && glob_matches(pattern, name))
                        .map(|(_, name)| name.as_str())
                        .collect();
                    keys.iter().fold(
                        format!("*2\r\n{}*{}\r\n", bulk("0"), keys.len()),
                        |out, name| out + &bulk(name),
                    )
                }
                "HGET" => store
                    .hashes
                    .get(&slot)
                    .and_then(|fields| fields.get(&arguments[2]))
                    .map_or("$-1\r\n".to_owned(), |text| bulk(text)),
                "HSET" => {
                    let added = store
                        .hashes
                        .entry(slot)
                        .or_default()
                        .insert(arguments[2].clone(), arguments[3].clone())
                        .is_none();
                    format!(":{}\r\n", i32::from(added))
                }
                "HDEL" => {
                    let removed = store
                        .hashes
                        .get_mut(&slot)
                        .is_some_and(|fields| fields.remove(&arguments[2]).is_some());
                    if store.hashes.get(&slot).is_some_and(BTreeMap::is_empty) {
                        store.hashes.remove(&slot);
                    }
                    format!(":{}\r\n", i32::from(removed))
                }
                "HGETALL" => {
                    let fields: Vec<_> = store.hashes.get(&slot).into_iter().flatten().collect();
                    fields.iter().fold(
                        format!("*{}\r\n", fields.len() * 2),
                        |out, (field, value)| out + &bulk(field) + &bulk(value),
                    )
                }
                "LPUSH" | "RPUSH" => {
                    let items = store.lists.entry(slot).or_default();
                    if command == "LPUSH" {
                        items.insert(0, arguments[2].clone());
                    } else {
                        items.push(arguments[2].clone());
                    }
                    format!(":{}\r\n", items.len())
                }
                "LLEN" => format!(":{}\r\n", store.lists.get(&slot).map_or(0, Vec::len)),
                "LRANGE" => {
                    let (start, stop) = (parse_index(&arguments[2]), parse_index(&arguments[3]));
                    let items = store.lists.get(&slot).map_or(&[][..], Vec::as_slice);
                    let items = &items[list_window(items.len(), start, stop)];
                    items
                        .iter()
                        .fold(format!("*{}\r\n", items.len()), |out, item| {
                            out + &bulk(item)
                        })
                }
                "LINDEX" => {
                    let index = parse_index(&arguments[2]);
                    let items = store.lists.get(&slot).map_or(&[][..], Vec::as_slice);
                    let window = list_window(items.len(), index, index);
                    items[window]
                        .first()
                        .map_or("$-1\r\n".to_owned(), |item| bulk(item))
                }
                "LTRIM" => {
                    let (start, stop) = (parse_index(&arguments[2]), parse_index(&arguments[3]));
                    if let Some(items) = store.lists.get_mut(&slot) {
                        let window = list_window(items.len(), start, stop);
                        *items = items[window].to_vec();
                        if items.is_empty() {
                            store.lists.remove(&slot);
                        }
                    }
                    "+OK\r\n".to_owned()
                }
                "ZADD" => {
                    let score: f64 = arguments[2].parse().unwrap_or_default();
                    let members = store.sorted.entry(slot).or_default();
                    let known = members.len();
                    members.retain(|(name, _)| name != &arguments[3]);
                    let added = members.len() == known;
                    members.push((arguments[3].clone(), score));
                    members.sort_by(|(name, first), (other, second)| {
                        first.total_cmp(second).then_with(|| name.cmp(other))
                    });
                    format!(":{}\r\n", i32::from(added))
                }
                "ZREM" => {
                    let removed = store.sorted.get_mut(&slot).is_some_and(|members| {
                        let before = members.len();
                        members.retain(|(name, _)| name != &arguments[2]);
                        members.len() < before
                    });
                    if store.sorted.get(&slot).is_some_and(Vec::is_empty) {
                        store.sorted.remove(&slot);
                    }
                    format!(":{}\r\n", i32::from(removed))
                }
                "ZINCRBY" => {
                    let delta: f64 = arguments[2].parse().unwrap_or_default();
                    let members = store.sorted.entry(slot).or_default();
                    let current = members
                        .iter()
                        .find(|(name, _)| name == &arguments[3])
                        .map_or(0.0, |(_, score)| *score);
                    let score = current + delta;
                    members.retain(|(name, _)| name != &arguments[3]);
                    members.push((arguments[3].clone(), score));
                    members.sort_by(|(name, first), (other, second)| {
                        first.total_cmp(second).then_with(|| name.cmp(other))
                    });
                    bulk(&score.to_string())
                }
                "ZSCORE" => store
                    .sorted
                    .get(&slot)
                    .and_then(|members| members.iter().find(|(name, _)| name == &arguments[2]))
                    .map_or("$-1\r\n".to_owned(), |(_, score)| bulk(&score.to_string())),
                "ZRANGE" | "ZREVRANGE" => {
                    let (start, stop) = (parse_index(&arguments[2]), parse_index(&arguments[3]));
                    let mut members = store.sorted.get(&slot).cloned().unwrap_or_default();
                    if command == "ZREVRANGE" {
                        members.reverse();
                    }
                    let members = &members[list_window(members.len(), start, stop)];
                    members.iter().fold(
                        format!("*{}\r\n", members.len() * 2),
                        |out, (member, score)| out + &bulk(member) + &bulk(&score.to_string()),
                    )
                }
                "ZREMRANGEBYSCORE" => {
                    let bound = |text: &str| match text {
                        "+inf" => f64::INFINITY,
                        "-inf" => f64::NEG_INFINITY,
                        number => number.parse().unwrap_or_default(),
                    };
                    let (min, max) = (bound(&arguments[2]), bound(&arguments[3]));
                    let removed = store.sorted.get_mut(&slot).map_or(0, |members| {
                        let before = members.len();
                        members.retain(|(_, score)| !(min..=max).contains(score));
                        before - members.len()
                    });
                    if store.sorted.get(&slot).is_some_and(Vec::is_empty) {
                        store.sorted.remove(&slot);
                    }
                    format!(":{removed}\r\n")
                }
                "ZCARD" => format!(":{}\r\n", store.sorted.get(&slot).map_or(0, Vec::len)),
                "ZRANGEBYSCORE" => {
                    let bound = |text: &str| match text {
                        "+inf" => f64::INFINITY,
                        "-inf" => f64::NEG_INFINITY,
                        number => number.parse().unwrap_or_default(),
                    };
                    let (min, max) = (bound(&arguments[2]), bound(&arguments[3]));
                    let members: Vec<_> = store
                        .sorted
                        .get(&slot)
                        .into_iter()
                        .flatten()
                        .filter(|(_, score)| (min..=max).contains(score))
                        .collect();
                    members.iter().fold(
                        format!("*{}\r\n", members.len() * 2),
                        |out, (member, score)| out + &bulk(member) + &bulk(&score.to_string()),
                    )
                }
                "SADD" => {
                    let added = store
                        .sets
                        .entry(slot)
                        .or_default()
                        .insert(arguments[2].clone());
                    format!(":{}\r\n", i32::from(added))
                }
                "SREM" => {
                    let removed = store
                        .sets
                        .get_mut(&slot)
                        .is_some_and(|set| set.remove(&arguments[2]));
                    format!(":{}\r\n", i32::from(removed))
                }
                "SMEMBERS" => {
                    let members: Vec<_> = store.sets.get(&slot).into_iter().flatten().collect();
                    members
                        .iter()
                        .fold(format!("*{}\r\n", members.len()), |out, member| {
                            out + &bulk(member)
                        })
                }
                _ => "-ERR unknown command\r\n".to_owned(),
            };
            drop(store);
            if writer.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod redis_database_tests {
    use core::time::Duration;
    use std::net::TcpListener;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use serial_test::serial;

    use super::fake_redis::FakeRedis;
    use super::{RedisDatabase, Settings};
    use crate::domain::cvar::memory::MemoryCvars;
    use crate::domain::database::{Database, DatabaseError};

    const SHORT: Duration = Duration::from_millis(300);

    fn settings(address: &str, database: i64, password: &str) -> Settings {
        Settings {
            address: address.to_owned(),
            database,
            unix_socket: false,
            password: password.to_owned(),
        }
    }

    fn database_of(settings: Settings) -> RedisDatabase {
        RedisDatabase::connecting_with(Box::new(move || settings.connect(SHORT)))
    }

    fn cvars(redis: &[(&str, &str)]) -> MemoryCvars {
        redis.iter().fold(
            MemoryCvars::default()
                .with("qlx_database", "Redis")
                .with("qlx_redisAddress", "127.0.0.1")
                .with("qlx_redisDatabase", "0")
                .with("qlx_redisUnixSocket", "0")
                .with("qlx_redisPassword", ""),
            |store, (name, value)| store.with(name, value),
        )
    }

    #[test]
    fn the_settings_are_the_cvars_of_the_python_plugins() {
        let store = cvars(&[
            ("qlx_redisAddress", "db.invalid:6400"),
            ("qlx_redisDatabase", "3"),
            ("qlx_redisPassword", "secret"),
        ]);

        assert_eq!(
            Settings::from_cvars(&store),
            Some(settings("db.invalid:6400", 3, "secret"))
        );
    }

    #[rstest]
    #[case(&[("qlx_database", "Mongo")])]
    #[case(&[("qlx_redisDatabase", "main")])]
    fn settings_that_do_not_fit_are_none(#[case] changes: &[(&str, &str)]) {
        assert_eq!(Settings::from_cvars(&cvars(changes)), None);
    }

    #[test]
    fn cvars_that_are_missing_are_none() {
        assert_eq!(Settings::from_cvars(&MemoryCvars::default()), None);
    }

    #[test]
    fn the_name_of_the_database_may_have_any_case() {
        assert!(Settings::from_cvars(&cvars(&[("qlx_database", "REDIS")])).is_some());
    }

    #[rstest]
    #[case("127.0.0.1", Some("127.0.0.1:6379"))]
    #[case("db.invalid:", Some("db.invalid:6379"))]
    #[case("db.invalid:6400", Some("db.invalid:6400"))]
    #[case("db.invalid:port", None)]
    fn the_port_is_the_default_where_the_address_has_none(
        #[case] address: &str,
        #[case] expected: Option<&str>,
    ) {
        let found = settings(address, 0, "")
            .address()
            .map(|addr| addr.to_string());

        assert_eq!(found.as_deref(), expected);
    }

    #[test]
    fn a_unix_socket_is_reached_by_its_path() {
        let socket = Settings {
            unix_socket: true,
            ..settings("/run/redis/redis.sock", 0, "")
        };
        let flagged = Settings::from_cvars(&cvars(&[("qlx_redisUnixSocket", "1")]));

        assert_eq!(
            socket.address().map(|addr| addr.to_string()).as_deref(),
            Some("/run/redis/redis.sock")
        );
        assert!(flagged.is_some_and(|settings| settings.unix_socket));
    }

    fn sorted(mut texts: Vec<String>) -> Vec<String> {
        texts.sort();
        texts
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn texts_and_sets_are_stored_in_the_selected_database() {
        let fake = FakeRedis::start("");
        let database = database_of(settings(&fake.address(), 2, ""));

        check_texts_and_sets(&database);

        assert_eq!(fake.text(2, "a"), Some("one".to_owned()));
        assert_eq!(fake.text(0, "a"), None);
        assert_eq!(fake.connections(), 1);
        assert!(format!("{database:?}").contains("connected: true"));
    }

    fn check_texts_and_sets(database: &RedisDatabase) {
        assert_eq!(database.get("a"), Ok(None));
        assert_eq!(database.set("a", "one"), Ok(()));
        assert_eq!(database.get("a"), Ok(Some("one".to_owned())));
        assert_eq!(database.set_add("s", "x"), Ok(true));
        assert_eq!(database.set_add("s", "x"), Ok(false));
        assert_eq!(database.set_add("s", "y"), Ok(true));
        assert_eq!(
            sorted(database.set_members("s").expect("a set that is there")),
            ["x", "y"]
        );
        assert_eq!(database.set_remove("s", "x"), Ok(true));
        assert_eq!(database.set_remove("s", "x"), Ok(false));
        assert_eq!(database.set("gone", "x"), Ok(()));
        assert_eq!(database.delete("gone"), Ok(true));
        assert_eq!(database.delete("gone"), Ok(false));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn hashes_sorted_sets_and_keys_are_stored_in_the_selected_database() {
        let fake = FakeRedis::start("");

        check_hashes_sorted_sets_and_keys(&database_of(settings(&fake.address(), 1, "")));
    }

    fn check_hashes_sorted_sets_and_keys(database: &RedisDatabase) {
        assert_eq!(database.hash_get("h", "a"), Ok(None));
        assert_eq!(database.hash_set("h", "a", "1"), Ok(true));
        assert_eq!(database.hash_set("h", "a", "2"), Ok(false));
        assert_eq!(database.hash_set("h", "b", "3"), Ok(true));
        assert_eq!(database.hash_get("h", "a"), Ok(Some("2".to_owned())));
        assert_eq!(
            database.hash_all("h"),
            Ok(vec![
                ("a".to_owned(), "2".to_owned()),
                ("b".to_owned(), "3".to_owned())
            ])
        );
        assert_eq!(database.hash_delete("h", "a"), Ok(true));
        assert_eq!(database.hash_delete("h", "a"), Ok(false));

        assert_eq!(database.sorted_add("z", "late", 30.5), Ok(true));
        assert_eq!(database.sorted_add("z", "early", 10.0), Ok(true));
        assert_eq!(database.sorted_add("z", "early", 12.0), Ok(false));
        assert_eq!(database.sorted_len("z"), Ok(2));
        assert_eq!(
            database.sorted_range_by_score("z", f64::NEG_INFINITY, f64::INFINITY),
            Ok(vec![("early".to_owned(), 12.0), ("late".to_owned(), 30.5)])
        );
        assert_eq!(
            database.sorted_range_by_score("z", 20.0, f64::INFINITY),
            Ok(vec![("late".to_owned(), 30.5)])
        );
        assert_eq!(database.sorted_remove("z", "early"), Ok(true));
        assert_eq!(database.sorted_remove("z", "early"), Ok(false));

        assert_eq!(database.set("t", "x"), Ok(()));
        assert_eq!(database.exists("t"), Ok(true));
        assert_eq!(database.exists("h"), Ok(true));
        assert_eq!(database.exists("none"), Ok(false));
        assert_eq!(
            sorted(database.keys("?").expect("keys of a server that answers")),
            ["h", "t", "z"]
        );
        assert_eq!(database.keys("t*"), Ok(vec!["t".to_owned()]));
        assert_eq!(database.keys("none*"), Ok(vec![]));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn a_sorted_set_is_ranked_scored_and_cleared_by_scores() {
        let fake = FakeRedis::start("");

        check_a_sorted_set_is_ranked_scored_and_cleared_by_scores(&database_of(settings(
            &fake.address(),
            0,
            "",
        )));
    }

    fn check_a_sorted_set_is_ranked_scored_and_cleared_by_scores(database: &RedisDatabase) {
        assert_eq!(database.sorted_add("z", "low", 1.5), Ok(true));
        assert_eq!(database.sorted_add("z", "high", 9.0), Ok(true));
        assert_eq!(database.sorted_increment("z", "low", 0.25), Ok(1.75));
        assert_eq!(database.sorted_increment("z", "new", 4.0), Ok(4.0));
        assert_eq!(
            database.sorted_range("z", 0, 1),
            Ok(vec![("low".to_owned(), 1.75), ("new".to_owned(), 4.0)])
        );
        assert_eq!(
            database.sorted_range_reversed("z", 0, 0),
            Ok(vec![("high".to_owned(), 9.0)])
        );
        assert_eq!(
            database.sorted_range("z", -1, -1),
            Ok(vec![("high".to_owned(), 9.0)])
        );
        assert_eq!(database.sorted_score("z", "new"), Ok(Some(4.0)));
        assert_eq!(database.sorted_score("z", "none"), Ok(None));
        assert_eq!(
            database.sorted_remove_range_by_score("z", f64::NEG_INFINITY, 4.0),
            Ok(2)
        );
        assert_eq!(database.sorted_len("z"), Ok(1));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn numbers_are_counted_and_several_texts_are_read_in_one_call() {
        let fake = FakeRedis::start("");

        check_numbers_and_several_texts(&database_of(settings(&fake.address(), 0, "")));
    }

    fn check_numbers_and_several_texts(database: &RedisDatabase) {
        assert_eq!(database.increment("n", 5), Ok(5));
        assert_eq!(database.increment("n", -7), Ok(-2));
        assert_eq!(database.set("word", "x"), Ok(()));
        assert_eq!(database.increment("word", 1), Err(DatabaseError::Failed));
        assert_eq!(database.set_if_absent("n", "other"), Ok(false));
        assert_eq!(database.set_if_absent("fresh", "first"), Ok(true));
        assert_eq!(
            database.get_many(&["word", "none", "fresh", "n"]),
            Ok(vec![
                Some("x".to_owned()),
                None,
                Some("first".to_owned()),
                Some("-2".to_owned())
            ])
        );
        assert_eq!(database.get_many(&[]), Ok(vec![]));
        assert_eq!(database.set_add("s", "x"), Ok(true));
        assert_eq!(database.set_contains("s", "x"), Ok(true));
        assert_eq!(database.set_contains("s", "y"), Ok(false));
        assert_eq!(database.hash_increment("h", "kills", 2), Ok(2));
        assert_eq!(database.hash_increment("h", "kills", 3), Ok(5));
        assert_eq!(database.hash_set("h", "name", "bob"), Ok(true));
        assert_eq!(
            database.hash_increment("h", "name", 1),
            Err(DatabaseError::Failed)
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn lists_are_pushed_read_and_trimmed_in_the_selected_database() {
        let fake = FakeRedis::start("");

        check_lists(&database_of(settings(&fake.address(), 0, "")));
    }

    fn check_lists(database: &RedisDatabase) {
        assert_eq!(database.list_len("l"), Ok(0));
        assert_eq!(database.list_push_back("l", "b"), Ok(1));
        assert_eq!(database.list_push_front("l", "a"), Ok(2));
        assert_eq!(database.list_push_back("l", "c"), Ok(3));
        assert_eq!(
            database.list_range("l", 0, -1),
            Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
        assert_eq!(
            database.list_range("l", -2, -1),
            Ok(vec!["b".to_owned(), "c".to_owned()])
        );
        assert_eq!(
            database.list_range_many(&["l", "none", "l"], 0, 0),
            Ok(vec![vec!["a".to_owned()], vec![], vec!["a".to_owned()]])
        );
        assert_eq!(database.list_range_many(&[], 0, -1), Ok(vec![]));
        assert_eq!(database.list_get("l", 0), Ok(Some("a".to_owned())));
        assert_eq!(database.list_get("l", -1), Ok(Some("c".to_owned())));
        assert_eq!(database.list_get("l", 5), Ok(None));
        assert_eq!(database.list_trim("l", 1, 1), Ok(()));
        assert_eq!(database.list_range("l", 0, -1), Ok(vec!["b".to_owned()]));
        assert_eq!(database.exists("l"), Ok(true));
        assert_eq!(database.keys("l"), Ok(vec!["l".to_owned()]));
        assert_eq!(database.delete("l"), Ok(true));
        assert_eq!(database.list_len("l"), Ok(0));
    }

    fn empty(database: &dyn Database) {
        for key in database.keys("*").expect("keys of a server that answers") {
            assert_eq!(database.delete(&key), Ok(true));
        }
    }

    #[test]
    #[ignore = "needs a Redis or Valkey for tests at QLX_TEST_REDIS and empties its database 15"]
    fn a_real_server_answers_like_the_fake_one() {
        let address = std::env::var("QLX_TEST_REDIS")
            .expect("QLX_TEST_REDIS names the server that this test may use");
        let database = database_of(settings(&address, 15, ""));
        let checks: [fn(&RedisDatabase); 5] = [
            check_texts_and_sets,
            check_hashes_sorted_sets_and_keys,
            check_a_sorted_set_is_ranked_scored_and_cleared_by_scores,
            check_numbers_and_several_texts,
            check_lists,
        ];

        for check in checks {
            empty(&database);
            check(&database);
        }
        empty(&database);
    }

    #[test]
    #[serial]
    #[ignore = "needs a Redis or Valkey for tests at QLX_TEST_REDIS and empties its database 15"]
    fn the_rust_plugins_keep_their_data_in_a_real_server_as_the_python_plugins_do() {
        use alloc::sync::Arc;

        use parking_lot::Mutex;
        use shinqlx_plugin_api::{NameSearches, permissions, timed};

        use crate::composition;
        use crate::rust_plugins::PluginHost;

        type Names = Vec<(u64, String)>;

        const STEAM_ID: u64 = 76_561_198_000_000_001;
        const SILENCES: &str = "minqlx:players:7:silences";

        let address = std::env::var("QLX_TEST_REDIS")
            .expect("QLX_TEST_REDIS names the server that this test may use");
        let connected = database_of(settings(&address, 15, ""));
        empty(&connected);
        let _reset = composition::replace_database(connected);
        let raw = composition::database();
        let host = PluginHost;

        permissions::set_level(&host, STEAM_ID, 3).expect("the level is stored");
        assert_eq!(
            raw.get("minqlx:players:76561198000000001:permission"),
            Ok(Some("3".to_owned()))
        );
        assert_eq!(permissions::level_of(&host, STEAM_ID), Ok(3));

        let first = timed::store_entry(&host, SILENCES, 9, 3_600.0, "spam")
            .expect("the first entry is stored");
        let second = timed::store_entry(&host, SILENCES, 9, 60.0, "caps")
            .expect("the second entry is stored");
        assert_eq!(raw.sorted_score(SILENCES, "0"), Ok(Some(first.score)));
        assert_eq!(raw.sorted_score(SILENCES, "1"), Ok(Some(second.score)));
        let mut details = raw
            .hash_all("minqlx:players:7:silences:0")
            .expect("the details are stored");
        details.sort();
        let fields: Vec<&str> = details.iter().map(|(field, _)| field.as_str()).collect();
        assert_eq!(fields, ["expires", "issued", "issued_by", "reason"]);
        assert_eq!(details[0].1, first.expires);
        assert_eq!(details[2].1, "9");
        assert_eq!(details[3].1, "spam");
        let active = timed::active_entries(&host, SILENCES).expect("the entries are read");
        assert_eq!(
            active,
            [
                ("1".to_owned(), second.score),
                ("0".to_owned(), first.score)
            ]
        );
        let latest = timed::latest_entry(&host, SILENCES)
            .expect("the latest entry is read")
            .expect("there is a latest entry");
        assert_eq!(latest.reason, "spam");
        timed::revoke_entries(&host, SILENCES, &active).expect("the entries are revoked");
        assert_eq!(timed::active_entries(&host, SILENCES), Ok(vec![]));

        assert_eq!(raw.set_add("minqlx:players", "10"), Ok(true));
        assert_eq!(raw.set_add("minqlx:players", "20"), Ok(true));
        assert_eq!(raw.list_push_back("minqlx:players:10", "Zed^7"), Ok(1));
        assert_eq!(raw.list_push_back("minqlx:players:10", "^2Old Adam"), Ok(2));
        assert_eq!(raw.list_push_back("minqlx:players:20", "ADA"), Ok(1));
        let found: Arc<Mutex<Option<Names>>> = Arc::default();
        let sink = Arc::clone(&found);
        let searches = NameSearches::default();
        searches
            .find("^3ada", move |_, result| {
                let names = result.expect("the names are read");
                *sink.lock() = Some(names.into_iter().map(|c| (c.steam_id, c.name)).collect());
            })
            .expect("the search starts");
        for _ in 0..50 {
            searches.frame(&host);
        }
        assert_eq!(
            found.lock().take(),
            Some(vec![
                (20, "ADA".to_owned()),
                (10, "^2Old Adam^7, last known as Zed".to_owned()),
            ])
        );

        empty(raw.as_ref());
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn the_password_is_sent_and_a_wrong_one_is_refused() {
        let fake = FakeRedis::start("secret");

        let right = database_of(settings(&fake.address(), 0, "secret"));
        let wrong = database_of(settings(&fake.address(), 0, "guess"));

        assert_eq!(right.set("a", "1"), Ok(()));
        assert_eq!(wrong.get("a"), Err(DatabaseError::Unavailable));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn a_connection_that_was_lost_is_made_again_once() {
        let fake = FakeRedis::start("");
        let database = database_of(settings(&fake.address(), 0, ""));
        assert_eq!(database.set("a", "1"), Ok(()));

        fake.hang_up_once();

        assert_eq!(database.get("a"), Ok(Some("1".to_owned())));
        assert_eq!(fake.connections(), 2);
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn a_connection_that_is_lost_again_is_unavailable() {
        let fake = FakeRedis::start("");
        let database = database_of(settings(&fake.address(), 0, ""));
        assert_eq!(database.set("a", "1"), Ok(()));

        fake.hang_up_once();
        fake.hang_up_once();

        assert_eq!(database.get("a"), Err(DatabaseError::Unavailable));
        assert_eq!(database.get("a"), Ok(Some("1".to_owned())));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn a_command_that_the_database_refuses_fails_and_keeps_the_connection() {
        let fake = FakeRedis::start("");
        let database = database_of(settings(&fake.address(), 0, ""));
        assert_eq!(database.set_add("s", "x"), Ok(true));

        assert_eq!(database.get("s"), Err(DatabaseError::Failed));
        assert_eq!(database.set_members("s"), Ok(vec!["x".to_owned()]));
        assert_eq!(fake.connections(), 1);
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn nobody_listening_means_unavailable() {
        let address = TcpListener::bind("127.0.0.1:0")
            .expect("a loopback port should be free")
            .local_addr()
            .expect("the listener has an address")
            .to_string();
        let database = database_of(settings(&address, 0, ""));

        assert_eq!(database.get("a"), Err(DatabaseError::Unavailable));
        assert_eq!(database.set("a", "1"), Err(DatabaseError::Unavailable));
        assert!(format!("{database:?}").contains("connected: false"));
    }

    #[test]
    #[cfg_attr(miri, ignore = "opens sockets, which Miri does not support")]
    fn a_database_that_does_not_answer_is_given_up_after_the_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port should be free");
        let address = listener.local_addr().expect("the listener has an address");
        let database = database_of(settings(&address.to_string(), 0, "secret"));

        let started = std::time::Instant::now();
        let answer = database.get("a");

        assert_eq!(answer, Err(DatabaseError::Unavailable));
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(listener);
    }

    #[test]
    fn without_usable_cvars_there_is_no_connection() {
        let database = RedisDatabase::connecting_with(Box::new(|| Err(DatabaseError::Unavailable)));

        assert_eq!(database.get("a"), Err(DatabaseError::Unavailable));
    }
}
