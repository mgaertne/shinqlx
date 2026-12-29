//! The side of the server: it turns a [`Host`] into a [`HostTable`] and the table of a library into
//! a [`Plugin`].

use alloc::sync::Arc;
use core::error::Error;
use core::ffi::c_void;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, Ordering};
use core::{fmt, slice};
use std::panic;

use super::{
    ABI_VERSION, ANY_TEAM, BLOCK, COMMAND_NO_NAME, COMMAND_REGISTERED, CallRecord, ChatRecord,
    ConnectRecord, DATABASE, DamageRecord, DeathRecord, DisconnectRecord, EventRecord, GameRecord,
    GameSink, HandlerRecord, HostTable, INVALID_ARGUMENT, NONE, NOTHING_TO_CHANGE, PANICKED,
    PlayerRecord, PlayerSink, PlayerStateRecord, PlayerStateSink, PluginTable, REPLACE, SpecRecord,
    Text, TextSink, UNAVAILABLE, VERSION_MISMATCH, cause_code, change_from_code,
    change_from_values, channel_code, channel_from_code, death_kind_code, event, game_state_code,
    join_ids, kind_code, level, outcome_from_code, priority_from_code, round_state_code,
    scope_code, split_ids, start_code, team_code, world,
};
use crate::codec::encode_names;
use crate::command::{CommandContext, CommandError, CommandHandler, CommandOutcome, CommandSpec};
use crate::demos::{encode_demo, encode_demos, encode_status};
use crate::entities::{change_from_code as entity_change_from_code, decode_keys, encode_entities};
use crate::events::{
    ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
    CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent, ItemEvent,
    KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent, RconEvent,
    RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent, TeamSwitchAttemptEvent,
    TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict, VoteCalledEvent, VoteEndedEvent,
    VoteEvent, VoteStartedEvent, WeaponFiredEvent,
};
use crate::host::{Host, HostError};
use crate::maps::encode_maps;
use crate::plugin::{
    ChatEvent, ChatVerdict, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent, DisconnectEvent,
    NewGameEvent, Plugin,
};
use crate::plugins::{self, PluginError};
use crate::types::{ClientId, CvarFlags, Holdable, PlayerInfo, PlayerState, TeamChoice, Weapon};

/// Where the log lines of a library go: the level as [`level`] numbers it, and the line.
pub type LogFn = fn(i32, &str);

struct HostSlot {
    host: Arc<dyn Host>,
    log: LogFn,
}

/// The table that lets a library use the host. It lives as long as the process, because a library
/// is never unloaded.
#[must_use]
pub fn host_table(host: Arc<dyn Host>, log: LogFn) -> &'static HostTable {
    let slot: &'static HostSlot = Box::leak(Box::new(HostSlot { host, log }));
    Box::leak(Box::new(HostTable {
        abi_version: ABI_VERSION,
        context: core::ptr::from_ref(slot).cast(),
        log: log_line,
        cvar,
        set_cvar,
        create_cvar,
        create_limited_cvar,
        execute,
        execute_with_output,
        demo_status,
        recordings,
        votable_maps,
        factory_ids,
        change_plugin,
        loaded_plugins,
        request_demo,
        print,
        broadcast,
        say,
        kick,
        client_command,
        unix_time,
        local_time,
        change_player,
        change_player_values,
        entities,
        change_entity,
        spawn_entity,
        item_classnames,
        spawn_item,
        world_action,
        permission,
        db_get,
        db_exists,
        db_set,
        db_set_nx,
        db_mget,
        db_incr_by,
        db_sismember,
        db_hincr_by,
        db_delete,
        db_sadd,
        db_srem,
        db_smembers,
        db_keys,
        db_type,
        db_hget,
        db_hset,
        db_hdel,
        db_hgetall,
        db_zadd,
        db_zrem,
        db_zrange_by_score,
        db_zcard,
        db_zincr_by,
        db_zrange,
        db_zscore,
        db_zrem_range_by_score,
        db_lpush,
        db_rpush,
        db_lrange,
        db_lrange_many,
        db_lindex,
        db_llen,
        db_ltrim,
        tell,
        center_print,
        send_server_command,
        configstring,
        set_configstring,
        set_player_name,
        player,
        players,
        player_state,
        game,
        vote,
        force_vote,
        register_command,
        unregister_command,
        workshop_items,
        set_workshop_items,
        reply_to,
        drop_reply,
    }))
}

fn guarded(context: *const c_void, run: impl FnOnce(&HostSlot) -> i32) -> i32 {
    // SAFETY: `context` is the slot that `host_table` made, which is never freed.
    let Some(slot) = (unsafe { context.cast::<HostSlot>().as_ref() }) else {
        return UNAVAILABLE;
    };
    panic::catch_unwind(AssertUnwindSafe(|| run(slot))).unwrap_or(PANICKED)
}

fn status<E>(result: Result<(), E>) -> i32 {
    if result.is_ok() { 0 } else { UNAVAILABLE }
}

fn about_database(error: HostError) -> i32 {
    match error {
        HostError::Database => DATABASE,
        _ => UNAVAILABLE,
    }
}

/// `0` for a yes, [`NONE`] for a no, as the calls of the database answer a question.
fn database_answer(result: Result<bool, HostError>) -> i32 {
    match result {
        Ok(true) => 0,
        Ok(false) => NONE,
        Err(error) => about_database(error),
    }
}

extern "C" fn db_get(context: *const c_void, key: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.get(unsafe { key.as_str() }) {
            Ok(Some(value)) => {
                out.push(&value);
                0
            }
            Ok(None) => NONE,
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_exists(context: *const c_void, key: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        database_answer(slot.host.exists(unsafe { key.as_str() }))
    })
}

extern "C" fn db_set(context: *const c_void, key: Text, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        slot.host
            .set(unsafe { key.as_str() }, unsafe { value.as_str() })
            .map_or_else(about_database, |()| 0)
    })
}

extern "C" fn db_delete(context: *const c_void, key: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        database_answer(slot.host.del(unsafe { key.as_str() }))
    })
}

extern "C" fn db_sadd(context: *const c_void, key: Text, member: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(
            slot.host
                .sadd(unsafe { key.as_str() }, unsafe { member.as_str() }),
        )
    })
}

extern "C" fn db_srem(context: *const c_void, key: Text, member: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(
            slot.host
                .srem(unsafe { key.as_str() }, unsafe { member.as_str() }),
        )
    })
}

extern "C" fn db_smembers(context: *const c_void, key: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.smembers(unsafe { key.as_str() }) {
            Ok(members) => {
                members.iter().for_each(|member| out.push(member));
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_keys(context: *const c_void, pattern: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the pattern is valid for this call.
        match slot.host.keys(unsafe { pattern.as_str() }) {
            Ok(keys) => {
                keys.iter().for_each(|key| out.push(key));
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_type(context: *const c_void, key: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.key_type(unsafe { key.as_str() }) {
            Ok(kind) => {
                out.push(kind.name());
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_hget(context: *const c_void, key: Text, field: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, field) = unsafe { (key.as_str(), field.as_str()) };
        match slot.host.hget(key, field) {
            Ok(Some(value)) => {
                out.push(&value);
                0
            }
            Ok(None) => NONE,
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_hset(context: *const c_void, key: Text, field: Text, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(slot.host.hset(
            unsafe { key.as_str() },
            unsafe { field.as_str() },
            unsafe { value.as_str() },
        ))
    })
}

extern "C" fn db_hdel(context: *const c_void, key: Text, field: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(
            slot.host
                .hdel(unsafe { key.as_str() }, unsafe { field.as_str() }),
        )
    })
}

extern "C" fn db_hgetall(context: *const c_void, key: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.hgetall(unsafe { key.as_str() }) {
            Ok(fields) => {
                fields.iter().for_each(|(field, value)| {
                    out.push(field);
                    out.push(value);
                });
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zadd(context: *const c_void, key: Text, member: Text, score: f64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(
            slot.host
                .zadd(unsafe { key.as_str() }, unsafe { member.as_str() }, score),
        )
    })
}

extern "C" fn db_zrem(context: *const c_void, key: Text, member: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(
            slot.host
                .zrem(unsafe { key.as_str() }, unsafe { member.as_str() }),
        )
    })
}

extern "C" fn db_zrange_by_score(
    context: *const c_void,
    key: Text,
    min: f64,
    max: f64,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.zrange_by_score(unsafe { key.as_str() }, min, max) {
            Ok(members) => {
                members.iter().for_each(|(member, score)| {
                    out.push(member);
                    out.push(&score.to_string());
                });
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zcard(context: *const c_void, key: Text, count: *mut u64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.zcard(unsafe { key.as_str() }) {
            Ok(members) => {
                write_length(count, members);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_set_nx(context: *const c_void, key: Text, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, value) = unsafe { (key.as_str(), value.as_str()) };
        database_answer(slot.host.set_nx(key, value))
    })
}

extern "C" fn db_mget(
    context: *const c_void,
    keys: *const Text,
    count: usize,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        let keys = if keys.is_null() {
            &[]
        } else {
            // SAFETY: the caller hands over `count` texts that are valid for this call.
            unsafe { slice::from_raw_parts(keys, count) }
        };
        // SAFETY: every text is valid for this call.
        let keys: Vec<&str> = keys.iter().map(|key| unsafe { key.as_str() }).collect();
        match slot.host.mget(&keys) {
            Ok(texts) => {
                for text in texts {
                    out.push(if text.is_some() { "1" } else { "0" });
                    out.push(text.as_deref().unwrap_or_default());
                }
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_incr_by(context: *const c_void, key: Text, delta: i64, number: *mut i64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.incr_by(unsafe { key.as_str() }, delta) {
            Ok(value) => {
                write_number(number, value);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_sismember(context: *const c_void, key: Text, member: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, member) = unsafe { (key.as_str(), member.as_str()) };
        database_answer(slot.host.sismember(key, member))
    })
}

extern "C" fn db_hincr_by(
    context: *const c_void,
    key: Text,
    field: Text,
    delta: i64,
    number: *mut i64,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, field) = unsafe { (key.as_str(), field.as_str()) };
        match slot.host.hincr_by(key, field, delta) {
            Ok(value) => {
                write_number(number, value);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zincr_by(
    context: *const c_void,
    key: Text,
    member: Text,
    delta: f64,
    score: *mut f64,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, member) = unsafe { (key.as_str(), member.as_str()) };
        match slot.host.zincr_by(key, member, delta) {
            Ok(new_score) => {
                // SAFETY: `score` is a place for a number, or null.
                if let Some(score) = unsafe { score.as_mut() } {
                    *score = new_score;
                }
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zrange(
    context: *const c_void,
    key: Text,
    start: i64,
    stop: i64,
    reverse: i32,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        let key = unsafe { key.as_str() };
        let members = if reverse == 0 {
            slot.host.zrange(key, start, stop)
        } else {
            slot.host.zrevrange(key, start, stop)
        };
        match members {
            Ok(members) => {
                members.iter().for_each(|(member, score)| {
                    out.push(member);
                    out.push(&score.to_string());
                });
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zscore(context: *const c_void, key: Text, member: Text, score: *mut f64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, member) = unsafe { (key.as_str(), member.as_str()) };
        match slot.host.zscore(key, member) {
            Ok(Some(found)) => {
                // SAFETY: `score` is a place for a number, or null.
                if let Some(score) = unsafe { score.as_mut() } {
                    *score = found;
                }
                0
            }
            Ok(None) => NONE,
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_zrem_range_by_score(
    context: *const c_void,
    key: Text,
    min: f64,
    max: f64,
    removed: *mut u64,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        let key = unsafe { key.as_str() };
        match slot.host.zrem_range_by_score(key, min, max) {
            Ok(count) => {
                write_length(removed, count);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

/// Writes a number into the place behind the pointer, if there is one.
fn write_number(place: *mut i64, number: i64) {
    // SAFETY: `place` is a place for a number, or null.
    if let Some(place) = unsafe { place.as_mut() } {
        *place = number;
    }
}

/// Writes a length into the place behind the pointer, if there is one.
fn write_length(place: *mut u64, length: usize) {
    // SAFETY: `place` is a place for a number, or null.
    if let Some(place) = unsafe { place.as_mut() } {
        *place = u64::try_from(length).unwrap_or(u64::MAX);
    }
}

extern "C" fn db_lpush(context: *const c_void, key: Text, value: Text, length: *mut u64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, value) = unsafe { (key.as_str(), value.as_str()) };
        match slot.host.lpush(key, value) {
            Ok(new_length) => {
                write_length(length, new_length);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_rpush(context: *const c_void, key: Text, value: Text, length: *mut u64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (key, value) = unsafe { (key.as_str(), value.as_str()) };
        match slot.host.rpush(key, value) {
            Ok(new_length) => {
                write_length(length, new_length);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_lrange(
    context: *const c_void,
    key: Text,
    start: i64,
    stop: i64,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.lrange(unsafe { key.as_str() }, start, stop) {
            Ok(items) => {
                items.iter().for_each(|item| out.push(item));
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_lrange_many(
    context: *const c_void,
    keys: *const Text,
    count: usize,
    start: i64,
    stop: i64,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        let keys = if keys.is_null() {
            &[]
        } else {
            // SAFETY: the caller hands over `count` texts that are valid for this call.
            unsafe { slice::from_raw_parts(keys, count) }
        };
        // SAFETY: every text is valid for this call.
        let keys: Vec<&str> = keys.iter().map(|key| unsafe { key.as_str() }).collect();
        match slot.host.lrange_many(&keys, start, stop) {
            Ok(lists) => {
                for items in lists {
                    out.push(&items.len().to_string());
                    items.iter().for_each(|item| out.push(item));
                }
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_lindex(context: *const c_void, key: Text, index: i64, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.lindex(unsafe { key.as_str() }, index) {
            Ok(Some(item)) => {
                out.push(&item);
                0
            }
            Ok(None) => NONE,
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_llen(context: *const c_void, key: Text, length: *mut u64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.llen(unsafe { key.as_str() }) {
            Ok(items) => {
                write_length(length, items);
                0
            }
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn db_ltrim(context: *const c_void, key: Text, start: i64, stop: i64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the key is valid for this call.
        match slot.host.ltrim(unsafe { key.as_str() }, start, stop) {
            Ok(()) => 0,
            Err(error) => about_database(error),
        }
    })
}

extern "C" fn log_line(context: *const c_void, level: i32, text: Text) {
    let _ = guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        (slot.log)(level, unsafe { text.as_str() });
        0
    });
}

extern "C" fn cvar(context: *const c_void, name: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the name is valid for this call.
        match slot.host.cvar(unsafe { name.as_str() }) {
            Ok(Some(value)) => {
                out.push(&value);
                0
            }
            Ok(None) => NONE,
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn execute_with_output(context: *const c_void, command: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the command is valid for this call.
        match slot.host.execute_with_output(unsafe { command.as_str() }) {
            Ok(output) => {
                out.push(&output);
                0
            }
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn demo_status(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| {
        out.push(&encode_status(&slot.host.demo_status()));
        0
    })
}

extern "C" fn recordings(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| match slot.host.recordings() {
        Ok(demos) => {
            out.push(&encode_demos(&demos));
            0
        }
        Err(_) => UNAVAILABLE,
    })
}

extern "C" fn votable_maps(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| {
        out.push(&encode_maps(&slot.host.votable_maps()));
        0
    })
}

extern "C" fn factory_ids(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| {
        out.push(&encode_names(&slot.host.factory_ids()));
        0
    })
}

extern "C" fn change_plugin(
    context: *const c_void,
    action: u32,
    plugin: Text,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the name is valid for this call.
        let plugin = unsafe { plugin.as_str() };
        let result = match action {
            plugins::LOAD => slot.host.load_plugin(plugin),
            plugins::UNLOAD => slot.host.unload_plugin(plugin),
            plugins::RELOAD => slot.host.reload_plugin(plugin),
            plugins::LOAD_PRESET => slot.host.load_preset_plugins(),
            _ => Err(PluginError::new("unknown action on the plugins")),
        };
        match result {
            Ok(()) => 0,
            Err(error) => {
                out.push(&error.message);
                UNAVAILABLE
            }
        }
    })
}

extern "C" fn loaded_plugins(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| {
        out.push(&encode_names(&slot.host.loaded_plugins()));
        0
    })
}

extern "C" fn request_demo(
    context: *const c_void,
    requested_by: u64,
    reason: Text,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the reason is valid for this call.
        let reason = unsafe { reason.as_str() };
        match slot
            .host
            .request_demo((requested_by != 0).then_some(requested_by), reason)
        {
            Ok(Some(demo)) => {
                out.push(&encode_demo(&demo));
                0
            }
            Ok(None) => NONE,
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn set_cvar(context: *const c_void, name: Text, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        status(
            slot.host
                .set_cvar(unsafe { name.as_str() }, unsafe { value.as_str() }),
        )
    })
}

extern "C" fn create_cvar(context: *const c_void, name: Text, value: Text, flags: i32) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(slot.host.create_cvar(
            unsafe { name.as_str() },
            unsafe { value.as_str() },
            CvarFlags::from_bits(flags),
        ))
    })
}

extern "C" fn create_limited_cvar(
    context: *const c_void,
    name: Text,
    value: Text,
    minimum: Text,
    maximum: Text,
    flags: i32,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        database_answer(slot.host.create_limited_cvar(
            unsafe { name.as_str() },
            unsafe { value.as_str() },
            unsafe { minimum.as_str() },
            unsafe { maximum.as_str() },
            CvarFlags::from_bits(flags),
        ))
    })
}

extern "C" fn execute(context: *const c_void, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.execute(unsafe { command.as_str() }))
    })
}

extern "C" fn print(context: *const c_void, text: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.print(unsafe { text.as_str() }))
    })
}

extern "C" fn broadcast(context: *const c_void, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.broadcast(unsafe { command.as_str() }))
    })
}

fn about_player(result: Result<(), HostError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(HostError::NoSuchPlayer) => NONE,
        Err(HostError::NothingToChange) => NOTHING_TO_CHANGE,
        Err(_) => UNAVAILABLE,
    }
}

extern "C" fn kick(context: *const c_void, client_id: i32, reason: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .kick(ClientId::new(client_id), unsafe { reason.as_str() }),
        )
    })
}

extern "C" fn client_command(context: *const c_void, client_id: i32, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .client_command(ClientId::new(client_id), unsafe { command.as_str() }),
        )
    })
}

extern "C" fn unix_time(context: *const c_void, out: *mut f64) -> i32 {
    guarded(context, |slot| {
        // SAFETY: `out` is a place for a number, or null.
        if let Some(out) = unsafe { out.as_mut() } {
            *out = slot.host.unix_time();
        }
        0
    })
}

extern "C" fn local_time(context: *const c_void, epoch_seconds: i64, out: TextSink) -> i32 {
    guarded(context, |slot| match slot.host.local_time(epoch_seconds) {
        Ok(time) => {
            out.push(&time);
            0
        }
        Err(_) => UNAVAILABLE,
    })
}

extern "C" fn change_player(context: *const c_void, client_id: i32, kind: i32, value: i32) -> i32 {
    guarded(context, |slot| {
        change_from_code(kind, value).map_or(UNAVAILABLE, |change| {
            about_player(slot.host.change_player(ClientId::new(client_id), change))
        })
    })
}

extern "C" fn change_player_values(
    context: *const c_void,
    client_id: i32,
    kind: i32,
    values: Text,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        change_from_values(kind, unsafe { values.as_str() }).map_or(UNAVAILABLE, |change| {
            about_player(slot.host.change_player(ClientId::new(client_id), change))
        })
    })
}

fn about_entity(result: Result<(), HostError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(HostError::NoSuchEntity) => NONE,
        Err(HostError::InvalidArgument) => INVALID_ARGUMENT,
        Err(_) => UNAVAILABLE,
    }
}

extern "C" fn entities(context: *const c_void, in_use_only: i32, out: TextSink) -> i32 {
    guarded(context, |slot| match slot.host.entities(in_use_only != 0) {
        Ok(entities) => {
            out.push(&encode_entities(&entities));
            0
        }
        Err(_) => UNAVAILABLE,
    })
}

extern "C" fn change_entity(context: *const c_void, entity_id: i32, kind: i32, text: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        entity_change_from_code(kind, unsafe { text.as_str() }).map_or(UNAVAILABLE, |change| {
            about_entity(slot.host.change_entity(entity_id, change))
        })
    })
}

extern "C" fn spawn_entity(
    context: *const c_void,
    classname: Text,
    keys: Text,
    out: TextSink,
) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        let (classname, keys) = unsafe { (classname.as_str(), keys.as_str()) };
        let keys = decode_keys(keys);
        let keys: Vec<(&str, &str)> = keys
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        match slot.host.spawn_entity(classname, &keys) {
            Ok(Some(entity)) => {
                out.push(&encode_entities(&[entity]));
                0
            }
            Ok(None) => NONE,
            Err(HostError::InvalidArgument) => INVALID_ARGUMENT,
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn item_classnames(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| match slot.host.item_classnames() {
        Ok(names) => {
            out.push(&encode_names(&names));
            0
        }
        Err(_) => UNAVAILABLE,
    })
}

extern "C" fn spawn_item(context: *const c_void, item_id: i32, x: i32, y: i32, z: i32) -> i32 {
    guarded(context, |slot| {
        about_entity(slot.host.spawn_item(item_id, [x, y, z]))
    })
}

extern "C" fn world_action(context: *const c_void, kind: i32, value: i32) -> i32 {
    guarded(context, |slot| {
        about_entity(match kind {
            world::REMOVE_DROPPED_ITEMS => slot.host.remove_dropped_items(),
            world::DESTROY_KAMIKAZE_TIMERS => slot.host.destroy_kamikaze_timers(),
            world::WEAPON_RESPAWN_TIME => slot.host.set_weapon_respawn_time(value),
            _ => Err(HostError::EngineUnavailable),
        })
    })
}

extern "C" fn permission(context: *const c_void, client_id: i32, out: *mut i32) -> i32 {
    guarded(context, |slot| {
        slot.host
            .permission(ClientId::new(client_id))
            .map_or(NONE, |level| {
                // SAFETY: `out` is a place for a number, or null.
                if let Some(out) = unsafe { out.as_mut() } {
                    *out = level;
                }
                0
            })
    })
}

extern "C" fn say(context: *const c_void, message: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.say(unsafe { message.as_str() }))
    })
}

extern "C" fn tell(context: *const c_void, client_id: i32, message: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .tell(ClientId::new(client_id), unsafe { message.as_str() }),
        )
    })
}

extern "C" fn send_server_command(context: *const c_void, client_id: i32, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .send_server_command(ClientId::new(client_id), unsafe { command.as_str() }),
        )
    })
}

extern "C" fn configstring(context: *const c_void, index: i32, out: TextSink) -> i32 {
    guarded(context, |slot| {
        match u32::try_from(index).map(|index| slot.host.configstring(index)) {
            Ok(Ok(value)) => {
                out.push(&value);
                0
            }
            _ => UNAVAILABLE,
        }
    })
}

extern "C" fn set_configstring(context: *const c_void, index: i32, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        let value = unsafe { value.as_str() };
        status(
            u32::try_from(index)
                .map_err(|_| HostError::EngineUnavailable)
                .and_then(|index| slot.host.set_configstring(index, value)),
        )
    })
}

extern "C" fn set_player_name(context: *const c_void, client_id: i32, name: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .set_player_name(ClientId::new(client_id), unsafe { name.as_str() }),
        )
    })
}

extern "C" fn center_print(context: *const c_void, client_id: i32, message: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        about_player(
            slot.host
                .center_print(ClientId::new(client_id), unsafe { message.as_str() }),
        )
    })
}

fn player_record(info: &PlayerInfo) -> PlayerRecord {
    PlayerRecord {
        client_id: info.client_id.get(),
        steam_id: info.steam_id,
        team: team_code(info.team),
        name: Text::new(&info.name),
        ip: Text::new(&info.ip),
        is_bot: i32::from(info.is_bot),
    }
}

extern "C" fn player(context: *const c_void, client_id: i32, out: PlayerSink) -> i32 {
    guarded(context, |slot| {
        slot.host
            .player(ClientId::new(client_id))
            .map_or(NONE, |info| {
                out.push(&player_record(&info));
                0
            })
    })
}

extern "C" fn players(context: *const c_void, out: PlayerSink) -> i32 {
    guarded(context, |slot| {
        for info in slot.host.players() {
            out.push(&player_record(&info));
        }
        0
    })
}

fn player_state_record(state: &PlayerState) -> PlayerStateRecord {
    PlayerStateRecord {
        alive: state.alive,
        frozen: state.frozen,
        health: state.health,
        armor: state.armor,
        weapon: state.weapon.map_or(0, Weapon::number),
        connection_state: state.connection_state.number(),
        privilege: state.privilege.number(),
        position: state.position,
        velocity: state.velocity,
        score: state.score,
        kills: state.kills,
        deaths: state.deaths,
        damage_dealt: state.damage_dealt,
        damage_taken: state.damage_taken,
        time_on_team: state.time_on_team,
        ping: state.ping,
        weapons: state.weapons.map(i32::from),
        ammo: state.ammo,
        powerups: state.powerups.to_array(),
        holdable: state.holdable.map_or(0, Holdable::number),
        flight: state.flight.to_array(),
    }
}

extern "C" fn player_state(context: *const c_void, client_id: i32, out: PlayerStateSink) -> i32 {
    guarded(context, |slot| {
        slot.host
            .player_state(ClientId::new(client_id))
            .map_or(NONE, |state| {
                out.push(&player_state_record(&state));
                0
            })
    })
}

extern "C" fn game(context: *const c_void, out: GameSink) -> i32 {
    guarded(context, |slot| {
        slot.host.game().map_or(NONE, |info| {
            out.push(&GameRecord {
                state: game_state_code(info.state),
                round_state: round_state_code(info.round_state),
                red_score: info.red_score,
                blue_score: info.blue_score,
                timelimit: info.timelimit,
                fraglimit: info.fraglimit,
                roundlimit: info.roundlimit,
                roundtimelimit: info.roundtimelimit,
                scorelimit: info.scorelimit,
                capturelimit: info.capturelimit,
                teamsize: info.teamsize,
                maxclients: info.maxclients,
                map: Text::new(&info.map),
                factory: Text::new(&info.factory),
            });
            0
        })
    })
}

extern "C" fn vote(context: *const c_void, yes: *mut i32, no: *mut i32) -> i32 {
    guarded(context, |slot| {
        slot.host.vote().map_or(NONE, |count| {
            // SAFETY: `yes` and `no` are places for a number, or null.
            if let Some(yes) = unsafe { yes.as_mut() } {
                *yes = count.yes;
            }
            // SAFETY: see above.
            if let Some(no) = unsafe { no.as_mut() } {
                *no = count.no;
            }
            0
        })
    })
}

extern "C" fn force_vote(context: *const c_void, pass: i32) -> i32 {
    guarded(context, |slot| match slot.host.force_vote(pass != 0) {
        Ok(true) => 0,
        Ok(false) => NONE,
        Err(_) => UNAVAILABLE,
    })
}

fn spec_of(record: &SpecRecord) -> CommandSpec {
    let names = if record.names.is_null() {
        &[]
    } else {
        // SAFETY: the library passes `name_count` texts that are valid for this call.
        unsafe { slice::from_raw_parts(record.names, record.name_count) }
    };
    let channels = |pointer: *const i32, count: usize| {
        if pointer.is_null() {
            Vec::new()
        } else {
            // SAFETY: the library passes `count` numbers that are valid for this call.
            unsafe { slice::from_raw_parts(pointer, count) }
                .iter()
                .filter_map(|code| channel_from_code(*code))
                .collect()
        }
    };
    CommandSpec::new(
        // SAFETY: each name is valid for this call.
        names.iter().map(|name| unsafe { name.as_str() }),
    )
    .with_permission(record.permission)
    .with_channels(channels(record.channels, record.channel_count))
    .with_excluded_channels(channels(
        record.exclude_channels,
        record.exclude_channel_count,
    ))
    .with_client_cmd_pass(record.client_cmd_pass)
    .with_client_cmd_permission(record.client_cmd_perm)
    .with_prefix(record.prefix)
    // SAFETY: the usage is valid for this call.
    .with_usage(unsafe { record.usage.as_str() })
    .with_priority(priority_from_code(record.priority))
}

extern "C" fn register_command(
    context: *const c_void,
    spec: *const SpecRecord,
    handler: HandlerRecord,
    out_id: *mut u64,
    taken: TextSink,
) -> i32 {
    let handler = Arc::new(RemoteHandler::new(handler, context));
    guarded(context, |slot| {
        // SAFETY: the library passes a record that is valid for this call.
        let Some(spec) = (unsafe { spec.as_ref() }) else {
            return PANICKED;
        };
        match slot.host.register_command(spec_of(spec), handler) {
            Ok(id) => {
                // SAFETY: the library passes a place for the id that is valid for this call.
                unsafe { out_id.write(id.get()) };
                0
            }
            Err(CommandError::NoName) => COMMAND_NO_NAME,
            Err(CommandError::AlreadyRegistered(name)) => {
                taken.push(&name);
                COMMAND_REGISTERED
            }
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn unregister_command(context: *const c_void, id: u64) -> i32 {
    guarded(context, |slot| {
        if slot
            .host
            .unregister_command(crate::command::CommandId::new(id))
        {
            0
        } else {
            NONE
        }
    })
}

extern "C" fn workshop_items(context: *const c_void, out: TextSink) -> i32 {
    guarded(context, |slot| match slot.host.workshop_items() {
        Ok(items) => {
            out.push(&join_ids(&items));
            0
        }
        Err(_) => UNAVAILABLE,
    })
}

extern "C" fn set_workshop_items(context: *const c_void, items: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        let items = unsafe { items.as_str() };
        status(slot.host.set_workshop_items(&split_ids(items)))
    })
}

extern "C" fn reply_to(context: *const c_void, id: u64, text: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        let text = unsafe { text.as_str() };
        match slot.host.reply_to(crate::command::ReplyId::new(id), text) {
            Ok(()) => 0,
            Err(HostError::NoSuchReply) => NONE,
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn drop_reply(context: *const c_void, id: u64) -> i32 {
    guarded(context, |slot| {
        if slot.host.drop_reply(crate::command::ReplyId::new(id)) {
            0
        } else {
            NONE
        }
    })
}

/// What a library reaches during a call: the reply of the call and the keeping of its channel.
struct CallEnvironment<'a> {
    reply: &'a dyn Fn(&str),
    keep: &'a dyn Fn() -> u64,
}

/// A command of a library, as the host runs it.
struct RemoteHandler {
    record: HandlerRecord,
    context: *const c_void,
    stopped: AtomicBool,
}

// SAFETY: the library promises that the handler may be run from any thread, as it does with
// `CommandHandler: Send + Sync`. The context is the slot of the host, which is never freed.
unsafe impl Send for RemoteHandler {}
// SAFETY: see above.
unsafe impl Sync for RemoteHandler {}

impl RemoteHandler {
    fn new(record: HandlerRecord, context: *const c_void) -> Self {
        Self {
            record,
            context,
            stopped: AtomicBool::new(false),
        }
    }

    fn log(&self, level: i32, text: &str) {
        log_line(self.context, level, Text::new(text));
    }
}

extern "C" fn reply(context: *const c_void, text: Text) {
    // SAFETY: `context` points to the environment that `RemoteHandler::run` keeps alive during the
    // call.
    let environment = unsafe { &*context.cast::<CallEnvironment<'_>>() };
    // SAFETY: the text is valid for this call.
    let text = unsafe { text.as_str() };
    let _ = panic::catch_unwind(AssertUnwindSafe(|| (environment.reply)(text)));
}

extern "C" fn keep_reply(context: *const c_void) -> u64 {
    // SAFETY: `context` points to the environment that `RemoteHandler::run` keeps alive during the
    // call.
    let environment = unsafe { &*context.cast::<CallEnvironment<'_>>() };
    panic::catch_unwind(AssertUnwindSafe(|| (environment.keep)())).unwrap_or(0)
}

impl CommandHandler for RemoteHandler {
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        if self.stopped.load(Ordering::Acquire) {
            return CommandOutcome::Done;
        }
        let words = context
            .words()
            .iter()
            .map(|word| Text::new(word))
            .collect::<Vec<_>>();
        let answer = |message: &str| context.reply(message);
        let keep = || context.keep_reply().map_or(0, crate::command::ReplyId::get);
        let environment = CallEnvironment {
            reply: &answer,
            keep: &keep,
        };
        let call = CallRecord {
            caller: context.caller().get(),
            channel: channel_code(context.channel()),
            words: words.as_ptr(),
            word_count: words.len(),
            reply_context: (&raw const environment).cast(),
            reply,
            keep_reply,
        };

        let code = (self.record.run)(self.record.data, &raw const call);

        outcome_from_code(code).unwrap_or_else(|| {
            self.stopped.store(true, Ordering::Release);
            self.log(
                level::ERROR,
                "A command of a plugin in a library panicked. It does not run again.",
            );
            CommandOutcome::Done
        })
    }
}

impl Drop for RemoteHandler {
    fn drop(&mut self) {
        (self.record.release)(self.record.data);
    }
}

/// Why a library could not be connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum ConnectError {
    /// The library was built for another version of the interface.
    VersionMismatch,
    /// The entry point failed with this code, for example because the plugin panicked.
    Failed(i32),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VersionMismatch => write!(
                f,
                "the library was built for another version of the interface than {ABI_VERSION}"
            ),
            Self::Failed(code) => write!(f, "the entry point of the library failed with {code}"),
        }
    }
}

impl Error for ConnectError {}

/// The signature of the entry point that [`export_plugin!`](crate::export_plugin) makes.
pub type EntryFn = unsafe extern "C" fn(*const HostTable, *mut PluginTable) -> i32;

/// A plugin that lives in a library, as the host sees it.
///
/// A plugin that panics gets no more events and answers like one that does nothing.
pub struct RemotePlugin {
    table: PluginTable,
    name: String,
    stopped: AtomicBool,
    log: LogFn,
}

impl fmt::Debug for RemotePlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemotePlugin")
            .field("name", &self.name)
            .field("stopped", &self.stopped)
            .finish_non_exhaustive()
    }
}

// SAFETY: the state of the plugin belongs to a `Plugin`, which is `Send` and `Sync`.
unsafe impl Send for RemotePlugin {}
// SAFETY: see above.
unsafe impl Sync for RemotePlugin {}

/// Connects the plugin of a library to the host.
///
/// # Errors
///
/// [`ConnectError::VersionMismatch`] if the library speaks another version of the interface, and
/// [`ConnectError::Failed`] if its entry point or the name of the plugin fails.
///
/// # Safety
///
/// `entry` must be the entry point of a library that stays loaded as long as the process lives,
/// made by [`export_plugin!`](crate::export_plugin) or something that keeps its contract.
pub unsafe fn connect(
    entry: EntryFn,
    host: Arc<dyn Host>,
    log: LogFn,
) -> Result<RemotePlugin, ConnectError> {
    let table = host_table(host, log);
    let mut plugin = core::mem::MaybeUninit::<PluginTable>::uninit();

    // SAFETY: the caller promises that `entry` keeps the contract, which is a valid table that
    // lives forever and a place for the table of the plugin.
    let code = unsafe { entry(table, plugin.as_mut_ptr()) };
    match code {
        0 => {}
        VERSION_MISMATCH => return Err(ConnectError::VersionMismatch),
        other => return Err(ConnectError::Failed(other)),
    }
    // SAFETY: the entry point returned `0`, so it wrote the table.
    let plugin = unsafe { plugin.assume_init() };
    if plugin.abi_version != ABI_VERSION {
        (plugin.release)(plugin.state);
        return Err(ConnectError::VersionMismatch);
    }

    let mut name = String::new();
    let code = (plugin.name)(plugin.state, TextSink::appending_to(&mut name));
    if code != 0 {
        (plugin.release)(plugin.state);
        return Err(ConnectError::Failed(code));
    }
    Ok(RemotePlugin {
        table: plugin,
        name,
        stopped: AtomicBool::new(false),
        log,
    })
}

impl RemotePlugin {
    /// Whether the plugin panicked, so that it gets no more events.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn event(&self, event: &str, call: impl FnOnce() -> i32) -> Option<i32> {
        if self.is_stopped() {
            return None;
        }
        let code = call();
        if code == PANICKED {
            self.stopped.store(true, Ordering::Release);
            (self.log)(
                level::ERROR,
                &format!(
                    "The plugin {} in a library panicked at the event {event}. It gets no more events.",
                    self.name
                ),
            );
            return None;
        }
        Some(code)
    }
}

impl Plugin for RemotePlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&self, _host: &dyn Host) {
        let _ = self.event("init", || (self.table.init)(self.table.state));
    }

    fn chat(&self, _host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
        let record = ChatRecord {
            client_id: event.client_id.get(),
            scope: scope_code(event.scope),
            message: Text::new(event.message),
        };
        match self.event("chat", || {
            (self.table.chat)(self.table.state, &raw const record)
        }) {
            Some(1) => ChatVerdict::Block,
            _ => ChatVerdict::Allow,
        }
    }

    fn client_connect(&self, _host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        let record = ConnectRecord {
            client_id: event.client_id.get(),
            kind: kind_code(event.kind),
        };
        let mut reason = String::new();
        let code = self.event("client_connect", || {
            (self.table.client_connect)(
                self.table.state,
                &raw const record,
                TextSink::appending_to(&mut reason),
            )
        });
        match code {
            Some(1) => ConnectVerdict::Reject(reason),
            _ => ConnectVerdict::Allow,
        }
    }

    fn client_disconnect(&self, _host: &dyn Host, event: &DisconnectEvent<'_>) {
        let record = DisconnectRecord {
            client_id: event.client_id.get(),
            reason: Text::new(event.reason),
        };
        let _ = self.event("client_disconnect", || {
            (self.table.client_disconnect)(self.table.state, &raw const record)
        });
    }

    fn new_game(&self, _host: &dyn Host, event: &NewGameEvent) {
        let _ = self.event("new_game", || {
            (self.table.new_game)(self.table.state, start_code(event.start))
        });
    }

    fn damage(&self, _host: &dyn Host, event: &DamageEvent) {
        let record = DamageRecord {
            target: event.target.get(),
            has_attacker: event.attacker.is_some(),
            attacker: event.attacker.map_or(0, ClientId::get),
            amount: event.amount,
            flags: event.flags,
            cause: cause_code(event.cause),
        };
        let _ = self.event("damage", || {
            (self.table.damage)(self.table.state, &raw const record)
        });
    }

    fn death(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
        let record = death_record(event);
        let _ = self.event("death", || {
            (self.table.death)(self.table.state, &raw const record)
        });
    }

    fn kill(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
        let record = death_record(event);
        let _ = self.event("kill", || {
            (self.table.kill)(self.table.state, &raw const record)
        });
    }

    fn frame(&self, _host: &dyn Host) {
        self.notify("frame", &EventRecord::of(event::FRAME));
    }

    fn client_loaded(&self, _host: &dyn Host, event: &ClientEvent) {
        self.notify(
            "client_loaded",
            &with_client(event::CLIENT_LOADED, event.client_id),
        );
    }

    fn client_spawn(&self, _host: &dyn Host, event: &ClientEvent) {
        self.notify(
            "client_spawn",
            &with_client(event::CLIENT_SPAWN, event.client_id),
        );
    }

    fn kamikaze_use(&self, _host: &dyn Host, event: &ClientEvent) {
        self.notify(
            "kamikaze_use",
            &with_client(event::KAMIKAZE_USE, event.client_id),
        );
    }

    fn kamikaze_explode(&self, _host: &dyn Host, event: &KamikazeExplodeEvent) {
        let record = EventRecord {
            a: i32::from(event.on_demand),
            ..with_client(event::KAMIKAZE_EXPLODE, event.client_id)
        };
        self.notify("kamikaze_explode", &record);
    }

    fn weapon_fired(&self, _host: &dyn Host, event: &WeaponFiredEvent) {
        let record = EventRecord {
            a: event.weapon,
            ..with_client(event::WEAPON_FIRED, event.client_id)
        };
        self.notify("weapon_fired", &record);
    }

    fn objective(&self, _host: &dyn Host, event: &ObjectiveEvent<'_>) {
        let record = EventRecord {
            a: event.count,
            first: Text::new(event.kind),
            ..with_client(event::OBJECTIVE, event.client_id)
        };
        self.notify("objective", &record);
    }

    fn medal(&self, _host: &dyn Host, event: &MedalEvent<'_>) {
        let record = EventRecord {
            a: event.total,
            first: Text::new(event.medal),
            ..with_client(event::MEDAL, event.client_id)
        };
        self.notify("medal", &record);
    }

    fn flag_status(&self, _host: &dyn Host, event: &FlagStatusEvent) {
        let record = EventRecord {
            has_client: event.carrier.is_some(),
            client_id: event.carrier.map_or(0, ClientId::get),
            a: team_code(event.team),
            b: event.status,
            ..EventRecord::of(event::FLAG_STATUS)
        };
        self.notify("flag_status", &record);
    }

    fn cvar_changed(&self, _host: &dyn Host, event: &CvarChangedEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.name),
            second: Text::new(event.old_value),
            third: Text::new(event.new_value),
            ..EventRecord::of(event::CVAR_CHANGED)
        };
        self.notify("cvar_changed", &record);
    }

    fn item_pickup(&self, _host: &dyn Host, event: &ItemEvent<'_>) {
        self.notify("item_pickup", &item_record(event::ITEM_PICKUP, event));
    }

    fn item_touch(&self, _host: &dyn Host, event: &ItemEvent<'_>) -> Verdict {
        let record = item_record(event::ITEM_TOUCH, event);
        match self.ask("item_touch", &record, &mut String::new()) {
            Some(BLOCK) => Verdict::Block,
            _ => Verdict::Allow,
        }
    }

    fn map_change_attempt(&self, _host: &dyn Host, event: &MapChangeEvent<'_>) -> Verdict {
        let record = EventRecord {
            b: i32::from(event.factory.is_some()),
            first: Text::new(event.map),
            second: Text::new(event.factory.unwrap_or_default()),
            ..EventRecord::of(event::MAP_CHANGE_ATTEMPT)
        };
        match self.ask("map_change_attempt", &record, &mut String::new()) {
            Some(BLOCK) => Verdict::Block,
            _ => Verdict::Allow,
        }
    }

    fn catalog_ready(&self, _host: &dyn Host) {
        self.notify("catalog_ready", &EventRecord::of(event::CATALOG_READY));
    }

    fn client_command(&self, _host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
        let record = EventRecord {
            first: Text::new(event.command),
            ..with_client(event::CLIENT_COMMAND, event.client_id)
        };
        self.text_verdict("client_command", &record)
    }

    fn server_command(&self, _host: &dyn Host, event: &ServerCommandEvent<'_>) -> TextVerdict {
        let record = EventRecord {
            has_client: event.client_id.is_some(),
            client_id: event.client_id.map_or(0, ClientId::get),
            first: Text::new(event.command),
            ..EventRecord::of(event::SERVER_COMMAND)
        };
        self.text_verdict("server_command", &record)
    }

    fn console_print(&self, _host: &dyn Host, event: &ConsolePrintEvent<'_>) -> TextVerdict {
        let record = EventRecord {
            first: Text::new(event.text),
            ..EventRecord::of(event::CONSOLE_PRINT)
        };
        self.text_verdict("console_print", &record)
    }

    fn set_configstring(&self, _host: &dyn Host, event: &ConfigstringEvent<'_>) -> TextVerdict {
        let record = EventRecord {
            a: i32::try_from(event.index).unwrap_or(i32::MAX),
            first: Text::new(event.value),
            ..EventRecord::of(event::SET_CONFIGSTRING)
        };
        self.text_verdict("set_configstring", &record)
    }

    fn rcon(&self, _host: &dyn Host, event: &RconEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.command),
            ..EventRecord::of(event::RCON)
        };
        self.notify("rcon", &record);
    }

    fn vote_called(&self, _host: &dyn Host, event: &VoteCalledEvent<'_>) -> Verdict {
        let record = EventRecord {
            first: Text::new(event.vote),
            second: Text::new(event.args),
            ..with_client(event::VOTE_CALLED, event.caller)
        };
        self.verdict("vote_called", &record)
    }

    fn vote(&self, _host: &dyn Host, event: &VoteEvent) -> Verdict {
        let record = EventRecord {
            a: i32::from(event.yes),
            ..with_client(event::VOTE, event.client_id)
        };
        self.verdict("vote", &record)
    }

    fn team_switch_attempt(&self, _host: &dyn Host, event: &TeamSwitchAttemptEvent) -> Verdict {
        let record = EventRecord {
            a: team_code(event.current),
            b: match event.target {
                TeamChoice::Team(team) => team_code(team),
                _ => ANY_TEAM,
            },
            ..with_client(event::TEAM_SWITCH_ATTEMPT, event.client_id)
        };
        self.verdict("team_switch_attempt", &record)
    }

    fn userinfo(&self, _host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
        let record = EventRecord {
            first: Text::new(event.changed),
            ..with_client(event::USERINFO, event.client_id)
        };
        self.text_verdict("userinfo", &record)
    }

    fn vote_started(&self, _host: &dyn Host, event: &VoteStartedEvent<'_>) {
        let record = EventRecord {
            has_client: event.caller.is_some(),
            client_id: event.caller.map_or(0, ClientId::get),
            first: Text::new(event.vote),
            second: Text::new(event.args),
            ..EventRecord::of(event::VOTE_STARTED)
        };
        self.notify("vote_started", &record);
    }

    fn vote_ended(&self, _host: &dyn Host, event: &VoteEndedEvent<'_>) {
        let record = EventRecord {
            a: i32::from(event.passed),
            b: event.yes_votes,
            c: event.no_votes,
            first: Text::new(event.vote),
            second: Text::new(event.args),
            ..EventRecord::of(event::VOTE_ENDED)
        };
        self.notify("vote_ended", &record);
    }

    fn game_countdown(&self, _host: &dyn Host) {
        self.notify("game_countdown", &EventRecord::of(event::GAME_COUNTDOWN));
    }

    fn round_countdown(&self, _host: &dyn Host, event: &RoundEvent) {
        let record = EventRecord {
            a: event.round,
            ..EventRecord::of(event::ROUND_COUNTDOWN)
        };
        self.notify("round_countdown", &record);
    }

    fn round_start(&self, _host: &dyn Host, event: &RoundEvent) {
        let record = EventRecord {
            a: event.round,
            ..EventRecord::of(event::ROUND_START)
        };
        self.notify("round_start", &record);
    }

    fn map(&self, _host: &dyn Host, event: &MapEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.map),
            second: Text::new(event.factory),
            ..EventRecord::of(event::MAP)
        };
        self.notify("map", &record);
    }

    fn game_start(&self, _host: &dyn Host, event: &GameStartEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.map),
            second: Text::new(event.factory),
            third: Text::new(event.json),
            ..EventRecord::of(event::GAME_START)
        };
        self.notify("game_start", &record);
    }

    fn round_end(&self, _host: &dyn Host, event: &RoundEndEvent<'_>) {
        let record = EventRecord {
            a: event.round,
            b: event.team_won.map_or(ANY_TEAM, team_code),
            third: Text::new(event.json),
            ..EventRecord::of(event::ROUND_END)
        };
        self.notify("round_end", &record);
    }

    fn game_end(&self, _host: &dyn Host, event: &GameEndEvent<'_>) {
        let record = EventRecord {
            a: i32::from(event.aborted),
            first: Text::new(event.map),
            second: Text::new(event.exit_message),
            third: Text::new(event.json),
            ..EventRecord::of(event::GAME_END)
        };
        self.notify("game_end", &record);
    }

    fn team_switch(&self, _host: &dyn Host, event: &TeamSwitchEvent) {
        let record = EventRecord {
            a: team_code(event.old_team),
            b: team_code(event.new_team),
            ..with_client(event::TEAM_SWITCH, event.client_id)
        };
        self.notify("team_switch", &record);
    }

    fn stats(&self, _host: &dyn Host, event: &StatsEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.kind),
            second: Text::new(event.json),
            ..EventRecord::of(event::STATS)
        };
        self.notify("stats", &record);
    }

    fn demo_finished(&self, _host: &dyn Host, event: &DemoFinishedEvent<'_>) {
        let record = EventRecord {
            a: i32::from(event.match_played),
            first: Text::new(event.name),
            second: Text::new(event.path),
            third: Text::new(event.json),
            ..EventRecord::of(event::DEMO_FINISHED)
        };
        self.notify("demo_finished", &record);
    }

    fn command(&self, _host: &dyn Host, event: &CommandEvent<'_>) {
        let record = EventRecord {
            first: Text::new(event.name),
            second: Text::new(event.message),
            ..with_client(event::COMMAND, event.caller)
        };
        self.notify("command", &record);
    }
}

fn with_client(kind: u32, client_id: ClientId) -> EventRecord {
    EventRecord {
        has_client: true,
        client_id: client_id.get(),
        ..EventRecord::of(kind)
    }
}

fn item_record(kind: u32, event: &ItemEvent<'_>) -> EventRecord {
    EventRecord {
        a: event.entity_id,
        first: Text::new(event.classname),
        ..with_client(kind, event.client_id)
    }
}

impl RemotePlugin {
    fn ask(&self, name: &str, record: &EventRecord, out: &mut String) -> Option<i32> {
        self.event(name, || {
            (self.table.event)(
                self.table.state,
                &raw const *record,
                TextSink::appending_to(out),
            )
        })
    }

    fn notify(&self, name: &str, record: &EventRecord) {
        let _ = self.ask(name, record, &mut String::new());
    }

    fn verdict(&self, name: &str, record: &EventRecord) -> Verdict {
        match self.ask(name, record, &mut String::new()) {
            Some(BLOCK) => Verdict::Block,
            _ => Verdict::Allow,
        }
    }

    fn text_verdict(&self, name: &str, record: &EventRecord) -> TextVerdict {
        let mut text = String::new();
        match self.ask(name, record, &mut text) {
            Some(BLOCK) => TextVerdict::Swallow,
            Some(REPLACE) => TextVerdict::Replace(text),
            _ => TextVerdict::Pass,
        }
    }
}

fn death_record(event: &DeathEvent<'_>) -> DeathRecord {
    DeathRecord {
        victim: event.victim.get(),
        has_killer: event.killer.is_some(),
        killer: event.killer.map_or(0, ClientId::get),
        cause: Text::new(event.cause),
        kind: death_kind_code(event.kind),
    }
}

impl Drop for RemotePlugin {
    fn drop(&mut self) {
        let release = self.table.release;
        let state = self.table.state;
        let _ = panic::catch_unwind(AssertUnwindSafe(|| release(state)));
    }
}

#[cfg(test)]
mod bridge_tests {
    use alloc::sync::Arc;
    use std::sync::Mutex;
    use std::thread;

    use pretty_assertions::assert_eq;

    use super::{ConnectError, RemotePlugin, connect, host_table};
    use crate::abi::plugin::{RemoteHost, entry};
    use crate::abi::{
        ABI_VERSION, HostTable, NONE, PANICKED, PluginTable, Text, UNAVAILABLE, VERSION_MISMATCH,
        change, level,
    };
    use crate::command::{
        Channel, CommandContext, CommandError, CommandId, CommandOutcome, CommandSpec, Priority,
        ReplyId,
    };
    use crate::database::{Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};
    use crate::demos::{DemoRequest, DemoState, DemoStatus, RecordedDemo};
    use crate::entities::{EntityChange, EntityInfo};
    use crate::host::{Host, HostError};
    use crate::plugin::{
        ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
        DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
    };
    use crate::testing::MemoryHost;
    use crate::types::{
        ChatScope, ClientId, ConnectionState, CvarFlags, Flight, GameInfo, GameState, Holdable,
        MeansOfDeath, PlayerChange, PlayerInfo, PlayerState, Powerups, PrivilegeLevel, RoundState,
        Team, VoteCount, Weapon,
    };

    static LOG: Mutex<Vec<(thread::ThreadId, i32, String)>> = Mutex::new(Vec::new());

    fn log(level: i32, text: &str) {
        if let Ok(mut lines) = LOG.lock() {
            lines.push((thread::current().id(), level, text.to_owned()));
        }
    }

    fn logged(needle: &str) -> Vec<(i32, String)> {
        let own = thread::current().id();
        LOG.lock()
            .map(|lines| {
                lines
                    .iter()
                    .filter(|(thread, _, text)| *thread == own && text.contains(needle))
                    .map(|(_, level, text)| (*level, text.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    struct Probe;

    impl Plugin for Probe {
        fn name(&self) -> &str {
            "probe"
        }

        fn init(&self, host: &dyn Host) {
            let _ = host.print(&format!("cvar {:?}", host.cvar("sv_hostname")));
            let _ = host.print(&format!("missing {:?}", host.cvar("nothing")));
            let _ = host.set_cvar("g_gametype", "4");
            let _ = host.execute("map campgrounds");
            let _ = host.broadcast("cp \"hi\"");
            let _ = host.say("hello all");
            let _ = host.print(&format!("tell1 {:?}", host.tell(ClientId::new(1), "psst")));
            let _ = host.print(&format!("tell9 {:?}", host.tell(ClientId::new(9), "psst")));
            let _ = host.print(&format!(
                "center1 {:?}",
                host.center_print(ClientId::new(1), "look")
            ));
            let _ = host.print(&format!(
                "center9 {:?}",
                host.center_print(ClientId::new(9), "look")
            ));
            let _ = host.print(&format!("players {:?}", host.players()));
            let _ = host.print(&format!("player1 {:?}", host.player(ClientId::new(1))));
            let _ = host.print(&format!("player9 {:?}", host.player(ClientId::new(9))));
            let spec = CommandSpec::new(["echo", "say"])
                .with_permission(3)
                .with_channels([Channel::Chat, Channel::Console])
                .with_excluded_channels([Channel::Tell])
                .with_client_cmd_pass(true)
                .with_client_cmd_permission(1)
                .with_prefix(false)
                .with_usage("!echo <text>")
                .with_priority(Priority::High);
            let echo = |context: &CommandContext<'_>| {
                context.reply(&format!(
                    "{} {:?} {}",
                    context.caller(),
                    context.channel(),
                    context.words().join("|")
                ));
                match context.words().len() {
                    1 => CommandOutcome::Usage,
                    2 => CommandOutcome::Stop,
                    3 => CommandOutcome::StopAll,
                    4 => CommandOutcome::StopEvent,
                    _ => CommandOutcome::Done,
                }
            };
            let _ = host.print(&format!(
                "register {:?}",
                host.register_command(spec, Arc::new(echo))
            ));
            let keepit = |context: &CommandContext<'_>| {
                let kept = context.keep_reply();
                if let Some(id) = kept {
                    let host = context.host();
                    let _ = host.print(&format!("late {:?}", host.reply_to(id, "later")));
                    let _ = host.print(&format!("dropped {}", host.drop_reply(id)));
                    let _ = host.print(&format!("dropped again {}", host.drop_reply(id)));
                    let _ = host.print(&format!("gone {:?}", host.reply_to(id, "too late")));
                }
                CommandOutcome::Done
            };
            let _ = host.register_command(
                CommandSpec::new(["keepit"]).with_prefix(false),
                Arc::new(keepit),
            );
            let _ = host.print(&format!(
                "nameless {:?}",
                host.register_command(
                    CommandSpec::new(Vec::<String>::new()),
                    Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
                )
            ));
        }

        fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
            let _ = host.print(&format!(
                "chat {} {:?} {}",
                event.client_id, event.scope, event.message
            ));
            if event.message.contains("spam") {
                ChatVerdict::Block
            } else {
                ChatVerdict::Allow
            }
        }

        fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
            let _ = host.print(&format!("connect {} {:?}", event.client_id, event.kind));
            if event.kind == ClientKind::Bot {
                ConnectVerdict::Reject("no bots".to_owned())
            } else {
                ConnectVerdict::Allow
            }
        }

        fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
            let _ = host.print(&format!("disconnect {} {}", event.client_id, event.reason));
        }

        fn new_game(&self, host: &dyn Host, event: &NewGameEvent) {
            let _ = host.print(&format!("new_game {:?}", event.start));
        }

        fn damage(&self, host: &dyn Host, event: &DamageEvent) {
            let _ = host.print(&format!(
                "damage {} {:?} {} {} {:?}",
                event.target, event.attacker, event.amount, event.flags, event.cause
            ));
        }

        fn death(&self, host: &dyn Host, event: &DeathEvent<'_>) {
            let _ = host.print(&format!(
                "death {} {:?} {} {:?}",
                event.victim, event.killer, event.cause, event.kind
            ));
        }

        fn kill(&self, host: &dyn Host, event: &DeathEvent<'_>) {
            let _ = host.print(&format!("kill {:?}", event.killer));
        }
    }

    unsafe extern "C" fn probe_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(Probe)) }
    }

    struct Boom;

    impl Plugin for Boom {
        fn name(&self) -> &str {
            "boom"
        }

        fn init(&self, host: &dyn Host) {
            let handler = |_: &CommandContext<'_>| -> CommandOutcome { panic!("in the command") };
            let _ = host.register_command(CommandSpec::new(["boom"]), Arc::new(handler));
        }

        fn chat(&self, _host: &dyn Host, _event: &ChatEvent<'_>) -> ChatVerdict {
            panic!("in the chat")
        }

        fn client_connect(&self, _host: &dyn Host, _event: &ConnectEvent) -> ConnectVerdict {
            ConnectVerdict::Reject("never seen".to_owned())
        }

        fn new_game(&self, _host: &dyn Host, _event: &NewGameEvent) {
            panic!("{}", String::from("in the new game"))
        }
    }

    unsafe extern "C" fn boom_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(Boom)) }
    }

    unsafe extern "C" fn unbuildable_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe {
            entry(host, out, || -> Arc<dyn Plugin> {
                panic!("no plugin today")
            })
        }
    }

    unsafe extern "C" fn refusing_entry(_host: *const HostTable, _out: *mut PluginTable) -> i32 {
        VERSION_MISMATCH
    }

    unsafe extern "C" fn failing_entry(_host: *const HostTable, _out: *mut PluginTable) -> i32 {
        7
    }

    fn server() -> Arc<MemoryHost> {
        Arc::new(
            MemoryHost::default()
                .with_cvar("sv_hostname", "^1crimson arena")
                .with_player(PlayerInfo::new(
                    ClientId::new(1),
                    "^2bob",
                    76_561_198_000_000_001,
                    Team::Red,
                )),
        )
    }

    fn plugin_on(server: &Arc<MemoryHost>) -> RemotePlugin {
        // SAFETY: `probe_entry` keeps the contract of an entry point.
        unsafe { connect(probe_entry, server.clone(), log) }.expect("the probe should connect")
    }

    #[test]
    fn a_plugin_in_a_library_has_its_name_and_starts() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        assert_eq!(plugin.name(), "probe");
        assert!(!plugin.is_stopped());
        assert!(format!("{plugin:?}").contains("probe"));
    }

    #[test]
    fn the_plugin_reads_and_acts_on_the_server_through_the_table() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        assert_eq!(host.executed(), ["map campgrounds"]);
        assert_eq!(host.broadcasts(), ["cp \"hi\""]);
        assert_eq!(host.said(), ["hello all"]);
        assert_eq!(host.tells(), [(ClientId::new(1), "psst".to_owned())]);
        assert_eq!(
            host.center_prints(),
            [(ClientId::new(1), "look".to_owned())]
        );
        let printed = host.printed();
        assert!(printed.contains(&"tell1 Ok(())".to_owned()));
        assert!(printed.contains(&"tell9 Err(NoSuchPlayer)".to_owned()));
        assert!(printed.contains(&"center1 Ok(())".to_owned()));
        assert!(printed.contains(&"center9 Err(NoSuchPlayer)".to_owned()));
        assert!(printed.contains(&r#"cvar Ok(Some("^1crimson arena"))"#.to_owned()));
        assert!(printed.contains(&"missing Ok(None)".to_owned()));
        assert!(
            printed
                .iter()
                .any(|text| text.starts_with("players [PlayerInfo")
                    && text.contains("^2bob")
                    && text.contains("76561198000000001"))
        );
        assert!(
            printed
                .iter()
                .any(|text| text.starts_with("player1 Some(PlayerInfo"))
        );
        assert!(printed.contains(&"player9 None".to_owned()));
        assert_eq!(host.cvar("g_gametype"), Ok(Some("4".to_owned())));
    }

    #[test]
    fn the_commands_of_the_plugin_reach_the_host_with_all_their_settings() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        let specs = host.registered_commands();
        assert_eq!(specs.len(), 2);
        let spec = &specs[0];
        assert_eq!(spec.names, ["echo", "say"]);
        assert_eq!(spec.permission, 3);
        assert_eq!(spec.channels, [Channel::Chat, Channel::Console]);
        assert_eq!(spec.exclude_channels, [Channel::Tell]);
        assert!(spec.client_cmd_pass);
        assert_eq!(spec.client_cmd_perm, 1);
        assert!(!spec.prefix);
        assert_eq!(spec.usage, "!echo <text>");
        assert_eq!(spec.priority, Priority::High);
        assert!(host.printed().contains(&"nameless Err(NoName)".to_owned()));
    }

    #[test]
    fn a_command_of_the_plugin_runs_in_the_library_and_answers_through_the_host() {
        let host = server();
        let plugin = plugin_on(&host);
        plugin.init(host.as_ref());

        let usage = host.run_command(ClientId::new(4), Channel::Chat, "echo");
        let stop = host.run_command(ClientId::new(4), Channel::Console, "echo a");
        let stop_all = host.run_command(ClientId::new(4), Channel::Chat, "echo a b");
        let stop_event = host.run_command(ClientId::new(4), Channel::Chat, "echo a b c");
        let done = host.run_command(ClientId::new(4), Channel::Chat, "echo a b c d");

        assert_eq!(usage.map(|run| run.outcome), Some(CommandOutcome::Usage));
        assert_eq!(
            stop.as_ref().map(|run| run.outcome),
            Some(CommandOutcome::Stop)
        );
        assert_eq!(
            stop.map(|run| run.replies),
            Some(vec!["4 Console echo|a".to_owned()])
        );
        assert_eq!(
            stop_all.map(|run| run.outcome),
            Some(CommandOutcome::StopAll)
        );
        assert_eq!(
            stop_event.map(|run| run.outcome),
            Some(CommandOutcome::StopEvent)
        );
        assert_eq!(done.map(|run| run.outcome), Some(CommandOutcome::Done));
    }

    #[test]
    fn a_command_keeps_its_channel_and_the_library_answers_in_it_later() {
        let host = server();
        let plugin = plugin_on(&host);
        plugin.init(host.as_ref());

        let run = host.run_command(ClientId::new(4), Channel::Chat, "keepit");

        assert_eq!(run.map(|run| run.outcome), Some(CommandOutcome::Done));
        assert_eq!(
            host.later_replies(),
            vec![(ReplyId::new(1), "later".to_owned())]
        );
        assert_eq!(host.kept_replies(), Vec::<ReplyId>::new());
        let printed = host.printed();
        for line in [
            "late Ok(())",
            "dropped true",
            "dropped again false",
            "gone Err(NoSuchReply)",
        ] {
            assert!(printed.contains(&line.to_owned()), "{line}");
        }
    }

    #[test]
    fn the_events_reach_the_plugin_with_all_their_data() {
        let host = server();
        let plugin = plugin_on(&host);
        let id = ClientId::new(3);

        let chat = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Team, "good game"),
        );
        let spam = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Everybody, "spam"),
        );
        let human = plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Human));
        let bot = plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Bot));
        plugin.client_disconnect(host.as_ref(), &DisconnectEvent::new(id, "bye"));
        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::Restart));
        plugin.damage(
            host.as_ref(),
            &DamageEvent::new(
                id,
                Some(ClientId::new(5)),
                40,
                4,
                MeansOfDeath::RocketSplash,
            ),
        );
        plugin.damage(
            host.as_ref(),
            &DamageEvent::new(id, None, 5, 0, MeansOfDeath::Lava),
        );
        let death = DeathEvent::new(id, Some(ClientId::new(5)), "ROCKET", DeathKind::TeamKill);
        plugin.death(host.as_ref(), &death);
        plugin.kill(host.as_ref(), &death);
        plugin.death(
            host.as_ref(),
            &DeathEvent::new(id, None, "LAVA", DeathKind::World),
        );

        assert_eq!(chat, ChatVerdict::Allow);
        assert_eq!(spam, ChatVerdict::Block);
        assert_eq!(human, ConnectVerdict::Allow);
        assert_eq!(bot, ConnectVerdict::Reject("no bots".to_owned()));
        assert_eq!(
            host.printed(),
            [
                "chat 3 Team good game",
                "chat 3 Everybody spam",
                "connect 3 Human",
                "connect 3 Bot",
                "disconnect 3 bye",
                "new_game Restart",
                "damage 3 Some(ClientId(5)) 40 4 RocketSplash",
                "damage 3 None 5 0 Lava",
                "death 3 Some(ClientId(5)) ROCKET TeamKill",
                "kill Some(ClientId(5))",
                "death 3 None LAVA World",
            ]
        );
    }

    #[test]
    fn a_panic_in_the_library_stops_the_plugin_and_leaves_the_server_running() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");
        let id = ClientId::new(2);

        let first = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Everybody, "hi"),
        );
        let stopped = plugin.is_stopped();
        let connect =
            plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Human));
        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::NewMap));

        assert_eq!(first, ChatVerdict::Allow);
        assert!(stopped);
        assert_eq!(connect, ConnectVerdict::Allow);
        assert!(
            logged("Panic at the event chat: in the chat")
                .iter()
                .all(|(l, _)| *l == level::ERROR)
        );
        assert_eq!(logged("Panic at the event chat: in the chat").len(), 1);
        assert_eq!(
            logged("The plugin boom in a library panicked at the event chat").len(),
            1
        );
        assert!(logged("Panic at the event new_game").is_empty());
    }

    #[test]
    fn a_panic_with_a_string_payload_keeps_its_message() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");

        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::NewMap));

        assert_eq!(
            logged("Panic at the event new_game: in the new game").len(),
            1
        );
    }

    #[test]
    fn a_command_that_panics_does_not_run_again() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");
        plugin.init(host.as_ref());

        let first = host.run_command(ClientId::new(1), Channel::Chat, "!boom");
        let second = host.run_command(ClientId::new(1), Channel::Chat, "!boom");

        assert_eq!(first.map(|run| run.outcome), Some(CommandOutcome::Done));
        assert_eq!(second.map(|run| run.outcome), Some(CommandOutcome::Done));
        assert_eq!(logged("A command panicked: in the command").len(), 1);
        assert_eq!(
            logged("A command of a plugin in a library panicked").len(),
            1
        );
    }

    #[test]
    fn a_library_that_cannot_be_connected_says_why() {
        let host = server();

        // SAFETY: the entry points keep the contract that `connect` needs, or fail before it matters.
        let refused = unsafe { connect(refusing_entry, host.clone(), log) };
        // SAFETY: see above.
        let failed = unsafe { connect(failing_entry, host.clone(), log) };
        // SAFETY: see above.
        let unbuildable = unsafe { connect(unbuildable_entry, host.clone(), log) };

        assert_eq!(refused.map(|_| ()), Err(ConnectError::VersionMismatch));
        assert_eq!(failed.map(|_| ()), Err(ConnectError::Failed(7)));
        assert_eq!(unbuildable.map(|_| ()), Err(ConnectError::Failed(PANICKED)));
        assert_eq!(
            logged("The plugin could not be made: no plugin today").len(),
            1
        );
        assert!(
            ConnectError::VersionMismatch
                .to_string()
                .contains(&ABI_VERSION.to_string())
        );
        assert!(ConnectError::Failed(7).to_string().contains('7'));
    }

    #[test]
    fn the_entry_point_refuses_a_table_of_another_version_and_a_missing_one() {
        let mut table = *host_table(server(), log);
        table.abi_version = ABI_VERSION + 1;
        let table: &'static HostTable = Box::leak(Box::new(table));
        let mut out = core::mem::MaybeUninit::<PluginTable>::uninit();

        // SAFETY: the table lives forever and `out` is a place for a plugin table.
        let other = unsafe { probe_entry(table, out.as_mut_ptr()) };
        // SAFETY: a null table is refused before anything is written.
        let none = unsafe { probe_entry(core::ptr::null(), out.as_mut_ptr()) };

        assert_eq!(other, VERSION_MISMATCH);
        assert_eq!(none, UNAVAILABLE);
    }

    struct Down;

    impl Keyspace for Down {
        fn key_type(&self, _key: &str) -> Result<KeyType, HostError> {
            Err(HostError::Database)
        }

        fn exists(&self, _key: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn del(&self, _key: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn keys(&self, _pattern: &str) -> Result<Vec<String>, HostError> {
            Err(HostError::Database)
        }
    }

    impl Strings for Down {
        fn get(&self, _key: &str) -> Result<Option<String>, HostError> {
            Err(HostError::Database)
        }

        fn set_nx(&self, _key: &str, _value: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn mget(&self, _keys: &[&str]) -> Result<Vec<Option<String>>, HostError> {
            Err(HostError::Database)
        }

        fn incr_by(&self, _key: &str, _delta: i64) -> Result<i64, HostError> {
            Err(HostError::Database)
        }

        fn set(&self, _key: &str, _value: &str) -> Result<(), HostError> {
            Err(HostError::Database)
        }
    }

    impl Sets for Down {
        fn sadd(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn srem(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn smembers(&self, _key: &str) -> Result<Vec<String>, HostError> {
            Err(HostError::Database)
        }

        fn sismember(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }
    }

    impl Hashes for Down {
        fn hget(&self, _key: &str, _field: &str) -> Result<Option<String>, HostError> {
            Err(HostError::Database)
        }

        fn hset(&self, _key: &str, _field: &str, _value: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn hdel(&self, _key: &str, _field: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn hgetall(&self, _key: &str) -> Result<Vec<(String, String)>, HostError> {
            Err(HostError::Database)
        }

        fn hincr_by(&self, _key: &str, _field: &str, _delta: i64) -> Result<i64, HostError> {
            Err(HostError::Database)
        }
    }

    impl Lists for Down {
        fn lpush(&self, _key: &str, _value: &str) -> Result<usize, HostError> {
            Err(HostError::Database)
        }

        fn rpush(&self, _key: &str, _value: &str) -> Result<usize, HostError> {
            Err(HostError::Database)
        }

        fn lrange(&self, _key: &str, _start: i64, _stop: i64) -> Result<Vec<String>, HostError> {
            Err(HostError::Database)
        }

        fn lrange_many(
            &self,
            _keys: &[&str],
            _start: i64,
            _stop: i64,
        ) -> Result<Vec<Vec<String>>, HostError> {
            Err(HostError::Database)
        }

        fn lindex(&self, _key: &str, _index: i64) -> Result<Option<String>, HostError> {
            Err(HostError::Database)
        }

        fn llen(&self, _key: &str) -> Result<usize, HostError> {
            Err(HostError::Database)
        }

        fn ltrim(&self, _key: &str, _start: i64, _stop: i64) -> Result<(), HostError> {
            Err(HostError::Database)
        }
    }

    impl SortedSets for Down {
        fn zadd(&self, _key: &str, _member: &str, _score: f64) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn zrem(&self, _key: &str, _member: &str) -> Result<bool, HostError> {
            Err(HostError::Database)
        }

        fn zrange_by_score(
            &self,
            _key: &str,
            _min: f64,
            _max: f64,
        ) -> Result<Vec<(String, f64)>, HostError> {
            Err(HostError::Database)
        }

        fn zcard(&self, _key: &str) -> Result<usize, HostError> {
            Err(HostError::Database)
        }

        fn zincr_by(&self, _key: &str, _member: &str, _delta: f64) -> Result<f64, HostError> {
            Err(HostError::Database)
        }

        fn zrange(
            &self,
            _key: &str,
            _start: i64,
            _stop: i64,
        ) -> Result<Vec<(String, f64)>, HostError> {
            Err(HostError::Database)
        }

        fn zrevrange(
            &self,
            _key: &str,
            _start: i64,
            _stop: i64,
        ) -> Result<Vec<(String, f64)>, HostError> {
            Err(HostError::Database)
        }

        fn zscore(&self, _key: &str, _member: &str) -> Result<Option<f64>, HostError> {
            Err(HostError::Database)
        }

        fn zrem_range_by_score(
            &self,
            _key: &str,
            _min: f64,
            _max: f64,
        ) -> Result<usize, HostError> {
            Err(HostError::Database)
        }
    }

    impl Host for Down {
        fn cvar(&self, _name: &str) -> Result<Option<String>, HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn set_cvar(&self, _name: &str, _value: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn execute(&self, _command: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn print(&self, _text: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn broadcast(&self, _command: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn change_player(
            &self,
            _client_id: ClientId,
            _change: PlayerChange,
        ) -> Result<(), HostError> {
            Err(HostError::NothingToChange)
        }

        fn player(&self, _client_id: ClientId) -> Option<PlayerInfo> {
            None
        }

        fn players(&self) -> Vec<PlayerInfo> {
            Vec::new()
        }

        fn register_command(
            &self,
            _spec: CommandSpec,
            _handler: Arc<dyn crate::command::CommandHandler>,
        ) -> Result<CommandId, CommandError> {
            Err(CommandError::Failed)
        }

        fn unregister_command(&self, _id: CommandId) -> bool {
            false
        }
    }

    struct NoDatabase;

    impl Keyspace for NoDatabase {}
    impl Strings for NoDatabase {}
    impl Sets for NoDatabase {}
    impl Hashes for NoDatabase {}
    impl Lists for NoDatabase {}
    impl SortedSets for NoDatabase {}

    impl Host for NoDatabase {
        fn cvar(&self, _name: &str) -> Result<Option<String>, HostError> {
            Ok(None)
        }

        fn set_cvar(&self, _name: &str, _value: &str) -> Result<(), HostError> {
            Ok(())
        }

        fn execute(&self, _command: &str) -> Result<(), HostError> {
            Ok(())
        }

        fn print(&self, _text: &str) -> Result<(), HostError> {
            Ok(())
        }

        fn broadcast(&self, _command: &str) -> Result<(), HostError> {
            Ok(())
        }

        fn player(&self, _client_id: ClientId) -> Option<PlayerInfo> {
            None
        }

        fn players(&self) -> Vec<PlayerInfo> {
            Vec::new()
        }

        fn register_command(
            &self,
            _spec: CommandSpec,
            _handler: Arc<dyn crate::command::CommandHandler>,
        ) -> Result<CommandId, CommandError> {
            Err(CommandError::Failed)
        }

        fn unregister_command(&self, _id: CommandId) -> bool {
            false
        }
    }

    #[test]
    fn a_plugin_reads_and_changes_the_entities_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_entity(EntityInfo::new(
                    70,
                    "item_armor_body",
                    2,
                    [64.5, -8.0, 16.0],
                    true,
                ))
                .with_entity(EntityInfo::new(71, "func_door", 4, [0.0; 3], true))
                .with_entity(EntityInfo::new(72, "", 0, [0.0; 3], false)),
        );
        let remote = RemoteHost::new(host_table(server.clone(), log));

        let in_use = remote.entities(true).expect("the entities");
        assert_eq!(
            in_use.iter().map(|entity| entity.id).collect::<Vec<_>>(),
            [70, 71]
        );
        assert_eq!(in_use[0].position, [64.5, -8.0, 16.0]);
        assert!(in_use[0].is_item());
        assert_eq!(remote.entities(false).map(|all| all.len()), Ok(3));

        assert_eq!(
            remote.change_entity(70, EntityChange::Move([1.0, 2.0, 3.0])),
            Ok(())
        );
        assert_eq!(
            remote.change_entity(70, EntityChange::ReplaceItem(4)),
            Ok(())
        );
        assert_eq!(
            remote.change_entity(71, EntityChange::ReplaceItem(4)),
            Err(HostError::InvalidArgument)
        );
        assert_eq!(
            remote.change_entity(72, EntityChange::Free),
            Err(HostError::NoSuchEntity)
        );
        assert_eq!(remote.change_entity(71, EntityChange::Free), Ok(()));
        assert_eq!(
            server.entity_changes(),
            [
                (70, EntityChange::Move([1.0, 2.0, 3.0])),
                (70, EntityChange::ReplaceItem(4)),
                (71, EntityChange::Free),
            ]
        );
    }

    #[test]
    fn a_plugin_spawns_entities_and_items_through_the_table() {
        let server = Arc::new(MemoryHost::default().with_item_classnames(&["item_a", "item_b"]));
        let remote = RemoteHost::new(host_table(server.clone(), log));

        let spawned = remote
            .spawn_entity("func_door", &[("wait", "2"), ("target", "spot one")])
            .expect("the spawn");
        assert_eq!(
            spawned.map(|entity| entity.classname),
            Some("func_door".to_owned())
        );
        assert_eq!(
            server.spawned_entities(),
            [(
                "func_door".to_owned(),
                vec![
                    ("wait".to_owned(), "2".to_owned()),
                    ("target".to_owned(), "spot one".to_owned())
                ]
            )]
        );
        assert_eq!(
            remote.spawn_entity("", &[]),
            Err(HostError::InvalidArgument)
        );
        assert_eq!(
            remote.spawn_entity("func_door", &[("wait", "2\n3")]),
            Err(HostError::InvalidArgument)
        );

        assert_eq!(
            remote.item_classnames(),
            Ok(vec!["item_a".to_owned(), "item_b".to_owned()])
        );
        assert_eq!(remote.spawn_item(2, [1, 2, 3]), Ok(()));
        assert_eq!(
            remote.spawn_item(3, [1, 2, 3]),
            Err(HostError::InvalidArgument)
        );
        assert_eq!(
            remote.spawn_item(0, [1, 2, 3]),
            Err(HostError::InvalidArgument)
        );
        assert_eq!(server.spawned_items(), [(2, [1, 2, 3])]);
    }

    #[test]
    fn a_plugin_acts_on_the_whole_world_through_the_table() {
        let server = Arc::new(MemoryHost::default());
        let remote = RemoteHost::new(host_table(server.clone(), log));

        assert_eq!(remote.remove_dropped_items(), Ok(()));
        assert_eq!(remote.destroy_kamikaze_timers(), Ok(()));
        assert_eq!(remote.set_weapon_respawn_time(250), Ok(()));
        assert_eq!(
            remote.set_weapon_respawn_time(-1),
            Err(HostError::InvalidArgument)
        );
        let table = host_table(server.clone(), log);
        assert_eq!((table.world_action)(table.context, 99, 0), UNAVAILABLE);

        assert_eq!(
            server.world_calls(),
            [
                "remove_dropped_items",
                "destroy_kamikaze_timers",
                "weapon_respawn_time 250"
            ]
        );
    }

    #[test]
    fn a_host_without_a_game_module_has_no_entities_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(remote.entities(true), Err(HostError::EngineUnavailable));
        assert_eq!(
            remote.change_entity(70, EntityChange::Free),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            remote.spawn_entity("func_door", &[]),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(remote.item_classnames(), Err(HostError::EngineUnavailable));
        assert_eq!(
            remote.spawn_item(1, [0; 3]),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            remote.remove_dropped_items(),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn a_plugin_changes_the_lists_of_a_player_through_the_table() {
        let server = Arc::new(MemoryHost::default().with_player(PlayerInfo::new(
            ClientId::new(1),
            "bob",
            1,
            Team::Red,
        )));
        let remote = RemoteHost::new(host_table(server.clone(), log));
        let mut held = [false; 15];
        held[6] = true;

        assert_eq!(
            remote.change_player(ClientId::new(1), PlayerChange::Weapons(held)),
            Ok(())
        );
        assert_eq!(
            remote.change_player(ClientId::new(1), PlayerChange::Position([1.5, -2.5, 3.0])),
            Ok(())
        );
        assert_eq!(
            remote.change_player(ClientId::new(1), PlayerChange::Weapon(Weapon::Railgun)),
            Ok(())
        );
        assert_eq!(
            remote.change_player(ClientId::new(9), PlayerChange::Velocity([0.0; 3])),
            Err(HostError::NoSuchPlayer)
        );
        let table = host_table(server.clone(), log);
        let bad = Text::new("1 2");
        assert_eq!(
            (table.change_player_values)(table.context, 1, change::VELOCITY, bad),
            UNAVAILABLE
        );

        assert_eq!(
            server.changes(),
            [
                (ClientId::new(1), PlayerChange::Weapons(held)),
                (ClientId::new(1), PlayerChange::Position([1.5, -2.5, 3.0])),
                (ClientId::new(1), PlayerChange::Weapon(Weapon::Railgun)),
            ]
        );
    }

    #[test]
    fn a_plugin_logs_with_its_name_and_the_level_through_the_table() {
        use crate::{LogExt, LogLevel};

        let remote = RemoteHost::new(host_table(Arc::new(MemoryHost::default()), log));

        remote.error("sentinel_demo", "went wrong");
        remote.warn("sentinel_demo", "careful");
        remote.info("sentinel_demo", "fyi");
        remote.log(LogLevel::Debug, "sentinel_demo", "details");

        assert_eq!(
            logged("sentinel_demo"),
            [
                (level::ERROR, "sentinel_demo: went wrong".to_owned()),
                (level::WARN, "sentinel_demo: careful".to_owned()),
                (level::INFO, "sentinel_demo: fyi".to_owned()),
                (level::DEBUG, "sentinel_demo: details".to_owned()),
            ]
        );
    }

    #[test]
    fn a_plugin_tells_a_bot_from_a_player_over_the_network_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_player(PlayerInfo::new(ClientId::new(1), "bob", 1, Team::Red))
                .with_player(PlayerInfo::new(ClientId::new(2), "Anarki", 2, Team::Blue).with_bot()),
        );
        let remote = RemoteHost::new(host_table(server, log));

        assert_eq!(
            remote
                .players()
                .iter()
                .map(|player| player.is_bot)
                .collect::<Vec<_>>(),
            [false, true]
        );
        assert_eq!(
            remote.player(ClientId::new(2)).map(|player| player.is_bot),
            Some(true)
        );
    }

    #[test]
    fn a_plugin_creates_cvars_with_flags_and_limits_through_the_table() {
        let server = Arc::new(MemoryHost::default().with_cvar("there", "7"));
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(
            remote.create_cvar("there", "1", CvarFlags::ARCHIVE),
            Ok(false)
        );
        assert_eq!(remote.create_cvar("new", "2", CvarFlags::ARCHIVE), Ok(true));
        assert_eq!(
            remote.create_limited_cvar("limited", "3", "1", "9", CvarFlags::ROM),
            Ok(true)
        );
        assert_eq!(
            remote.create_limited_cvar("there", "3", "1", "9", CvarFlags::ROM),
            Ok(false)
        );

        assert_eq!(server.cvar("there"), Ok(Some("7".to_owned())));
        assert_eq!(server.cvar_flags_of("new"), Some(CvarFlags::ARCHIVE));
        assert_eq!(server.cvar_flags_of("limited"), Some(CvarFlags::ROM));
        assert_eq!(
            server.cvar_limits_of("there"),
            Some(("1".to_owned(), "9".to_owned()))
        );
    }

    #[test]
    fn a_plugin_acts_on_players_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_player(PlayerInfo::new(
                    ClientId::new(1),
                    "^2bob",
                    76_561_198_000_000_001,
                    Team::Red,
                ))
                .with_permission(ClientId::new(1), 3),
        );
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.permission(ClientId::new(1)), Some(3));
        assert_eq!(remote.permission(ClientId::new(9)), None);
        assert_eq!(
            remote.send_server_command(ClientId::new(1), "playSound a.wav"),
            Ok(())
        );
        assert_eq!(
            remote.send_server_command(ClientId::new(9), "playSound a.wav"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(
            server.server_commands(),
            [(ClientId::new(1), "playSound a.wav".to_owned())]
        );
        assert_eq!(remote.configstring(660), Ok(String::new()));
        assert_eq!(remote.set_configstring(660, r"n\bob\cn\ab"), Ok(()));
        assert_eq!(remote.configstring(660), Ok(r"n\bob\cn\ab".to_owned()));
        assert_eq!(remote.set_player_name(ClientId::new(1), "^1bob"), Ok(()));
        assert_eq!(
            remote.set_player_name(ClientId::new(9), "^1bob"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(server.renames(), [(ClientId::new(1), "^1bob".to_owned())]);
        assert_eq!(
            remote.change_player(ClientId::new(1), PlayerChange::Noclip(true)),
            Ok(())
        );
        assert_eq!(
            remote.change_player(ClientId::new(9), PlayerChange::Spawn),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(remote.client_command(ClientId::new(1), "say hi"), Ok(()));
        assert_eq!(
            remote.client_command(ClientId::new(9), "say hi"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(remote.kick(ClientId::new(1), "bye"), Ok(()));
        assert_eq!(
            remote.kick(ClientId::new(1), "bye"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(
            remote.local_time(1_700_000_000),
            Ok("2023-11-14 22:13:20".to_owned())
        );
        assert_eq!(remote.unix_time(), 1_700_000_000.0);

        assert_eq!(
            server.changes(),
            [(ClientId::new(1), PlayerChange::Noclip(true))]
        );
        assert_eq!(server.kicks(), [(ClientId::new(1), "bye".to_owned())]);
        assert_eq!(
            server.client_commands(),
            [(ClientId::new(1), "say hi".to_owned())]
        );
    }

    #[test]
    fn a_plugin_uses_the_database_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_text("a", "one")
                .with_member("s", "x"),
        );
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.get("a"), Ok(Some("one".to_owned())));
        assert_eq!(remote.get("none"), Ok(None));
        assert_eq!(remote.set("b", "two"), Ok(()));
        assert_eq!(remote.sadd("s", "y"), Ok(true));
        assert_eq!(remote.sadd("s", "y"), Ok(false));
        assert_eq!(
            remote.smembers("s"),
            Ok(vec!["x".to_owned(), "y".to_owned()])
        );
        assert_eq!(remote.srem("s", "x"), Ok(true));
        assert_eq!(remote.srem("s", "x"), Ok(false));
        assert_eq!(remote.del("a"), Ok(true));
        assert_eq!(remote.del("a"), Ok(false));

        assert_eq!(server.text("b"), Some("two".to_owned()));
    }

    #[test]
    fn a_plugin_uses_hashes_sorted_sets_and_keys_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_field("h", "a", "1")
                .with_scored("z", "late", 30.0),
        );
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.hget("h", "a"), Ok(Some("1".to_owned())));
        assert_eq!(remote.hget("h", "none"), Ok(None));
        assert_eq!(remote.hset("h", "b", "2"), Ok(true));
        assert_eq!(remote.hset("h", "b", "3"), Ok(false));
        assert_eq!(
            remote.hgetall("h"),
            Ok(vec![
                ("a".to_owned(), "1".to_owned()),
                ("b".to_owned(), "3".to_owned())
            ])
        );
        assert_eq!(remote.hdel("h", "a"), Ok(true));
        assert_eq!(remote.hdel("h", "a"), Ok(false));

        assert_eq!(remote.zadd("z", "early", 10.5), Ok(true));
        assert_eq!(remote.zadd("z", "early", 11.5), Ok(false));
        assert_eq!(remote.zcard("z"), Ok(2));
        assert_eq!(
            remote.zrange_by_score("z", f64::NEG_INFINITY, f64::INFINITY),
            Ok(vec![("early".to_owned(), 11.5), ("late".to_owned(), 30.0)])
        );
        assert_eq!(remote.zrem("z", "late"), Ok(true));
        assert_eq!(remote.zrem("z", "late"), Ok(false));

        assert_eq!(remote.exists("h"), Ok(true));
        assert_eq!(remote.exists("none"), Ok(false));
        let mut keys = remote.keys("?").unwrap_or_default();
        keys.sort();
        assert_eq!(keys, ["h", "z"]);

        assert_eq!(server.field("h", "b"), Some("3".to_owned()));
        assert_eq!(server.score("z", "early"), Some(11.5));
    }

    #[test]
    fn a_plugin_ranks_scores_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_scored("z", "low", 1.5)
                .with_scored("z", "high", 9.0),
        );
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(
            remote.zrange("z", 0, -1),
            Ok(vec![("low".to_owned(), 1.5), ("high".to_owned(), 9.0)])
        );
        assert_eq!(
            remote.zrevrange("z", 0, 0),
            Ok(vec![("high".to_owned(), 9.0)])
        );
        assert_eq!(remote.zscore("z", "low"), Ok(Some(1.5)));
        assert_eq!(remote.zscore("z", "none"), Ok(None));
        assert_eq!(remote.zincr_by("z", "low", 0.25), Ok(1.75));
        assert_eq!(remote.zincr_by("z", "new", 1.0), Ok(1.0));
        assert_eq!(remote.zrem_range_by_score("z", 0.0, 2.0), Ok(2));
        assert_eq!(remote.zcard("z"), Ok(1));

        assert_eq!(server.score("z", "high"), Some(9.0));
    }

    #[test]
    fn a_plugin_counts_and_reads_many_texts_through_the_table() {
        let server = Arc::new(
            MemoryHost::default()
                .with_text("a", "one")
                .with_member("s", "x"),
        );
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.incr_by("n", 5), Ok(5));
        assert_eq!(remote.incr_by("n", -2), Ok(3));
        assert_eq!(remote.incr_by("a", 1), Err(HostError::Database));
        assert_eq!(remote.set_nx("a", "two"), Ok(false));
        assert_eq!(remote.set_nx("b", "two"), Ok(true));
        assert_eq!(
            remote.mget(&["a", "none", "b", "n"]),
            Ok(vec![
                Some("one".to_owned()),
                None,
                Some("two".to_owned()),
                Some("3".to_owned())
            ])
        );
        assert_eq!(remote.mget(&[]), Ok(vec![]));
        assert_eq!(remote.sismember("s", "x"), Ok(true));
        assert_eq!(remote.sismember("s", "y"), Ok(false));
        assert_eq!(remote.hincr_by("h", "kills", 7), Ok(7));
        assert_eq!(remote.hincr_by("h", "kills", 1), Ok(8));

        assert_eq!(server.field("h", "kills"), Some("8".to_owned()));
    }

    #[test]
    fn a_plugin_uses_lists_through_the_table() {
        let server = Arc::new(MemoryHost::default().with_item("l", "b"));
        let table: &'static HostTable = host_table(server.clone(), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.lpush("l", "a"), Ok(2));
        assert_eq!(remote.rpush("l", "c"), Ok(3));
        assert_eq!(remote.llen("l"), Ok(3));
        assert_eq!(
            remote.lrange("l", 0, -1),
            Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
        assert_eq!(remote.lindex("l", 1), Ok(Some("b".to_owned())));
        assert_eq!(remote.lindex("l", 9), Ok(None));
        assert_eq!(
            remote.lrange_many(&["l", "none", "l"], 0, 1),
            Ok(vec![
                vec!["a".to_owned(), "b".to_owned()],
                vec![],
                vec!["a".to_owned(), "b".to_owned()]
            ])
        );
        assert_eq!(remote.lrange_many(&[], 0, -1), Ok(vec![]));
        assert_eq!(remote.ltrim("l", 0, 0), Ok(()));
        assert_eq!(remote.llen("none"), Ok(0));

        assert_eq!(server.list("l"), ["a"]);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads the clock of the system, which Miri does not allow"
    )]
    fn a_host_that_does_not_tell_the_time_reads_the_clock_through_the_table() {
        let table: &'static HostTable = host_table(Arc::new(NoDatabase), log);

        assert!(RemoteHost::new(table).unix_time() > 1_700_000_000.0);
    }

    #[test]
    fn a_host_without_a_database_answers_unavailable_through_the_table() {
        let table: &'static HostTable = host_table(Arc::new(NoDatabase), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.get("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.smembers("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.set("a", "1"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.exists("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.keys("*"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.hgetall("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.zcard("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.lpush("a", "x"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.llen("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.incr_by("a", 1), Err(HostError::EngineUnavailable));
        assert_eq!(remote.mget(&["a"]), Err(HostError::EngineUnavailable));
    }

    #[test]
    fn the_table_refuses_a_change_it_does_not_know_and_a_permission_without_a_place() {
        let server = Arc::new(MemoryHost::default().with_player(PlayerInfo::new(
            ClientId::new(1),
            "^2bob",
            1,
            Team::Red,
        )));
        let table: &'static HostTable = host_table(server, log);

        assert_eq!((table.change_player)(table.context, 1, 99, 0), UNAVAILABLE);
        assert_eq!(
            (table.permission)(table.context, 1, core::ptr::null_mut()),
            0
        );
        assert_eq!(
            (table.permission)(table.context, 9, core::ptr::null_mut()),
            NONE
        );
    }

    #[test]
    fn a_host_that_is_down_answers_with_errors() {
        let table: &'static HostTable = host_table(Arc::new(Down), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.cvar("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.set_cvar("a", "b"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.execute("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.print("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.broadcast("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.say("a"), Err(HostError::EngineUnavailable));
        assert_eq!(
            remote.tell(ClientId::new(1), "a"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            remote.center_print(ClientId::new(1), "a"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            remote.kick(ClientId::new(1), "a"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            remote.client_command(ClientId::new(1), "a"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(remote.local_time(0), Err(HostError::EngineUnavailable));
        assert_eq!(
            remote.change_player(ClientId::new(1), PlayerChange::Spawn),
            Err(HostError::NothingToChange)
        );
        assert_eq!(remote.permission(ClientId::new(1)), None);
        assert_eq!(
            remote.send_server_command(ClientId::new(1), "a"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(remote.get("k"), Err(HostError::Database));
        assert_eq!(remote.set("k", "v"), Err(HostError::Database));
        assert_eq!(remote.del("k"), Err(HostError::Database));
        assert_eq!(remote.sadd("k", "m"), Err(HostError::Database));
        assert_eq!(remote.srem("k", "m"), Err(HostError::Database));
        assert_eq!(remote.smembers("k"), Err(HostError::Database));
        assert_eq!(remote.exists("k"), Err(HostError::Database));
        assert_eq!(remote.keys("*"), Err(HostError::Database));
        assert_eq!(remote.hget("k", "f"), Err(HostError::Database));
        assert_eq!(remote.hset("k", "f", "v"), Err(HostError::Database));
        assert_eq!(remote.hdel("k", "f"), Err(HostError::Database));
        assert_eq!(remote.hgetall("k"), Err(HostError::Database));
        assert_eq!(remote.zadd("k", "m", 1.0), Err(HostError::Database));
        assert_eq!(remote.zrem("k", "m"), Err(HostError::Database));
        assert_eq!(
            remote.zrange_by_score("k", 0.0, 1.0),
            Err(HostError::Database)
        );
        assert_eq!(remote.zcard("k"), Err(HostError::Database));
        assert_eq!(remote.zincr_by("k", "m", 1.0), Err(HostError::Database));
        assert_eq!(remote.zrange("k", 0, -1), Err(HostError::Database));
        assert_eq!(remote.zrevrange("k", 0, -1), Err(HostError::Database));
        assert_eq!(remote.zscore("k", "m"), Err(HostError::Database));
        assert_eq!(
            remote.zrem_range_by_score("k", 0.0, 1.0),
            Err(HostError::Database)
        );
        assert_eq!(remote.set_nx("k", "v"), Err(HostError::Database));
        assert_eq!(remote.mget(&["k"]), Err(HostError::Database));
        assert_eq!(remote.incr_by("k", 1), Err(HostError::Database));
        assert_eq!(remote.sismember("k", "m"), Err(HostError::Database));
        assert_eq!(remote.hincr_by("k", "f", 1), Err(HostError::Database));
        assert_eq!(remote.lpush("k", "x"), Err(HostError::Database));
        assert_eq!(remote.rpush("k", "x"), Err(HostError::Database));
        assert_eq!(remote.lrange("k", 0, -1), Err(HostError::Database));
        assert_eq!(remote.lindex("k", 0), Err(HostError::Database));
        assert_eq!(remote.lrange_many(&["k"], 0, -1), Err(HostError::Database));
        assert_eq!(remote.llen("k"), Err(HostError::Database));
        assert_eq!(remote.ltrim("k", 0, 1), Err(HostError::Database));
        assert_eq!(remote.player(ClientId::new(1)), None);
        assert_eq!(remote.players(), []);
        assert_eq!(
            remote
                .register_command(
                    CommandSpec::new(["a"]),
                    Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
                )
                .map(|_| ()),
            Err(CommandError::Failed)
        );
        assert!(!remote.unregister_command(CommandId::new(1)));
    }

    #[test]
    fn the_state_of_a_player_crosses_the_table_with_all_its_values() {
        let mut state = PlayerState::new();
        state.frozen = true;
        state.health = 80;
        state.armor = 25;
        state.weapon = Some(Weapon::RocketLauncher);
        state.connection_state = ConnectionState::Primed;
        state.privilege = PrivilegeLevel::Admin;
        state.position = [1.5, -2.5, 3.0];
        state.velocity = [0.5, 0.0, -9.75];
        state.score = 12;
        state.kills = 7;
        state.deaths = 3;
        state.damage_dealt = 900;
        state.damage_taken = 400;
        state.time_on_team = 61_000;
        state.ping = 33;
        state.weapons[4] = true;
        state.weapons[6] = true;
        state.ammo[4] = 25;
        state.powerups = Powerups::from_array([30_000, 0, 5_000, 0, 0, 1_000]);
        state.holdable = Some(Holdable::Teleporter);
        state.flight = Flight::from_array([16_000, 16_000, 800, 200]);
        let host = Arc::new(MemoryHost::default().with_player_state(ClientId::new(2), state));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(remote.player_state(ClientId::new(2)), Some(state));
        assert_eq!(remote.player_state(ClientId::new(3)), None);
    }

    #[test]
    fn a_dead_player_crosses_the_table_as_dead() {
        let mut state = PlayerState::new();
        state.alive = false;
        let host = Arc::new(MemoryHost::default().with_player_state(ClientId::new(1), state));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(
            remote
                .player_state(ClientId::new(1))
                .map(|state| state.alive),
            Some(false)
        );
        assert_eq!(
            RemoteHost::new(host_table(Arc::new(Down), log)).player_state(ClientId::new(1)),
            None
        );
    }

    #[test]
    fn the_game_crosses_the_table_with_all_its_values() {
        let mut game = GameInfo::new("campgrounds", "ca");
        game.state = Some(GameState::InProgress);
        game.round_state = Some(RoundState::RoundBegun);
        game.red_score = 7;
        game.blue_score = 3;
        game.timelimit = 15;
        game.fraglimit = 50;
        game.roundlimit = 10;
        game.roundtimelimit = 120;
        game.scorelimit = 150;
        game.capturelimit = 8;
        game.teamsize = 4;
        game.maxclients = 16;
        let host = Arc::new(MemoryHost::default().with_game(game.clone()));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(remote.game(), Some(game));
    }

    #[test]
    fn the_recorder_of_the_matches_crosses_the_table() {
        let current = RecordedDemo::new("20260101_100000_aerowalk", 2_097_152)
            .with_match_played(true)
            .with_players(6)
            .with_request(DemoRequest::automatic("afk"));
        let older = RecordedDemo::new("20251231_220000_hellsgate", 1024);
        let host = Arc::new(MemoryHost::default().with_demos(
            DemoStatus::new(DemoState::Recording, Some(current.clone())),
            &[older.clone(), current.clone()],
        ));
        let remote = RemoteHost::new(host_table(host.clone(), log));

        assert_eq!(
            remote.demo_status(),
            DemoStatus::new(DemoState::Recording, Some(current.clone()))
        );
        assert_eq!(remote.recordings(), Ok(vec![older, current.clone()]));
        assert_eq!(
            remote.request_demo(Some(42), "nice"),
            Ok(Some(current.clone()))
        );
        assert_eq!(remote.request_demo(None, ""), Ok(Some(current)));
        assert_eq!(
            host.demo_requests(),
            [(Some(42), "nice".to_owned()), (None, String::new())]
        );
    }

    #[test]
    fn the_maps_of_the_server_cross_the_table() {
        let maps = vec![
            crate::MapEntry::new("campgrounds", "The Camping Grounds"),
            crate::MapEntry::new("duel", "Duel").with_arena_name("Duel North"),
        ];
        let host = Arc::new(MemoryHost::default().with_maps(&maps, &["ca", "duel"]));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(remote.votable_maps(), maps);
        assert_eq!(remote.factory_ids(), ["ca", "duel"]);
    }

    #[test]
    fn the_plugins_of_the_server_cross_the_table() {
        let host = Arc::new(
            MemoryHost::default()
                .with_plugins(&["essentials", "ban"])
                .with_plugin_failure("broken", "PluginLoadError - it is broken"),
        );
        let remote = RemoteHost::new(host_table(host.clone(), log));

        assert_eq!(remote.loaded_plugins(), ["essentials", "ban"]);
        assert_eq!(remote.load_plugin("workshop"), Ok(()));
        assert_eq!(remote.unload_plugin("ban"), Ok(()));
        assert_eq!(remote.reload_plugin("essentials"), Ok(()));
        assert_eq!(remote.load_preset_plugins(), Ok(()));
        assert_eq!(
            remote.load_plugin("broken"),
            Err(crate::PluginError::new("PluginLoadError - it is broken"))
        );
        assert_eq!(remote.loaded_plugins(), ["essentials", "workshop"]);
        assert_eq!(
            host.plugin_actions(),
            [
                "load workshop",
                "unload ban",
                "reload essentials",
                "load_preset ",
                "load broken"
            ]
        );
    }

    #[test]
    fn a_host_without_maps_has_none_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(MemoryHost::default()), log));

        assert_eq!(remote.votable_maps(), Vec::new());
        assert_eq!(remote.factory_ids(), Vec::<String>::new());
    }

    #[test]
    fn a_host_without_a_recorder_has_nothing_to_keep_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(MemoryHost::default()), log));

        assert_eq!(remote.demo_status(), DemoStatus::unavailable());
        assert_eq!(remote.recordings(), Ok(Vec::new()));
        assert_eq!(remote.request_demo(Some(1), "x"), Ok(None));
    }

    #[test]
    fn the_workshop_items_cross_the_table() {
        let host = Arc::new(MemoryHost::default().with_workshop_items(&[7, 1_234_567_890_123]));
        let remote = RemoteHost::new(host_table(host.clone(), log));

        assert_eq!(remote.workshop_items(), Ok(vec![7, 1_234_567_890_123]));
        assert_eq!(remote.set_workshop_items(&[3, 4]), Ok(()));
        assert_eq!(host.workshop_items(), Ok(vec![3, 4]));
        assert_eq!(remote.set_workshop_items(&[]), Ok(()));
        assert_eq!(remote.workshop_items(), Ok(Vec::new()));
    }

    #[test]
    fn a_host_without_a_game_engine_has_no_workshop_items_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(remote.workshop_items(), Err(HostError::EngineUnavailable));
        assert_eq!(
            remote.set_workshop_items(&[1]),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn the_output_of_a_command_crosses_the_table() {
        let host = Arc::new(MemoryHost::default().with_output("cvarlist", "a 1\nb 2\n"));
        let remote = RemoteHost::new(host_table(host.clone(), log));

        assert_eq!(
            remote.execute_with_output("cvarlist"),
            Ok("a 1\nb 2\n".to_owned())
        );
        assert_eq!(remote.execute_with_output("quiet"), Ok(String::new()));
        assert_eq!(host.executed(), ["cvarlist", "quiet"]);
    }

    #[test]
    fn a_host_without_the_output_of_a_command_is_unavailable_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(
            remote.execute_with_output("cvarlist"),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn the_type_of_a_key_crosses_the_table() {
        let host = Arc::new(
            MemoryHost::default()
                .with_text("text", "a")
                .with_member("set", "a")
                .with_field("hash", "a", "b")
                .with_item("list", "a")
                .with_scored("sorted", "a", 1.0),
        );
        let remote = RemoteHost::new(host_table(host, log));

        for (key, kind) in [
            ("text", KeyType::Text),
            ("set", KeyType::Set),
            ("hash", KeyType::Hash),
            ("list", KeyType::List),
            ("sorted", KeyType::SortedSet),
            ("none", KeyType::Missing),
        ] {
            assert_eq!(remote.key_type(key), Ok(kind), "{key}");
        }
    }

    #[test]
    fn a_database_that_is_down_does_not_tell_the_type_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(remote.key_type("key"), Err(HostError::Database));
    }

    #[test]
    fn the_votes_cross_the_table() {
        let host = Arc::new(MemoryHost::default().with_vote(5, 2));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(remote.vote(), Some(VoteCount::new(5, 2)));
    }

    #[test]
    fn without_a_vote_there_are_no_votes_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(MemoryHost::default()), log));

        assert_eq!(remote.vote(), None);
    }

    #[test]
    fn forcing_a_vote_crosses_the_table_and_ends_the_vote() {
        let host = Arc::new(MemoryHost::default().with_vote(1, 1));
        let remote = RemoteHost::new(host_table(Arc::clone(&host) as Arc<dyn Host>, log));

        assert_eq!(remote.force_vote(true), Ok(true));
        assert_eq!(remote.force_vote(false), Ok(false));
        assert_eq!(host.forced_votes(), vec![true]);
        assert_eq!(remote.vote(), None);
    }

    #[test]
    fn a_host_that_cannot_end_a_vote_says_so_across_the_table() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(remote.force_vote(true), Err(HostError::EngineUnavailable));
    }

    #[test]
    fn a_game_without_states_crosses_the_table_without_them() {
        let host = Arc::new(MemoryHost::default().with_game(GameInfo::new("thunderstruck", "ffa")));
        let remote = RemoteHost::new(host_table(host, log));

        assert_eq!(
            remote.game().map(|game| (game.state, game.round_state)),
            Some((None, None))
        );
    }

    #[test]
    fn there_is_no_game_on_a_host_without_one() {
        let remote = RemoteHost::new(host_table(Arc::new(Down), log));

        assert_eq!(remote.game(), None);
        assert_eq!(
            RemoteHost::new(host_table(Arc::new(MemoryHost::default()), log)).game(),
            None
        );
    }

    #[test]
    fn a_command_is_removed_through_the_table() {
        let host = server();
        let table = host_table(host.clone(), log);
        let remote = RemoteHost::new(table);
        let id = remote
            .register_command(
                CommandSpec::new(["gone"]),
                Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done),
            )
            .expect("the command should register");

        assert_eq!(host.registered_commands().len(), 1);
        assert!(remote.unregister_command(id));
        assert!(!remote.unregister_command(id));
        assert_eq!(host.registered_commands().len(), 0);
        assert_eq!((table.unregister_command)(table.context, id.get()), NONE);
    }
}

#[cfg(test)]
mod event_bridge_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::{RemotePlugin, connect};
    use crate::abi::plugin::entry;
    use crate::abi::{EventRecord, HostTable, PASS, PluginTable, TextSink};
    use crate::events::{
        ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
        CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent,
        ItemEvent, KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent,
        RconEvent, RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent,
        TeamSwitchAttemptEvent, TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict,
        VoteCalledEvent, VoteEndedEvent, VoteEvent, VoteStartedEvent, WeaponFiredEvent,
    };
    use crate::host::Host;
    use crate::plugin::Plugin;
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, Team, TeamChoice};

    fn quiet(_level: i32, _text: &str) {}

    fn text_reaction(text: &str) -> TextVerdict {
        match text {
            "swallow" => TextVerdict::Swallow,
            "replace" => TextVerdict::Replace("changed".to_owned()),
            _ => TextVerdict::Pass,
        }
    }

    struct Recorder;

    impl Plugin for Recorder {
        fn name(&self) -> &str {
            "recorder"
        }

        fn frame(&self, host: &dyn Host) {
            let _ = host.print("frame");
        }

        fn client_loaded(&self, host: &dyn Host, event: &ClientEvent) {
            let _ = host.print(&format!("loaded {}", event.client_id));
        }

        fn client_spawn(&self, host: &dyn Host, event: &ClientEvent) {
            let _ = host.print(&format!("spawn {}", event.client_id));
        }

        fn kamikaze_use(&self, host: &dyn Host, event: &ClientEvent) {
            let _ = host.print(&format!("kamikaze_use {}", event.client_id));
        }

        fn kamikaze_explode(&self, host: &dyn Host, event: &KamikazeExplodeEvent) {
            let _ = host.print(&format!(
                "kamikaze_explode {} {}",
                event.client_id, event.on_demand
            ));
        }

        fn weapon_fired(&self, host: &dyn Host, event: &WeaponFiredEvent) {
            let _ = host.print(&format!("weapon {} {}", event.client_id, event.weapon));
        }

        fn objective(&self, host: &dyn Host, event: &ObjectiveEvent<'_>) {
            let _ = host.print(&format!(
                "objective {} {} {}",
                event.client_id, event.kind, event.count
            ));
        }

        fn medal(&self, host: &dyn Host, event: &MedalEvent<'_>) {
            let _ = host.print(&format!(
                "medal {} {} {}",
                event.client_id, event.medal, event.total
            ));
        }

        fn flag_status(&self, host: &dyn Host, event: &FlagStatusEvent) {
            let _ = host.print(&format!(
                "flag {:?} {} {:?}",
                event.team, event.status, event.carrier
            ));
        }

        fn cvar_changed(&self, host: &dyn Host, event: &CvarChangedEvent<'_>) {
            let _ = host.print(&format!(
                "cvar {} {} {}",
                event.name, event.old_value, event.new_value
            ));
        }

        fn item_pickup(&self, host: &dyn Host, event: &ItemEvent<'_>) {
            let _ = host.print(&format!(
                "pickup {} {} {}",
                event.client_id, event.entity_id, event.classname
            ));
        }

        fn item_touch(&self, host: &dyn Host, event: &ItemEvent<'_>) -> Verdict {
            let _ = host.print(&format!("touch {}", event.classname));
            if event.classname.contains("armor") {
                Verdict::Block
            } else {
                Verdict::Allow
            }
        }

        fn map_change_attempt(&self, host: &dyn Host, event: &MapChangeEvent<'_>) -> Verdict {
            let _ = host.print(&format!("map {} {:?}", event.map, event.factory));
            if event.map == "blocked" {
                Verdict::Block
            } else {
                Verdict::Allow
            }
        }

        fn catalog_ready(&self, host: &dyn Host) {
            let _ = host.print("catalog");
        }

        fn client_command(&self, _host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
            text_reaction(event.command)
        }

        fn server_command(&self, host: &dyn Host, event: &ServerCommandEvent<'_>) -> TextVerdict {
            let _ = host.print(&format!("server_command {:?}", event.client_id));
            text_reaction(event.command)
        }

        fn console_print(&self, _host: &dyn Host, event: &ConsolePrintEvent<'_>) -> TextVerdict {
            text_reaction(event.text)
        }

        fn set_configstring(&self, host: &dyn Host, event: &ConfigstringEvent<'_>) -> TextVerdict {
            let _ = host.print(&format!("configstring {}", event.index));
            text_reaction(event.value)
        }

        fn rcon(&self, host: &dyn Host, event: &RconEvent<'_>) {
            let _ = host.print(&format!("rcon {}", event.command));
        }

        fn vote_called(&self, host: &dyn Host, event: &VoteCalledEvent<'_>) -> Verdict {
            let _ = host.print(&format!(
                "vote_called {} {} {:?}",
                event.caller, event.vote, event.args
            ));
            if event.vote == "kick" {
                Verdict::Block
            } else {
                Verdict::Allow
            }
        }

        fn vote(&self, host: &dyn Host, event: &VoteEvent) -> Verdict {
            let _ = host.print(&format!("vote {} {}", event.client_id, event.yes));
            if event.yes {
                Verdict::Allow
            } else {
                Verdict::Block
            }
        }

        fn team_switch_attempt(&self, host: &dyn Host, event: &TeamSwitchAttemptEvent) -> Verdict {
            let _ = host.print(&format!(
                "team_switch_attempt {} {:?} {:?}",
                event.client_id, event.current, event.target
            ));
            if event.target == TeamChoice::Team(Team::Spectator) {
                Verdict::Block
            } else {
                Verdict::Allow
            }
        }

        fn userinfo(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
            let _ = host.print(&format!("userinfo {} {}", event.client_id, event.changed));
            if event.pairs().any(|(key, _)| key == "model") {
                TextVerdict::Swallow
            } else if event.pairs().any(|(key, _)| key == "name") {
                TextVerdict::Replace(r"\name\^1Anna".to_owned())
            } else {
                TextVerdict::Pass
            }
        }

        fn vote_started(&self, host: &dyn Host, event: &VoteStartedEvent<'_>) {
            let _ = host.print(&format!(
                "vote_started {:?} {} {:?}",
                event.caller, event.vote, event.args
            ));
        }

        fn vote_ended(&self, host: &dyn Host, event: &VoteEndedEvent<'_>) {
            let _ = host.print(&format!(
                "vote_ended {} {:?} {} {} {}",
                event.vote, event.args, event.yes_votes, event.no_votes, event.passed
            ));
        }

        fn game_countdown(&self, host: &dyn Host) {
            let _ = host.print("game_countdown");
        }

        fn round_countdown(&self, host: &dyn Host, event: &RoundEvent) {
            let _ = host.print(&format!("round_countdown {}", event.round));
        }

        fn round_start(&self, host: &dyn Host, event: &RoundEvent) {
            let _ = host.print(&format!("round_start {}", event.round));
        }

        fn map(&self, host: &dyn Host, event: &MapEvent<'_>) {
            let _ = host.print(&format!("map {} {:?}", event.map, event.factory));
        }

        fn game_start(&self, host: &dyn Host, event: &GameStartEvent<'_>) {
            let _ = host.print(&format!(
                "game_start {} {} {}",
                event.map, event.factory, event.json
            ));
        }

        fn round_end(&self, host: &dyn Host, event: &RoundEndEvent<'_>) {
            let _ = host.print(&format!(
                "round_end {} {:?} {}",
                event.round, event.team_won, event.json
            ));
        }

        fn game_end(&self, host: &dyn Host, event: &GameEndEvent<'_>) {
            let _ = host.print(&format!(
                "game_end {} {} {} {}",
                event.aborted, event.map, event.exit_message, event.json
            ));
        }

        fn team_switch(&self, host: &dyn Host, event: &TeamSwitchEvent) {
            let _ = host.print(&format!(
                "team_switch {} {:?} {:?}",
                event.client_id, event.old_team, event.new_team
            ));
        }

        fn stats(&self, host: &dyn Host, event: &StatsEvent<'_>) {
            let _ = host.print(&format!("stats {} {}", event.kind, event.json));
        }

        fn demo_finished(&self, host: &dyn Host, event: &DemoFinishedEvent<'_>) {
            let _ = host.print(&format!(
                "demo_finished {} {} {} {}",
                event.name, event.path, event.match_played, event.json
            ));
        }

        fn command(&self, host: &dyn Host, event: &CommandEvent<'_>) {
            let _ = host.print(&format!(
                "command {} {} {}",
                event.caller, event.name, event.message
            ));
        }
    }

    unsafe extern "C" fn recorder_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(Recorder)) }
    }

    struct FrameBoom;

    impl Plugin for FrameBoom {
        fn name(&self) -> &str {
            "frame_boom"
        }

        fn frame(&self, _host: &dyn Host) {
            panic!("in the frame")
        }

        fn client_spawn(&self, host: &dyn Host, event: &ClientEvent) {
            let _ = host.print(&format!("spawn {}", event.client_id));
        }
    }

    unsafe extern "C" fn frame_boom_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(FrameBoom)) }
    }

    fn connected() -> (Arc<MemoryHost>, RemotePlugin) {
        let server = Arc::new(MemoryHost::default());
        // SAFETY: `recorder_entry` keeps the contract of an entry point.
        let plugin = unsafe { connect(recorder_entry, server.clone(), quiet) }
            .expect("the recorder should connect");
        (server, plugin)
    }

    #[test]
    fn the_events_of_the_game_reach_the_library_with_what_they_hold() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();
        let id = ClientId::new(3);

        plugin.frame(&host);
        plugin.client_loaded(&host, &ClientEvent::new(id));
        plugin.client_spawn(&host, &ClientEvent::new(id));
        plugin.kamikaze_use(&host, &ClientEvent::new(id));
        plugin.kamikaze_explode(&host, &KamikazeExplodeEvent::new(id, true));
        plugin.kamikaze_explode(&host, &KamikazeExplodeEvent::new(id, false));
        plugin.weapon_fired(&host, &WeaponFiredEvent::new(id, 7));
        plugin.objective(&host, &ObjectiveEvent::new(id, "CAPTURE", 2));
        plugin.medal(&host, &MedalEvent::new(id, "EXCELLENT", 5));
        plugin.flag_status(&host, &FlagStatusEvent::new(Team::Blue, 1, Some(id)));
        plugin.flag_status(&host, &FlagStatusEvent::new(Team::Red, 0, None));
        plugin.cvar_changed(&host, &CvarChangedEvent::new("g_gravity", "800", "400"));
        plugin.item_pickup(&host, &ItemEvent::new(id, 90, "item_health"));
        plugin.catalog_ready(&host);
        plugin.rcon(&host, &RconEvent::new("status"));

        assert_eq!(
            server.printed(),
            [
                "frame",
                "loaded 3",
                "spawn 3",
                "kamikaze_use 3",
                "kamikaze_explode 3 true",
                "kamikaze_explode 3 false",
                "weapon 3 7",
                "objective 3 CAPTURE 2",
                "medal 3 EXCELLENT 5",
                "flag Blue 1 Some(ClientId(3))",
                "flag Red 0 None",
                "cvar g_gravity 800 400",
                "pickup 3 90 item_health",
                "catalog",
                "rcon status",
            ]
        );
        assert!(!plugin.is_stopped());
    }

    #[test]
    fn a_plugin_can_stop_an_item_and_a_map_change() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();
        let id = ClientId::new(1);

        let armor = plugin.item_touch(&host, &ItemEvent::new(id, 5, "item_armor_body"));
        let health = plugin.item_touch(&host, &ItemEvent::new(id, 6, "item_health"));
        let refused = plugin.map_change_attempt(&host, &MapChangeEvent::new("blocked", None));
        let allowed =
            plugin.map_change_attempt(&host, &MapChangeEvent::new("campgrounds", Some("ca")));

        assert_eq!(
            (armor, health, refused, allowed),
            (
                Verdict::Block,
                Verdict::Allow,
                Verdict::Block,
                Verdict::Allow
            )
        );
        assert_eq!(
            server.printed(),
            [
                "touch item_armor_body",
                "touch item_health",
                "map blocked None",
                "map campgrounds Some(\"ca\")",
            ]
        );
    }

    #[test]
    fn the_derived_events_reach_the_library_with_what_they_hold() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();
        let id = ClientId::new(4);

        plugin.vote_started(
            &host,
            &VoteStartedEvent::new(Some(id), "map", "campgrounds ca"),
        );
        plugin.vote_started(&host, &VoteStartedEvent::new(None, "shuffle", ""));
        plugin.vote_ended(
            &host,
            &VoteEndedEvent::new("map", "campgrounds ca", 7, 2, true),
        );
        plugin.game_countdown(&host);
        plugin.round_countdown(&host, &RoundEvent::new(2));
        plugin.round_start(&host, &RoundEvent::new(2));
        plugin.map(&host, &MapEvent::new("campgrounds", "ca"));

        assert_eq!(
            server.printed(),
            [
                "vote_started Some(ClientId(4)) map \"campgrounds ca\"",
                "vote_started None shuffle \"\"",
                "vote_ended map \"campgrounds ca\" 7 2 true",
                "game_countdown",
                "round_countdown 2",
                "round_start 2",
                "map campgrounds \"ca\"",
            ]
        );
        assert!(!plugin.is_stopped());
    }

    #[test]
    fn the_stats_events_reach_the_library_with_what_they_hold() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();

        plugin.game_start(
            &host,
            &GameStartEvent::new("campgrounds", "ca", r#"{"A":1}"#),
        );
        plugin.round_end(&host, &RoundEndEvent::new(2, Some(Team::Blue), "{}"));
        plugin.round_end(&host, &RoundEndEvent::new(3, None, "{}"));
        plugin.game_end(&host, &GameEndEvent::new(true, "campgrounds", "done", "{}"));
        plugin.team_switch(
            &host,
            &TeamSwitchEvent::new(ClientId::new(4), Team::Spectator, Team::Red),
        );
        plugin.stats(
            &host,
            &StatsEvent::new("PLAYER_MEDAL", r#"{"TYPE":"PLAYER_MEDAL"}"#),
        );
        plugin.demo_finished(
            &host,
            &DemoFinishedEvent::new("ca-1", "/demos/ca-1.sqx", true, r#"{"size":9}"#),
        );
        plugin.command(
            &host,
            &CommandEvent::new(ClientId::new(5), "kills", "!KILLS now"),
        );

        assert_eq!(
            server.printed(),
            [
                r#"game_start campgrounds ca {"A":1}"#,
                "round_end 2 Some(Blue) {}",
                "round_end 3 None {}",
                "game_end true campgrounds done {}",
                "team_switch 4 Spectator Red",
                r#"stats PLAYER_MEDAL {"TYPE":"PLAYER_MEDAL"}"#,
                r#"demo_finished ca-1 /demos/ca-1.sqx true {"size":9}"#,
                "command 5 kills !KILLS now",
            ]
        );
        assert!(!plugin.is_stopped());
    }

    #[test]
    fn a_plugin_can_stop_a_vote_call_a_vote_a_team_switch_and_a_userinfo_change() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();
        let id = ClientId::new(1);
        let attempt = |target| {
            plugin.team_switch_attempt(&host, &TeamSwitchAttemptEvent::new(id, Team::Red, target))
        };

        let kick = plugin.vote_called(&host, &VoteCalledEvent::new(id, "kick", "Anna"));
        let map = plugin.vote_called(&host, &VoteCalledEvent::new(id, "map", ""));
        let no = plugin.vote(&host, &VoteEvent::new(id, false));
        let yes = plugin.vote(&host, &VoteEvent::new(id, true));
        let spectate = attempt(TeamChoice::Team(Team::Spectator));
        let any = attempt(TeamChoice::Any);
        let model = plugin.userinfo(&host, &UserinfoEvent::new(id, "\\model\\sarge"));
        let name = plugin.userinfo(&host, &UserinfoEvent::new(id, "\\name\\Anna"));

        assert_eq!(
            (kick, map, no, yes, spectate, any, model, name),
            (
                Verdict::Block,
                Verdict::Allow,
                Verdict::Block,
                Verdict::Allow,
                Verdict::Block,
                Verdict::Allow,
                TextVerdict::Swallow,
                TextVerdict::Replace(r"\name\^1Anna".to_owned())
            )
        );
        assert_eq!(
            server.printed(),
            [
                "vote_called 1 kick \"Anna\"",
                "vote_called 1 map \"\"",
                "vote 1 false",
                "vote 1 true",
                "team_switch_attempt 1 Red Team(Spectator)",
                "team_switch_attempt 1 Red Any",
                "userinfo 1 \\model\\sarge",
                "userinfo 1 \\name\\Anna",
            ]
        );
    }

    #[test]
    fn a_plugin_can_drop_or_replace_a_text() {
        let (server, plugin) = connected();
        let host = MemoryHost::default();
        let id = ClientId::new(2);

        let command = |text| plugin.client_command(&host, &ClientCommandEvent::new(id, text));
        let console = |text| plugin.console_print(&host, &ConsolePrintEvent::new(text));
        let configstring =
            |text| plugin.set_configstring(&host, &ConfigstringEvent::new(660, text));
        let to_all = |text| plugin.server_command(&host, &ServerCommandEvent::new(None, text));
        let to_one = |text| plugin.server_command(&host, &ServerCommandEvent::new(Some(id), text));

        assert_eq!(command("swallow"), TextVerdict::Swallow);
        assert_eq!(
            command("replace"),
            TextVerdict::Replace("changed".to_owned())
        );
        assert_eq!(command("other"), TextVerdict::Pass);
        assert_eq!(console("swallow"), TextVerdict::Swallow);
        assert_eq!(
            console("replace"),
            TextVerdict::Replace("changed".to_owned())
        );
        assert_eq!(
            configstring("replace"),
            TextVerdict::Replace("changed".to_owned())
        );
        assert_eq!(configstring("other"), TextVerdict::Pass);
        assert_eq!(
            to_all("replace"),
            TextVerdict::Replace("changed".to_owned())
        );
        assert_eq!(to_one("swallow"), TextVerdict::Swallow);
        assert_eq!(
            server.printed(),
            [
                "configstring 660",
                "configstring 660",
                "server_command None",
                "server_command Some(ClientId(2))",
            ]
        );
    }

    #[test]
    fn a_panic_in_a_frame_stops_the_plugin() {
        let server = Arc::new(MemoryHost::default());
        // SAFETY: `frame_boom_entry` keeps the contract of an entry point.
        let plugin = unsafe { connect(frame_boom_entry, server.clone(), quiet) }
            .expect("frame_boom should connect");
        let host = MemoryHost::default();

        plugin.frame(&host);
        plugin.client_spawn(&host, &ClientEvent::new(ClientId::new(1)));

        assert!(plugin.is_stopped());
        assert_eq!(server.printed(), Vec::<String>::new());
    }

    #[test]
    fn an_event_that_the_library_does_not_know_passes() {
        let (_server, plugin) = connected();
        let record = EventRecord::of(9999);
        let mut text = String::new();

        let code = (plugin.table.event)(
            plugin.table.state,
            &raw const record,
            TextSink::appending_to(&mut text),
        );

        assert_eq!((code, text.as_str()), (PASS, ""));
    }
}
