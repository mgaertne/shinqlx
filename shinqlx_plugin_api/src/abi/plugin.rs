//! The side of the library: it turns a [`Plugin`] into a [`PluginTable`] and the table of the server
//! into a [`Host`].

use alloc::sync::Arc;
use core::any::Any;
use core::ffi::c_void;
use core::panic::AssertUnwindSafe;
use core::slice;
use std::panic;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    ABI_VERSION, ANY_TEAM, BLOCK, COMMAND_NO_NAME, COMMAND_REGISTERED, CallRecord, ChangeCode,
    ChatRecord, ConnectRecord, DATABASE, DamageRecord, DeathRecord, DisconnectRecord, EventRecord,
    GameSink, HandlerRecord, HostTable, INVALID_ARGUMENT, NONE, NOTHING_TO_CHANGE, PANICKED, PASS,
    PlayerSink, PlayerStateSink, PluginTable, REPLACE, SpecRecord, Text, TextSink, UNAVAILABLE,
    VERSION_MISMATCH, cause_from_code, change_code, channel_code, channel_from_code,
    death_kind_from_code, event, join_ids, kind_from_code, level, outcome_code, priority_code,
    scope_from_code, split_ids, start_from_code, team_from_code, world,
};
use crate::codec::decode_names;
use crate::command::{
    Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandSpec, ReplyId,
};
use crate::database::{Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};
use crate::demos::{DemoStatus, RecordedDemo, decode_demo, decode_demos, decode_status};
use crate::entities::{
    EntityChange, EntityInfo, change_code as entity_change_code, check_spawn, decode_entities,
    encode_keys,
};
use crate::events::{
    ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
    CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent, ItemEvent,
    KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent, RconEvent,
    RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent, TeamSwitchAttemptEvent,
    TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict, VoteCalledEvent, VoteEndedEvent,
    VoteEvent, VoteStartedEvent, WeaponFiredEvent,
};
use crate::host::{Host, HostError};
use crate::logging::LogLevel;
use crate::maps::{MapEntry, decode_maps};
use crate::plugin::{
    ChatEvent, ChatVerdict, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent, DisconnectEvent,
    NewGameEvent, Plugin,
};
use crate::plugins::{self, PluginError};
use crate::types::{
    ClientId, CvarFlags, GameInfo, PlayerChange, PlayerInfo, PlayerState, TeamChoice, VoteCount,
};

/// The server as a library sees it, a [`Host`] that calls the table of the server.
#[derive(Debug, Clone, Copy)]
pub struct RemoteHost {
    table: &'static HostTable,
}

impl RemoteHost {
    /// The host behind the table, which has to live as long as the process.
    #[must_use]
    pub fn new(table: &'static HostTable) -> Self {
        Self { table }
    }

    fn log_line(self, level: i32, text: &str) {
        (self.table.log)(self.table.context, level, Text::new(text));
    }

    fn change_plugin(&self, action: u32, plugin: &str) -> Result<(), PluginError> {
        let mut message = String::new();
        match (self.table.change_plugin)(
            self.table.context,
            action,
            Text::new(plugin),
            TextSink::appending_to(&mut message),
        ) {
            0 => Ok(()),
            _ => Err(PluginError::new(message)),
        }
    }
}

fn done(code: i32) -> Result<(), HostError> {
    if code == 0 {
        Ok(())
    } else {
        Err(HostError::EngineUnavailable)
    }
}

/// `0` for a yes, [`NONE`] for a no.
fn created(code: i32) -> Result<bool, HostError> {
    match code {
        0 => Ok(true),
        NONE => Ok(false),
        _ => Err(HostError::EngineUnavailable),
    }
}

fn about_database(code: i32) -> HostError {
    if code == DATABASE {
        HostError::Database
    } else {
        HostError::EngineUnavailable
    }
}

/// `0` is a yes, [`NONE`] a no.
fn database_answer(code: i32) -> Result<bool, HostError> {
    match code {
        0 => Ok(true),
        NONE => Ok(false),
        _ => Err(about_database(code)),
    }
}

fn about_entity(code: i32) -> Result<(), HostError> {
    match code {
        NONE => Err(HostError::NoSuchEntity),
        INVALID_ARGUMENT => Err(HostError::InvalidArgument),
        _ => done(code),
    }
}

fn about_player(code: i32) -> Result<(), HostError> {
    match code {
        NONE => Err(HostError::NoSuchPlayer),
        NOTHING_TO_CHANGE => Err(HostError::NothingToChange),
        _ => done(code),
    }
}

impl Keyspace for RemoteHost {
    fn exists(&self, key: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_exists)(self.table.context, Text::new(key)))
    }

    fn del(&self, key: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_delete)(self.table.context, Text::new(key)))
    }

    fn keys(&self, pattern: &str) -> Result<Vec<String>, HostError> {
        let mut keys = Vec::new();
        match (self.table.db_keys)(
            self.table.context,
            Text::new(pattern),
            TextSink::collecting_in(&mut keys),
        ) {
            0 => Ok(keys),
            code => Err(about_database(code)),
        }
    }

    fn key_type(&self, key: &str) -> Result<KeyType, HostError> {
        let mut name = String::new();
        match (self.table.db_type)(
            self.table.context,
            Text::new(key),
            TextSink::appending_to(&mut name),
        ) {
            0 => Ok(KeyType::from_name(&name)),
            code => Err(about_database(code)),
        }
    }
}

impl Strings for RemoteHost {
    fn get(&self, key: &str) -> Result<Option<String>, HostError> {
        let mut value = String::new();
        let code = (self.table.db_get)(
            self.table.context,
            Text::new(key),
            TextSink::appending_to(&mut value),
        );
        match code {
            0 => Ok(Some(value)),
            NONE => Ok(None),
            _ => Err(about_database(code)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), HostError> {
        match (self.table.db_set)(self.table.context, Text::new(key), Text::new(value)) {
            0 => Ok(()),
            code => Err(about_database(code)),
        }
    }

    fn set_nx(&self, key: &str, value: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_set_nx)(
            self.table.context,
            Text::new(key),
            Text::new(value),
        ))
    }

    fn mget(&self, keys: &[&str]) -> Result<Vec<Option<String>>, HostError> {
        let texts: Vec<Text> = keys.iter().map(|key| Text::new(key)).collect();
        let mut answers = Vec::with_capacity(keys.len() * 2);
        match (self.table.db_mget)(
            self.table.context,
            texts.as_ptr(),
            texts.len(),
            TextSink::collecting_in(&mut answers),
        ) {
            0 => Ok(answers
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[present, text]| (present == "1").then(|| text.clone()))
                .collect()),
            code => Err(about_database(code)),
        }
    }

    fn incr_by(&self, key: &str, delta: i64) -> Result<i64, HostError> {
        let mut number = 0_i64;
        match (self.table.db_incr_by)(self.table.context, Text::new(key), delta, &raw mut number) {
            0 => Ok(number),
            code => Err(about_database(code)),
        }
    }
}

impl Sets for RemoteHost {
    fn sismember(&self, key: &str, member: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_sismember)(
            self.table.context,
            Text::new(key),
            Text::new(member),
        ))
    }

    fn sadd(&self, key: &str, member: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_sadd)(
            self.table.context,
            Text::new(key),
            Text::new(member),
        ))
    }

    fn srem(&self, key: &str, member: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_srem)(
            self.table.context,
            Text::new(key),
            Text::new(member),
        ))
    }

    fn smembers(&self, key: &str) -> Result<Vec<String>, HostError> {
        let mut members = Vec::new();
        match (self.table.db_smembers)(
            self.table.context,
            Text::new(key),
            TextSink::collecting_in(&mut members),
        ) {
            0 => Ok(members),
            code => Err(about_database(code)),
        }
    }
}

impl Hashes for RemoteHost {
    fn hget(&self, key: &str, field: &str) -> Result<Option<String>, HostError> {
        let mut value = String::new();
        let code = (self.table.db_hget)(
            self.table.context,
            Text::new(key),
            Text::new(field),
            TextSink::appending_to(&mut value),
        );
        match code {
            0 => Ok(Some(value)),
            NONE => Ok(None),
            _ => Err(about_database(code)),
        }
    }

    fn hset(&self, key: &str, field: &str, value: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_hset)(
            self.table.context,
            Text::new(key),
            Text::new(field),
            Text::new(value),
        ))
    }

    fn hdel(&self, key: &str, field: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_hdel)(
            self.table.context,
            Text::new(key),
            Text::new(field),
        ))
    }

    fn hincr_by(&self, key: &str, field: &str, delta: i64) -> Result<i64, HostError> {
        let mut number = 0_i64;
        match (self.table.db_hincr_by)(
            self.table.context,
            Text::new(key),
            Text::new(field),
            delta,
            &raw mut number,
        ) {
            0 => Ok(number),
            code => Err(about_database(code)),
        }
    }

    fn hgetall(&self, key: &str) -> Result<Vec<(String, String)>, HostError> {
        let mut texts = Vec::new();
        match (self.table.db_hgetall)(
            self.table.context,
            Text::new(key),
            TextSink::collecting_in(&mut texts),
        ) {
            0 => Ok(texts
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[field, value]| (field.clone(), value.clone()))
                .collect()),
            code => Err(about_database(code)),
        }
    }
}

impl RemoteHost {
    fn ranked(
        &self,
        key: &str,
        start: i64,
        stop: i64,
        reverse: i32,
    ) -> Result<Vec<(String, f64)>, HostError> {
        let mut texts = Vec::new();
        match (self.table.db_zrange)(
            self.table.context,
            Text::new(key),
            start,
            stop,
            reverse,
            TextSink::collecting_in(&mut texts),
        ) {
            0 => texts
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[member, score]| {
                    score
                        .parse()
                        .map(|score| (member.clone(), score))
                        .map_err(|_| HostError::Database)
                })
                .collect(),
            code => Err(about_database(code)),
        }
    }
}

impl Lists for RemoteHost {
    fn lpush(&self, key: &str, value: &str) -> Result<usize, HostError> {
        let mut length = 0_u64;
        match (self.table.db_lpush)(
            self.table.context,
            Text::new(key),
            Text::new(value),
            &raw mut length,
        ) {
            0 => Ok(usize::try_from(length).unwrap_or(usize::MAX)),
            code => Err(about_database(code)),
        }
    }

    fn rpush(&self, key: &str, value: &str) -> Result<usize, HostError> {
        let mut length = 0_u64;
        match (self.table.db_rpush)(
            self.table.context,
            Text::new(key),
            Text::new(value),
            &raw mut length,
        ) {
            0 => Ok(usize::try_from(length).unwrap_or(usize::MAX)),
            code => Err(about_database(code)),
        }
    }

    fn lrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<String>, HostError> {
        let mut items = Vec::new();
        match (self.table.db_lrange)(
            self.table.context,
            Text::new(key),
            start,
            stop,
            TextSink::collecting_in(&mut items),
        ) {
            0 => Ok(items),
            code => Err(about_database(code)),
        }
    }

    fn lrange_many(
        &self,
        keys: &[&str],
        start: i64,
        stop: i64,
    ) -> Result<Vec<Vec<String>>, HostError> {
        let texts: Vec<Text> = keys.iter().map(|key| Text::new(key)).collect();
        let mut answers = Vec::new();
        match (self.table.db_lrange_many)(
            self.table.context,
            texts.as_ptr(),
            texts.len(),
            start,
            stop,
            TextSink::collecting_in(&mut answers),
        ) {
            0 => {
                let mut answers = answers.into_iter();
                let mut lists = Vec::with_capacity(keys.len());
                while let Some(count) = answers.next() {
                    let count = count.parse::<usize>().map_err(|_| HostError::Database)?;
                    lists.push(answers.by_ref().take(count).collect());
                }
                Ok(lists)
            }
            code => Err(about_database(code)),
        }
    }

    fn lindex(&self, key: &str, index: i64) -> Result<Option<String>, HostError> {
        let mut item = String::new();
        let code = (self.table.db_lindex)(
            self.table.context,
            Text::new(key),
            index,
            TextSink::appending_to(&mut item),
        );
        match code {
            0 => Ok(Some(item)),
            NONE => Ok(None),
            _ => Err(about_database(code)),
        }
    }

    fn llen(&self, key: &str) -> Result<usize, HostError> {
        let mut length = 0_u64;
        match (self.table.db_llen)(self.table.context, Text::new(key), &raw mut length) {
            0 => Ok(usize::try_from(length).unwrap_or(usize::MAX)),
            code => Err(about_database(code)),
        }
    }

    fn ltrim(&self, key: &str, start: i64, stop: i64) -> Result<(), HostError> {
        match (self.table.db_ltrim)(self.table.context, Text::new(key), start, stop) {
            0 => Ok(()),
            code => Err(about_database(code)),
        }
    }
}

impl SortedSets for RemoteHost {
    fn zadd(&self, key: &str, member: &str, score: f64) -> Result<bool, HostError> {
        database_answer((self.table.db_zadd)(
            self.table.context,
            Text::new(key),
            Text::new(member),
            score,
        ))
    }

    fn zrem(&self, key: &str, member: &str) -> Result<bool, HostError> {
        database_answer((self.table.db_zrem)(
            self.table.context,
            Text::new(key),
            Text::new(member),
        ))
    }

    fn zrange_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<Vec<(String, f64)>, HostError> {
        let mut texts = Vec::new();
        match (self.table.db_zrange_by_score)(
            self.table.context,
            Text::new(key),
            min,
            max,
            TextSink::collecting_in(&mut texts),
        ) {
            0 => texts
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[member, score]| {
                    score
                        .parse()
                        .map(|score| (member.clone(), score))
                        .map_err(|_| HostError::Database)
                })
                .collect(),
            code => Err(about_database(code)),
        }
    }

    fn zincr_by(&self, key: &str, member: &str, delta: f64) -> Result<f64, HostError> {
        let mut score = 0.0_f64;
        match (self.table.db_zincr_by)(
            self.table.context,
            Text::new(key),
            Text::new(member),
            delta,
            &raw mut score,
        ) {
            0 => Ok(score),
            code => Err(about_database(code)),
        }
    }

    fn zrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<(String, f64)>, HostError> {
        self.ranked(key, start, stop, 0)
    }

    fn zrevrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<(String, f64)>, HostError> {
        self.ranked(key, start, stop, 1)
    }

    fn zscore(&self, key: &str, member: &str) -> Result<Option<f64>, HostError> {
        let mut score = 0.0_f64;
        match (self.table.db_zscore)(
            self.table.context,
            Text::new(key),
            Text::new(member),
            &raw mut score,
        ) {
            0 => Ok(Some(score)),
            NONE => Ok(None),
            code => Err(about_database(code)),
        }
    }

    fn zrem_range_by_score(&self, key: &str, min: f64, max: f64) -> Result<usize, HostError> {
        let mut removed = 0_u64;
        match (self.table.db_zrem_range_by_score)(
            self.table.context,
            Text::new(key),
            min,
            max,
            &raw mut removed,
        ) {
            0 => Ok(usize::try_from(removed).unwrap_or(usize::MAX)),
            code => Err(about_database(code)),
        }
    }

    fn zcard(&self, key: &str) -> Result<usize, HostError> {
        let mut count = 0_u64;
        match (self.table.db_zcard)(self.table.context, Text::new(key), &raw mut count) {
            0 => Ok(usize::try_from(count).unwrap_or(usize::MAX)),
            code => Err(about_database(code)),
        }
    }
}

impl Host for RemoteHost {
    fn cvar(&self, name: &str) -> Result<Option<String>, HostError> {
        let mut value = String::new();
        let code = (self.table.cvar)(
            self.table.context,
            Text::new(name),
            TextSink::appending_to(&mut value),
        );
        match code {
            0 => Ok(Some(value)),
            NONE => Ok(None),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn execute_with_output(&self, command: &str) -> Result<String, HostError> {
        let mut output = String::new();
        let code = (self.table.execute_with_output)(
            self.table.context,
            Text::new(command),
            TextSink::appending_to(&mut output),
        );
        match code {
            0 => Ok(output),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn demo_status(&self) -> DemoStatus {
        let mut text = String::new();
        (self.table.demo_status)(self.table.context, TextSink::appending_to(&mut text));
        decode_status(&text).unwrap_or_else(DemoStatus::unavailable)
    }

    fn recordings(&self) -> Result<Vec<RecordedDemo>, HostError> {
        let mut text = String::new();
        match (self.table.recordings)(self.table.context, TextSink::appending_to(&mut text)) {
            0 => Ok(decode_demos(&text)),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn load_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin(plugins::LOAD, plugin)
    }

    fn unload_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin(plugins::UNLOAD, plugin)
    }

    fn reload_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin(plugins::RELOAD, plugin)
    }

    fn load_preset_plugins(&self) -> Result<(), PluginError> {
        self.change_plugin(plugins::LOAD_PRESET, "")
    }

    fn loaded_plugins(&self) -> Vec<String> {
        let mut text = String::new();
        (self.table.loaded_plugins)(self.table.context, TextSink::appending_to(&mut text));
        decode_names(&text)
    }

    fn votable_maps(&self) -> Vec<MapEntry> {
        let mut text = String::new();
        (self.table.votable_maps)(self.table.context, TextSink::appending_to(&mut text));
        decode_maps(&text)
    }

    fn factory_ids(&self) -> Vec<String> {
        let mut text = String::new();
        (self.table.factory_ids)(self.table.context, TextSink::appending_to(&mut text));
        decode_names(&text)
    }

    fn request_demo(
        &self,
        requested_by: Option<u64>,
        reason: &str,
    ) -> Result<Option<RecordedDemo>, HostError> {
        let mut text = String::new();
        let code = (self.table.request_demo)(
            self.table.context,
            requested_by.unwrap_or(0),
            Text::new(reason),
            TextSink::appending_to(&mut text),
        );
        match code {
            0 => Ok(decode_demo(&text)),
            NONE => Ok(None),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn set_cvar(&self, name: &str, value: &str) -> Result<(), HostError> {
        done((self.table.set_cvar)(
            self.table.context,
            Text::new(name),
            Text::new(value),
        ))
    }

    fn create_cvar(&self, name: &str, value: &str, flags: CvarFlags) -> Result<bool, HostError> {
        created((self.table.create_cvar)(
            self.table.context,
            Text::new(name),
            Text::new(value),
            flags.bits(),
        ))
    }

    fn create_limited_cvar(
        &self,
        name: &str,
        value: &str,
        minimum: &str,
        maximum: &str,
        flags: CvarFlags,
    ) -> Result<bool, HostError> {
        created((self.table.create_limited_cvar)(
            self.table.context,
            Text::new(name),
            Text::new(value),
            Text::new(minimum),
            Text::new(maximum),
            flags.bits(),
        ))
    }

    fn execute(&self, command: &str) -> Result<(), HostError> {
        done((self.table.execute)(self.table.context, Text::new(command)))
    }

    fn print(&self, text: &str) -> Result<(), HostError> {
        done((self.table.print)(self.table.context, Text::new(text)))
    }

    fn log(&self, level: LogLevel, plugin: &str, message: &str) {
        let code = match level {
            LogLevel::Error => level::ERROR,
            LogLevel::Warn => level::WARN,
            LogLevel::Info => level::INFO,
            LogLevel::Debug => level::DEBUG,
        };
        Self::log_line(*self, code, &format!("{plugin}: {message}"));
    }

    fn broadcast(&self, command: &str) -> Result<(), HostError> {
        done((self.table.broadcast)(
            self.table.context,
            Text::new(command),
        ))
    }

    fn say(&self, message: &str) -> Result<(), HostError> {
        done((self.table.say)(self.table.context, Text::new(message)))
    }

    fn kick(&self, client_id: ClientId, reason: &str) -> Result<(), HostError> {
        about_player((self.table.kick)(
            self.table.context,
            client_id.get(),
            Text::new(reason),
        ))
    }

    fn client_command(&self, client_id: ClientId, command: &str) -> Result<(), HostError> {
        about_player((self.table.client_command)(
            self.table.context,
            client_id.get(),
            Text::new(command),
        ))
    }

    fn unix_time(&self) -> f64 {
        let mut time = 0.0;
        match (self.table.unix_time)(self.table.context, &raw mut time) {
            0 => time,
            _ => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0.0, |elapsed| elapsed.as_secs_f64()),
        }
    }

    fn local_time(&self, epoch_seconds: i64) -> Result<String, HostError> {
        let mut time = String::new();
        match (self.table.local_time)(
            self.table.context,
            epoch_seconds,
            TextSink::appending_to(&mut time),
        ) {
            0 => Ok(time),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn change_player(&self, client_id: ClientId, change: PlayerChange) -> Result<(), HostError> {
        about_player(match change_code(change) {
            ChangeCode::Value(kind, value) => {
                (self.table.change_player)(self.table.context, client_id.get(), kind, value)
            }
            ChangeCode::Values(kind, values) => (self.table.change_player_values)(
                self.table.context,
                client_id.get(),
                kind,
                Text::new(&values),
            ),
        })
    }

    fn entities(&self, in_use_only: bool) -> Result<Vec<EntityInfo>, HostError> {
        let mut text = String::new();
        let code = (self.table.entities)(
            self.table.context,
            i32::from(in_use_only),
            TextSink::appending_to(&mut text),
        );
        done(code).map(|()| decode_entities(&text))
    }

    fn change_entity(&self, entity_id: i32, change: EntityChange) -> Result<(), HostError> {
        let (kind, text) = entity_change_code(change);
        about_entity((self.table.change_entity)(
            self.table.context,
            entity_id,
            kind,
            Text::new(&text),
        ))
    }

    fn spawn_entity(
        &self,
        classname: &str,
        keys: &[(&str, &str)],
    ) -> Result<Option<EntityInfo>, HostError> {
        check_spawn(classname, keys)?;
        let mut text = String::new();
        let code = (self.table.spawn_entity)(
            self.table.context,
            Text::new(classname),
            Text::new(&encode_keys(keys)),
            TextSink::appending_to(&mut text),
        );
        match code {
            0 => Ok(decode_entities(&text).into_iter().next()),
            NONE => Ok(None),
            _ => about_entity(code).map(|()| None),
        }
    }

    fn item_classnames(&self) -> Result<Vec<String>, HostError> {
        let mut text = String::new();
        let code =
            (self.table.item_classnames)(self.table.context, TextSink::appending_to(&mut text));
        done(code).map(|()| decode_names(&text))
    }

    fn spawn_item(&self, item_id: i32, position: [i32; 3]) -> Result<(), HostError> {
        let [x, y, z] = position;
        about_entity((self.table.spawn_item)(
            self.table.context,
            item_id,
            x,
            y,
            z,
        ))
    }

    fn remove_dropped_items(&self) -> Result<(), HostError> {
        about_entity((self.table.world_action)(
            self.table.context,
            world::REMOVE_DROPPED_ITEMS,
            0,
        ))
    }

    fn destroy_kamikaze_timers(&self) -> Result<(), HostError> {
        about_entity((self.table.world_action)(
            self.table.context,
            world::DESTROY_KAMIKAZE_TIMERS,
            0,
        ))
    }

    fn set_weapon_respawn_time(&self, respawn_time: i32) -> Result<(), HostError> {
        about_entity((self.table.world_action)(
            self.table.context,
            world::WEAPON_RESPAWN_TIME,
            respawn_time,
        ))
    }

    fn permission(&self, client_id: ClientId) -> Option<i32> {
        let mut level = 0;
        let code = (self.table.permission)(self.table.context, client_id.get(), &raw mut level);
        (code == 0).then_some(level)
    }

    fn tell(&self, client_id: ClientId, message: &str) -> Result<(), HostError> {
        about_player((self.table.tell)(
            self.table.context,
            client_id.get(),
            Text::new(message),
        ))
    }

    fn center_print(&self, client_id: ClientId, message: &str) -> Result<(), HostError> {
        about_player((self.table.center_print)(
            self.table.context,
            client_id.get(),
            Text::new(message),
        ))
    }

    fn send_server_command(&self, client_id: ClientId, command: &str) -> Result<(), HostError> {
        about_player((self.table.send_server_command)(
            self.table.context,
            client_id.get(),
            Text::new(command),
        ))
    }

    fn configstring(&self, index: u32) -> Result<String, HostError> {
        let mut value = String::new();
        let code = (self.table.configstring)(
            self.table.context,
            i32::try_from(index).map_err(|_| HostError::EngineUnavailable)?,
            TextSink::appending_to(&mut value),
        );
        done(code).map(|()| value)
    }

    fn set_configstring(&self, index: u32, value: &str) -> Result<(), HostError> {
        done((self.table.set_configstring)(
            self.table.context,
            i32::try_from(index).map_err(|_| HostError::EngineUnavailable)?,
            Text::new(value),
        ))
    }

    fn set_player_name(&self, client_id: ClientId, name: &str) -> Result<(), HostError> {
        about_player((self.table.set_player_name)(
            self.table.context,
            client_id.get(),
            Text::new(name),
        ))
    }

    fn player(&self, client_id: ClientId) -> Option<PlayerInfo> {
        let mut found = Vec::new();
        let code = (self.table.player)(
            self.table.context,
            client_id.get(),
            PlayerSink::collecting_in(&mut found),
        );
        if code == 0 { found.pop() } else { None }
    }

    fn players(&self) -> Vec<PlayerInfo> {
        let mut found = Vec::new();
        let _ = (self.table.players)(self.table.context, PlayerSink::collecting_in(&mut found));
        found
    }

    fn player_state(&self, client_id: ClientId) -> Option<PlayerState> {
        let mut found = None;
        let code = (self.table.player_state)(
            self.table.context,
            client_id.get(),
            PlayerStateSink::storing_in(&mut found),
        );
        if code == 0 { found } else { None }
    }

    fn game(&self) -> Option<GameInfo> {
        let mut found = None;
        let code = (self.table.game)(self.table.context, GameSink::storing_in(&mut found));
        if code == 0 { found } else { None }
    }

    fn vote(&self) -> Option<VoteCount> {
        let (mut yes, mut no) = (0, 0);
        let code = (self.table.vote)(self.table.context, &raw mut yes, &raw mut no);
        if code == 0 {
            Some(VoteCount::new(yes, no))
        } else {
            None
        }
    }

    fn force_vote(&self, pass: bool) -> Result<bool, HostError> {
        match (self.table.force_vote)(self.table.context, i32::from(pass)) {
            0 => Ok(true),
            NONE => Ok(false),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn register_command(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError> {
        let names = spec
            .names
            .iter()
            .map(|name| Text::new(name))
            .collect::<Vec<_>>();
        let channels = spec
            .channels
            .iter()
            .copied()
            .map(channel_code)
            .collect::<Vec<_>>();
        let excluded = spec
            .exclude_channels
            .iter()
            .copied()
            .map(channel_code)
            .collect::<Vec<_>>();
        let record = SpecRecord {
            names: names.as_ptr(),
            name_count: names.len(),
            permission: spec.permission,
            channels: channels.as_ptr(),
            channel_count: channels.len(),
            exclude_channels: excluded.as_ptr(),
            exclude_channel_count: excluded.len(),
            client_cmd_pass: spec.client_cmd_pass,
            client_cmd_perm: spec.client_cmd_perm,
            prefix: spec.prefix,
            usage: Text::new(&spec.usage),
            priority: priority_code(spec.priority),
        };
        let slot = Box::into_raw(Box::new(HandlerSlot {
            handler,
            host: *self,
        }));
        let handler_record = HandlerRecord {
            data: slot.cast(),
            run: run_handler,
            release: release_handler,
        };
        let mut id = 0_u64;
        let mut taken = String::new();

        let code = (self.table.register_command)(
            self.table.context,
            &raw const record,
            handler_record,
            &raw mut id,
            TextSink::appending_to(&mut taken),
        );
        match code {
            0 => Ok(CommandId::new(id)),
            COMMAND_NO_NAME => Err(CommandError::NoName),
            COMMAND_REGISTERED => Err(CommandError::AlreadyRegistered(taken)),
            _ => Err(CommandError::Failed),
        }
    }

    fn unregister_command(&self, id: CommandId) -> bool {
        (self.table.unregister_command)(self.table.context, id.get()) == 0
    }

    fn workshop_items(&self) -> Result<Vec<u64>, HostError> {
        let mut items = String::new();
        match (self.table.workshop_items)(self.table.context, TextSink::appending_to(&mut items)) {
            0 => Ok(split_ids(&items)),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn set_workshop_items(&self, items: &[u64]) -> Result<(), HostError> {
        done((self.table.set_workshop_items)(
            self.table.context,
            Text::new(&join_ids(items)),
        ))
    }

    fn reply_to(&self, id: ReplyId, message: &str) -> Result<(), HostError> {
        match (self.table.reply_to)(self.table.context, id.get(), Text::new(message)) {
            0 => Ok(()),
            NONE => Err(HostError::NoSuchReply),
            _ => Err(HostError::EngineUnavailable),
        }
    }

    fn drop_reply(&self, id: ReplyId) -> bool {
        (self.table.drop_reply)(self.table.context, id.get()) == 0
    }
}

struct HandlerSlot {
    handler: Arc<dyn CommandHandler>,
    host: RemoteHost,
}

extern "C" fn run_handler(data: *mut c_void, call: *const CallRecord) -> i32 {
    // SAFETY: `data` is the slot that `register_command` made, which lives until `release_handler`.
    let Some(slot) = (unsafe { data.cast::<HandlerSlot>().as_ref() }) else {
        return PANICKED;
    };
    // SAFETY: the server passes a record that is valid for this call.
    let Some(call) = (unsafe { call.as_ref() }) else {
        return PANICKED;
    };
    let run = || {
        let words = if call.words.is_null() {
            Vec::new()
        } else {
            // SAFETY: the server passes `word_count` texts that are valid for this call.
            unsafe { slice::from_raw_parts(call.words, call.word_count) }
                .iter()
                // SAFETY: each word is valid for this call.
                .map(|word| unsafe { word.as_str() })
                .collect()
        };
        let reply = |message: &str| (call.reply)(call.reply_context, Text::new(message));
        let keep = || match (call.keep_reply)(call.reply_context) {
            0 => None,
            id => Some(ReplyId::new(id)),
        };
        let context = CommandContext::new(
            ClientId::new(call.caller),
            channel_from_code(call.channel).unwrap_or(Channel::Chat),
            words,
            &slot.host,
            &reply,
        )
        .with_keeper(&keep);
        outcome_code(slot.handler.run(&context))
    };
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|payload| {
        slot.host.log_line(
            level::ERROR,
            &format!("A command panicked: {}", panic_message(payload.as_ref())),
        );
        PANICKED
    })
}

extern "C" fn release_handler(data: *mut c_void) {
    // SAFETY: `data` is the slot that `register_command` made, and the server releases it once.
    let slot = unsafe { Box::from_raw(data.cast::<HandlerSlot>()) };
    let _ = panic::catch_unwind(AssertUnwindSafe(|| drop(slot)));
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "without a message".to_owned())
}

struct Slot {
    plugin: Arc<dyn Plugin>,
    host: RemoteHost,
}

/// Hands the plugin that `build` makes to the server: the code behind the entry point of a library.
///
/// Returns `0` if the table is filled, [`VERSION_MISMATCH`] if the server speaks another version of
/// the interface, [`UNAVAILABLE`] for a table that is not there and [`PANICKED`] if `build` panics.
///
/// # Safety
///
/// `host` must point to a table that stays valid and unchanged as long as the process lives, and
/// `out` must be valid for a write of a [`PluginTable`].
pub unsafe fn entry(
    host: *const HostTable,
    out: *mut PluginTable,
    build: impl FnOnce() -> Arc<dyn Plugin>,
) -> i32 {
    // SAFETY: the caller promises that the table lives as long as the process.
    let table: Option<&'static HostTable> = unsafe { host.as_ref() };
    let Some(table) = table else {
        return UNAVAILABLE;
    };
    if table.abi_version != ABI_VERSION {
        return VERSION_MISMATCH;
    }
    let host = RemoteHost::new(table);
    match panic::catch_unwind(AssertUnwindSafe(build)) {
        Ok(plugin) => {
            let state = Box::into_raw(Box::new(Slot { plugin, host }));
            let plugin_table = PluginTable {
                abi_version: ABI_VERSION,
                state: state.cast(),
                name,
                init,
                chat,
                client_connect,
                client_disconnect,
                new_game,
                damage,
                death,
                kill,
                event,
                release,
            };
            // SAFETY: the caller promises that `out` is valid for a write.
            unsafe { out.write(plugin_table) };
            0
        }
        Err(payload) => {
            host.log_line(
                level::ERROR,
                &format!(
                    "The plugin could not be made: {}",
                    panic_message(payload.as_ref())
                ),
            );
            PANICKED
        }
    }
}

fn guarded(state: *mut c_void, event: &str, run: impl FnOnce(&Slot) -> i32) -> i32 {
    // SAFETY: `state` is the slot that `entry` made, which lives until `release`.
    let Some(slot) = (unsafe { state.cast::<Slot>().as_ref() }) else {
        return PANICKED;
    };
    panic::catch_unwind(AssertUnwindSafe(|| run(slot))).unwrap_or_else(|payload| {
        slot.host.log_line(
            level::ERROR,
            &format!(
                "Panic at the event {event}: {}",
                panic_message(payload.as_ref())
            ),
        );
        PANICKED
    })
}

extern "C" fn name(state: *mut c_void, out: TextSink) -> i32 {
    guarded(state, "name", |slot| {
        out.push(slot.plugin.name());
        0
    })
}

extern "C" fn init(state: *mut c_void) -> i32 {
    guarded(state, "init", |slot| {
        slot.plugin.init(&slot.host);
        0
    })
}

extern "C" fn chat(state: *mut c_void, record: *const ChatRecord) -> i32 {
    guarded(state, "chat", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        // SAFETY: the message is valid for this call.
        let message = unsafe { record.message.as_str() };
        let event = ChatEvent::new(
            ClientId::new(record.client_id),
            scope_from_code(record.scope),
            message,
        );
        match slot.plugin.chat(&slot.host, &event) {
            ChatVerdict::Allow => 0,
            ChatVerdict::Block => 1,
        }
    })
}

extern "C" fn client_connect(
    state: *mut c_void,
    record: *const ConnectRecord,
    reason: TextSink,
) -> i32 {
    guarded(state, "client_connect", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        let event = ConnectEvent::new(ClientId::new(record.client_id), kind_from_code(record.kind));
        match slot.plugin.client_connect(&slot.host, &event) {
            ConnectVerdict::Allow => 0,
            ConnectVerdict::Reject(text) => {
                reason.push(&text);
                1
            }
        }
    })
}

extern "C" fn client_disconnect(state: *mut c_void, record: *const DisconnectRecord) -> i32 {
    guarded(state, "client_disconnect", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        // SAFETY: the reason is valid for this call.
        let reason = unsafe { record.reason.as_str() };
        let event = DisconnectEvent::new(ClientId::new(record.client_id), reason);
        slot.plugin.client_disconnect(&slot.host, &event);
        0
    })
}

extern "C" fn new_game(state: *mut c_void, start: i32) -> i32 {
    guarded(state, "new_game", |slot| {
        slot.plugin
            .new_game(&slot.host, &NewGameEvent::new(start_from_code(start)));
        0
    })
}

extern "C" fn damage(state: *mut c_void, record: *const DamageRecord) -> i32 {
    guarded(state, "damage", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        let event = DamageEvent::new(
            ClientId::new(record.target),
            record.has_attacker.then(|| ClientId::new(record.attacker)),
            record.amount,
            record.flags,
            cause_from_code(record.cause),
        );
        slot.plugin.damage(&slot.host, &event);
        0
    })
}

fn death_event(record: &DeathRecord) -> DeathEvent<'_> {
    DeathEvent::new(
        ClientId::new(record.victim),
        record.has_killer.then(|| ClientId::new(record.killer)),
        // SAFETY: the cause is valid as long as the record is.
        unsafe { record.cause.as_str() },
        death_kind_from_code(record.kind),
    )
}

extern "C" fn death(state: *mut c_void, record: *const DeathRecord) -> i32 {
    guarded(state, "death", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        slot.plugin.death(&slot.host, &death_event(record));
        0
    })
}

extern "C" fn kill(state: *mut c_void, record: *const DeathRecord) -> i32 {
    guarded(state, "kill", |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        slot.plugin.kill(&slot.host, &death_event(record));
        0
    })
}

fn verdict_code(verdict: Verdict) -> i32 {
    match verdict {
        Verdict::Allow => PASS,
        _ => BLOCK,
    }
}

fn text_code(verdict: TextVerdict, out: TextSink) -> i32 {
    match verdict {
        TextVerdict::Pass => PASS,
        TextVerdict::Replace(text) => {
            out.push(&text);
            REPLACE
        }
        _ => BLOCK,
    }
}

fn client_of(record: &EventRecord) -> Option<ClientId> {
    record.has_client.then(|| ClientId::new(record.client_id))
}

fn event_name(kind: u32) -> &'static str {
    match kind {
        event::FRAME => "frame",
        event::CLIENT_LOADED => "client_loaded",
        event::CLIENT_SPAWN => "client_spawn",
        event::KAMIKAZE_USE => "kamikaze_use",
        event::KAMIKAZE_EXPLODE => "kamikaze_explode",
        event::WEAPON_FIRED => "weapon_fired",
        event::OBJECTIVE => "objective",
        event::MEDAL => "medal",
        event::FLAG_STATUS => "flag_status",
        event::CVAR_CHANGED => "cvar_changed",
        event::ITEM_PICKUP => "item_pickup",
        event::ITEM_TOUCH => "item_touch",
        event::MAP_CHANGE_ATTEMPT => "map_change_attempt",
        event::CATALOG_READY => "catalog_ready",
        event::CLIENT_COMMAND => "client_command",
        event::SERVER_COMMAND => "server_command",
        event::CONSOLE_PRINT => "console_print",
        event::SET_CONFIGSTRING => "set_configstring",
        event::RCON => "rcon",
        event::VOTE_CALLED => "vote_called",
        event::VOTE => "vote",
        event::TEAM_SWITCH_ATTEMPT => "team_switch_attempt",
        event::USERINFO => "userinfo",
        event::VOTE_STARTED => "vote_started",
        event::VOTE_ENDED => "vote_ended",
        event::GAME_COUNTDOWN => "game_countdown",
        event::ROUND_COUNTDOWN => "round_countdown",
        event::ROUND_START => "round_start",
        event::MAP => "map",
        event::GAME_START => "game_start",
        event::ROUND_END => "round_end",
        event::GAME_END => "game_end",
        event::TEAM_SWITCH => "team_switch",
        event::STATS => "stats",
        event::DEMO_FINISHED => "demo_finished",
        event::COMMAND => "command",
        _ => "an unknown event",
    }
}

extern "C" fn event(state: *mut c_void, record: *const EventRecord, out: TextSink) -> i32 {
    // SAFETY: the server passes a record that is valid for this call.
    let kind = unsafe { record.as_ref() }.map_or(0, |record| record.kind);
    guarded(state, event_name(kind), |slot| {
        // SAFETY: the server passes a record that is valid for this call.
        let Some(record) = (unsafe { record.as_ref() }) else {
            return PANICKED;
        };
        dispatch(slot, record, out)
    })
}

fn dispatch(slot: &Slot, record: &EventRecord, out: TextSink) -> i32 {
    let plugin = slot.plugin.as_ref();
    let host = &slot.host;
    // SAFETY: the texts are valid as long as the record is.
    let (first, second, third) = unsafe {
        (
            record.first.as_str(),
            record.second.as_str(),
            record.third.as_str(),
        )
    };
    let client = ClientId::new(record.client_id);
    match record.kind {
        event::FRAME => plugin.frame(host),
        event::CLIENT_LOADED => plugin.client_loaded(host, &ClientEvent::new(client)),
        event::CLIENT_SPAWN => plugin.client_spawn(host, &ClientEvent::new(client)),
        event::KAMIKAZE_USE => plugin.kamikaze_use(host, &ClientEvent::new(client)),
        event::KAMIKAZE_EXPLODE => {
            plugin.kamikaze_explode(host, &KamikazeExplodeEvent::new(client, record.a == 1));
        }
        event::WEAPON_FIRED => plugin.weapon_fired(host, &WeaponFiredEvent::new(client, record.a)),
        event::OBJECTIVE => {
            plugin.objective(host, &ObjectiveEvent::new(client, first, record.a));
        }
        event::MEDAL => plugin.medal(host, &MedalEvent::new(client, first, record.a)),
        event::FLAG_STATUS => plugin.flag_status(
            host,
            &FlagStatusEvent::new(team_from_code(record.a), record.b, client_of(record)),
        ),
        event::CVAR_CHANGED => {
            plugin.cvar_changed(host, &CvarChangedEvent::new(first, second, third));
        }
        event::ITEM_PICKUP => {
            plugin.item_pickup(host, &ItemEvent::new(client, record.a, first));
        }
        event::ITEM_TOUCH => {
            let verdict = plugin.item_touch(host, &ItemEvent::new(client, record.a, first));
            return verdict_code(verdict);
        }
        event::MAP_CHANGE_ATTEMPT => {
            let factory = (record.b == 1).then_some(second);
            let verdict = plugin.map_change_attempt(host, &MapChangeEvent::new(first, factory));
            return verdict_code(verdict);
        }
        event::CATALOG_READY => plugin.catalog_ready(host),
        event::CLIENT_COMMAND => {
            let verdict = plugin.client_command(host, &ClientCommandEvent::new(client, first));
            return text_code(verdict, out);
        }
        event::SERVER_COMMAND => {
            let verdict =
                plugin.server_command(host, &ServerCommandEvent::new(client_of(record), first));
            return text_code(verdict, out);
        }
        event::CONSOLE_PRINT => {
            let verdict = plugin.console_print(host, &ConsolePrintEvent::new(first));
            return text_code(verdict, out);
        }
        event::SET_CONFIGSTRING => {
            let index = u32::try_from(record.a).unwrap_or_default();
            let verdict = plugin.set_configstring(host, &ConfigstringEvent::new(index, first));
            return text_code(verdict, out);
        }
        event::RCON => plugin.rcon(host, &RconEvent::new(first)),
        _ => return dispatch_derived(slot, record, out),
    }
    PASS
}

fn dispatch_derived(slot: &Slot, record: &EventRecord, out: TextSink) -> i32 {
    let plugin = slot.plugin.as_ref();
    let host = &slot.host;
    // SAFETY: the texts are valid as long as the record is.
    let (first, second) = unsafe { (record.first.as_str(), record.second.as_str()) };
    let client = ClientId::new(record.client_id);
    match record.kind {
        event::VOTE_CALLED => {
            let verdict = plugin.vote_called(host, &VoteCalledEvent::new(client, first, second));
            return verdict_code(verdict);
        }
        event::VOTE => {
            let verdict = plugin.vote(host, &VoteEvent::new(client, record.a == 1));
            return verdict_code(verdict);
        }
        event::TEAM_SWITCH_ATTEMPT => {
            let target = if record.b == ANY_TEAM {
                TeamChoice::Any
            } else {
                TeamChoice::Team(team_from_code(record.b))
            };
            let event = TeamSwitchAttemptEvent::new(client, team_from_code(record.a), target);
            return verdict_code(plugin.team_switch_attempt(host, &event));
        }
        event::USERINFO => {
            let verdict = plugin.userinfo(host, &UserinfoEvent::new(client, first));
            return text_code(verdict, out);
        }
        event::VOTE_STARTED => {
            plugin.vote_started(
                host,
                &VoteStartedEvent::new(client_of(record), first, second),
            );
        }
        event::VOTE_ENDED => plugin.vote_ended(
            host,
            &VoteEndedEvent::new(first, second, record.b, record.c, record.a == 1),
        ),
        event::GAME_COUNTDOWN => plugin.game_countdown(host),
        event::ROUND_COUNTDOWN => plugin.round_countdown(host, &RoundEvent::new(record.a)),
        event::ROUND_START => plugin.round_start(host, &RoundEvent::new(record.a)),
        event::MAP => plugin.map(host, &MapEvent::new(first, second)),
        _ => dispatch_stats(slot, record),
    }
    PASS
}

fn dispatch_stats(slot: &Slot, record: &EventRecord) {
    let plugin = slot.plugin.as_ref();
    let host = &slot.host;
    // SAFETY: the texts are valid as long as the record is.
    let (first, second, third) = unsafe {
        (
            record.first.as_str(),
            record.second.as_str(),
            record.third.as_str(),
        )
    };
    match record.kind {
        event::GAME_START => plugin.game_start(host, &GameStartEvent::new(first, second, third)),
        event::ROUND_END => {
            let team_won = (record.b != ANY_TEAM).then(|| team_from_code(record.b));
            plugin.round_end(host, &RoundEndEvent::new(record.a, team_won, third));
        }
        event::GAME_END => {
            plugin.game_end(
                host,
                &GameEndEvent::new(record.a == 1, first, second, third),
            );
        }
        event::TEAM_SWITCH => {
            let event = TeamSwitchEvent::new(
                ClientId::new(record.client_id),
                team_from_code(record.a),
                team_from_code(record.b),
            );
            plugin.team_switch(host, &event);
        }
        event::STATS => plugin.stats(host, &StatsEvent::new(first, second)),
        event::DEMO_FINISHED => {
            let event = DemoFinishedEvent::new(first, second, record.a == 1, third);
            plugin.demo_finished(host, &event);
        }
        event::COMMAND => plugin.command(
            host,
            &CommandEvent::new(ClientId::new(record.client_id), first, second),
        ),
        _ => {}
    }
}

extern "C" fn release(state: *mut c_void) {
    if state.is_null() {
        return;
    }
    // SAFETY: `state` is the slot that `entry` made, and the server releases it once.
    let slot = unsafe { Box::from_raw(state.cast::<Slot>()) };
    let _ = panic::catch_unwind(AssertUnwindSafe(|| drop(slot)));
}

/// Exports a plugin from a library, as the entry point that the server looks up.
///
/// The expression builds the plugin, once, when the server loads the library:
///
/// ```text
/// shinqlx_plugin_api::export_plugin!(WordFilter::default());
/// ```
///
/// The library has to be built as a `cdylib` and depends on `shinqlx_plugin_api` only. The
/// [crate documentation](crate) shows a complete plugin with its test.
#[macro_export]
macro_rules! export_plugin {
    ($build:expr) => {
        /// The entry point of the library: hands the plugin to the server.
        ///
        /// # Safety
        ///
        /// Only the server calls it, with its table of functions and a place for the table of the
        /// plugin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn shinqlx_plugin_entry(
            host: *const $crate::abi::HostTable,
            out: *mut $crate::abi::PluginTable,
        ) -> i32 {
            // SAFETY: the server passes a table that lives as long as the process, and a place for
            // the table of the plugin.
            unsafe {
                $crate::abi::plugin::entry(host, out, || {
                    ::std::sync::Arc::new($build) as ::std::sync::Arc<dyn $crate::Plugin>
                })
            }
        }
    };
}
