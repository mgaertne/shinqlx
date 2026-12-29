//! The binary interface between the server and a plugin that is loaded from a library.
//!
//! A library has its own copy of the standard library and its own allocator, so no Rust type and no
//! owned memory may cross the border. Everything that does is plain data: numbers, texts as a pointer
//! and a length that are valid for the one call that gets them, and function pointers. Whoever
//! returns a text hands it to a [`TextSink`] of the caller, which copies it into memory of its own.
//!
//! Plugin authors do not use this module directly: [`export_plugin!`](crate::export_plugin) builds
//! the entry point of a library, and the server loads it with [`host::connect`].

use core::ffi::c_void;
use core::slice;

use crate::command::{Channel, Priority};
use crate::plugin::{ClientKind, DeathKind, GameStart};
use crate::types::{
    ChatScope, ConnectionState, Flight, GameInfo, GameState, Holdable, MeansOfDeath, PlayerChange,
    PlayerState, Powerups, PrivilegeLevel, RoundState, Team, Weapon,
};

pub mod host;
pub mod plugin;

/// The version of the interface. A library that was built for another version is not loaded.
pub const ABI_VERSION: u32 = 6;

/// The name of the function that a library exports to hand its plugin to the server.
pub const ENTRY_SYMBOL: &str = "shinqlx_plugin_entry";

/// The call asked for something that does not exist, for example a cvar that is not set.
pub const NONE: i32 = 1;
/// The engine is not available, so nothing was read or done.
pub const UNAVAILABLE: i32 = -1;
/// The player is as the change wants it already, or has nothing the change could act on.
pub const NOTHING_TO_CHANGE: i32 = 4;
/// The call named something of another kind than it wants, an entity that is no item for example.
pub const INVALID_ARGUMENT: i32 = 5;
/// The plugin panicked in the call.
pub const PANICKED: i32 = -2;
/// The database did not answer, or refused the command.
pub const DATABASE: i32 = -3;
/// The entry point of a library refuses a table of another version of the interface.
pub const VERSION_MISMATCH: i32 = 2;

/// The changes of an entity as the numbers that cross the border.
pub mod entity_change {
    /// Frees the entity.
    pub const FREE: i32 = 0;
    /// Moves the entity; the text holds the three coordinates, divided by blanks.
    pub const MOVE: i32 = 1;
    /// Replaces the item; the text holds the number of the new item.
    pub const REPLACE_ITEM: i32 = 2;
}

/// The things done to the whole world of the game, as the numbers that cross the border.
pub mod world {
    /// Frees all items that players dropped.
    pub const REMOVE_DROPPED_ITEMS: i32 = 0;
    /// Frees the timers of the kamikazes.
    pub const DESTROY_KAMIKAZE_TIMERS: i32 = 1;
    /// Sets the respawn time of the weapons; the number is the time in milliseconds.
    pub const WEAPON_RESPAWN_TIME: i32 = 2;
}

/// The levels of a log line, as the numbers that cross the border.
pub mod level {
    /// A failure.
    pub const ERROR: i32 = 0;
    /// Something that is wrong, but the server goes on.
    pub const WARN: i32 = 1;
    /// Something that is good to know.
    pub const INFO: i32 = 2;
    /// Something for the one who looks for a problem.
    pub const DEBUG: i32 = 3;
}

/// A text that is borrowed for the duration of one call.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Text {
    ptr: *const u8,
    len: usize,
}

impl Text {
    /// Borrows the text.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            ptr: text.as_ptr(),
            len: text.len(),
        }
    }

    /// The text, or an empty one if it is not valid UTF-8.
    ///
    /// # Safety
    ///
    /// The pointer and the length must describe memory that is valid for `'a`, as when the text was
    /// made with [`Text::new`] from a `&'a str` or received in a call that is still running.
    #[must_use]
    pub unsafe fn as_str<'a>(self) -> &'a str {
        if self.ptr.is_null() {
            return "";
        }
        // SAFETY: the caller promises that the memory is valid for `'a`.
        let bytes = unsafe { slice::from_raw_parts(self.ptr, self.len) };
        str::from_utf8(bytes).unwrap_or("")
    }
}

/// Where a call puts a text it returns: the caller copies it into memory of its own.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TextSink {
    data: *mut c_void,
    push: extern "C" fn(*mut c_void, Text),
}

impl TextSink {
    /// A sink that appends to the string, for as long as the borrow lasts.
    pub fn appending_to(out: &mut String) -> Self {
        extern "C" fn push(data: *mut c_void, text: Text) {
            // SAFETY: `data` comes from `appending_to` and the string outlives the call.
            let out = unsafe { &mut *data.cast::<String>() };
            // SAFETY: the text is valid during the call that pushes it.
            out.push_str(unsafe { text.as_str() });
        }
        Self {
            data: core::ptr::from_mut(out).cast(),
            push,
        }
    }

    /// A sink that keeps every text it is handed as an entry of its own, for as long as the borrow
    /// lasts.
    pub fn collecting_in(out: &mut Vec<String>) -> Self {
        extern "C" fn push(data: *mut c_void, text: Text) {
            // SAFETY: `data` comes from `collecting_in` and the vector outlives the call.
            let out = unsafe { &mut *data.cast::<Vec<String>>() };
            // SAFETY: the text is valid during the call that pushes it.
            out.push(unsafe { text.as_str() }.to_owned());
        }
        Self {
            data: core::ptr::from_mut(out).cast(),
            push,
        }
    }

    /// Hands the text to the caller.
    pub fn push(self, text: &str) {
        (self.push)(self.data, Text::new(text));
    }
}

/// A player as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PlayerRecord {
    /// The slot of the player.
    pub client_id: i32,
    /// The Steam ID of the player.
    pub steam_id: u64,
    /// The team, as [`team_code`] numbers it.
    pub team: i32,
    /// The name with its color codes.
    pub name: Text,
    /// The IP address of the client without its port.
    pub ip: Text,
    /// `1` for a bot of the server, `0` for a player on the network.
    pub is_bot: i32,
}

/// Where a call puts the players it returns.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PlayerSink {
    data: *mut c_void,
    push: extern "C" fn(*mut c_void, *const PlayerRecord),
}

impl PlayerSink {
    /// A sink that collects the players, for as long as the borrow lasts.
    pub fn collecting_in(out: &mut Vec<crate::types::PlayerInfo>) -> Self {
        extern "C" fn push(data: *mut c_void, record: *const PlayerRecord) {
            // SAFETY: `data` comes from `collecting_in` and the vector outlives the call.
            let out = unsafe { &mut *data.cast::<Vec<crate::types::PlayerInfo>>() };
            // SAFETY: the record is valid during the call that pushes it.
            let Some(record) = (unsafe { record.as_ref() }) else {
                return;
            };
            let player = crate::types::PlayerInfo::new(
                crate::types::ClientId::new(record.client_id),
                // SAFETY: the name is valid during the call that pushes it.
                unsafe { record.name.as_str() },
                record.steam_id,
                team_from_code(record.team),
            )
            // SAFETY: the address is valid during the call that pushes it.
            .with_ip(unsafe { record.ip.as_str() });
            out.push(if record.is_bot == 0 {
                player
            } else {
                player.with_bot()
            });
        }
        Self {
            data: core::ptr::from_mut(out).cast(),
            push,
        }
    }

    /// Hands the player to the caller.
    pub fn push(self, record: &PlayerRecord) {
        (self.push)(self.data, record);
    }
}

/// The running game as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GameRecord {
    /// How far the game is, as [`game_state_code`] numbers it.
    pub state: i32,
    /// Where the round is, as [`round_state_code`] numbers it.
    pub round_state: i32,
    /// The score of the red team.
    pub red_score: i32,
    /// The score of the blue team.
    pub blue_score: i32,
    /// The time limit in minutes.
    pub timelimit: i32,
    /// The frag limit.
    pub fraglimit: i32,
    /// The number of rounds.
    pub roundlimit: i32,
    /// The time limit of a round in seconds.
    pub roundtimelimit: i32,
    /// The score limit.
    pub scorelimit: i32,
    /// The capture limit.
    pub capturelimit: i32,
    /// The size of a team.
    pub teamsize: i32,
    /// The number of slots on the server.
    pub maxclients: i32,
    /// The short name of the map.
    pub map: Text,
    /// The short name of the factory.
    pub factory: Text,
}

/// Where a call puts the game it returns.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GameSink {
    data: *mut c_void,
    push: extern "C" fn(*mut c_void, *const GameRecord),
}

impl GameSink {
    /// A sink that keeps the game, for as long as the borrow lasts.
    pub fn storing_in(out: &mut Option<GameInfo>) -> Self {
        extern "C" fn push(data: *mut c_void, record: *const GameRecord) {
            // SAFETY: `data` comes from `storing_in` and the option outlives the call.
            let out = unsafe { &mut *data.cast::<Option<GameInfo>>() };
            // SAFETY: the record is valid during the call that pushes it.
            let Some(record) = (unsafe { record.as_ref() }) else {
                return;
            };
            // SAFETY: the texts are valid during the call that pushes them.
            let mut game = GameInfo::new(unsafe { record.map.as_str() }, unsafe {
                record.factory.as_str()
            });
            game.state = game_state_from_code(record.state);
            game.round_state = round_state_from_code(record.round_state);
            game.red_score = record.red_score;
            game.blue_score = record.blue_score;
            game.timelimit = record.timelimit;
            game.fraglimit = record.fraglimit;
            game.roundlimit = record.roundlimit;
            game.roundtimelimit = record.roundtimelimit;
            game.scorelimit = record.scorelimit;
            game.capturelimit = record.capturelimit;
            game.teamsize = record.teamsize;
            game.maxclients = record.maxclients;
            *out = Some(game);
        }
        Self {
            data: core::ptr::from_mut(out).cast(),
            push,
        }
    }

    /// Hands the game to the caller.
    pub fn push(self, record: &GameRecord) {
        (self.push)(self.data, record);
    }
}

/// How a player is doing, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PlayerStateRecord {
    /// Whether the player is alive.
    pub alive: bool,
    /// Whether the player is frozen.
    pub frozen: bool,
    /// The health of the player.
    pub health: i32,
    /// The armor of the player.
    pub armor: i32,
    /// The weapon in use, as [`Weapon::number`] numbers it, `0` for none.
    pub weapon: i32,
    /// How far the player is connected, as [`ConnectionState::number`] numbers it.
    pub connection_state: i32,
    /// What the server lets the player do, as [`PrivilegeLevel::number`] numbers it.
    pub privilege: i32,
    /// Where the player is.
    pub position: [f32; 3],
    /// How fast the player moves.
    pub velocity: [f32; 3],
    /// The score of the player.
    pub score: i32,
    /// The kills of the player.
    pub kills: i32,
    /// The deaths of the player.
    pub deaths: i32,
    /// The damage the player dealt.
    pub damage_dealt: i32,
    /// The damage the player took.
    pub damage_taken: i32,
    /// How long the player has been on a team, in milliseconds.
    pub time_on_team: i32,
    /// The ping of the player in milliseconds.
    pub ping: i32,
    /// Which weapons the player holds, `1` or `0` for each in the order of [`Weapon::number`].
    pub weapons: [i32; 15],
    /// The ammo of the player for each weapon, in the order of [`Weapon::number`].
    pub ammo: [i32; 15],
    /// How long the powerups last, in the order of [`Powerups::to_array`].
    pub powerups: [i32; 6],
    /// The holdable item as [`Holdable::number`] numbers it, `0` for none.
    pub holdable: i32,
    /// The flight in the order of [`Flight::to_array`].
    pub flight: [i32; 4],
}

/// Where a call puts the state of a player it returns.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PlayerStateSink {
    data: *mut c_void,
    push: extern "C" fn(*mut c_void, *const PlayerStateRecord),
}

impl PlayerStateSink {
    /// A sink that keeps the state, for as long as the borrow lasts.
    pub fn storing_in(out: &mut Option<PlayerState>) -> Self {
        extern "C" fn push(data: *mut c_void, record: *const PlayerStateRecord) {
            // SAFETY: `data` comes from `storing_in` and the option outlives the call.
            let out = unsafe { &mut *data.cast::<Option<PlayerState>>() };
            // SAFETY: the record is valid during the call that pushes it.
            let Some(record) = (unsafe { record.as_ref() }) else {
                return;
            };
            let mut state = PlayerState::new();
            state.alive = record.alive;
            state.frozen = record.frozen;
            state.health = record.health;
            state.armor = record.armor;
            state.weapon = Weapon::from_number(record.weapon);
            state.connection_state =
                ConnectionState::from_number(record.connection_state).unwrap_or_default();
            state.privilege = PrivilegeLevel::from_number(record.privilege).unwrap_or_default();
            state.position = record.position;
            state.velocity = record.velocity;
            state.score = record.score;
            state.kills = record.kills;
            state.deaths = record.deaths;
            state.damage_dealt = record.damage_dealt;
            state.damage_taken = record.damage_taken;
            state.time_on_team = record.time_on_team;
            state.ping = record.ping;
            state.weapons = record.weapons.map(|held| held != 0);
            state.ammo = record.ammo;
            state.powerups = Powerups::from_array(record.powerups);
            state.holdable = Holdable::from_number(record.holdable);
            state.flight = Flight::from_array(record.flight);
            *out = Some(state);
        }
        Self {
            data: core::ptr::from_mut(out).cast(),
            push,
        }
    }

    /// Hands the state to the caller.
    pub fn push(self, record: &PlayerStateRecord) {
        (self.push)(self.data, record);
    }
}

/// What a command is called and where it runs, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SpecRecord {
    /// The name of the command and its aliases.
    pub names: *const Text,
    /// How many names there are.
    pub name_count: usize,
    /// The permission level a player needs.
    pub permission: i32,
    /// The channels the command runs in, as [`channel_code`] numbers them.
    pub channels: *const i32,
    /// How many channels there are.
    pub channel_count: usize,
    /// The channels the command does not run in.
    pub exclude_channels: *const i32,
    /// How many excluded channels there are.
    pub exclude_channel_count: usize,
    /// Whether a client command goes on to the game afterwards.
    pub client_cmd_pass: bool,
    /// The permission level a player needs to run it as a client command.
    pub client_cmd_perm: i32,
    /// Whether the name needs the command prefix.
    pub prefix: bool,
    /// The usage that is shown when the command answers with the outcome usage.
    pub usage: Text,
    /// The priority, as [`priority_code`] numbers it.
    pub priority: i32,
}

/// The code of a command and what belongs to it: the server calls `run` and `release`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HandlerRecord {
    /// What `run` and `release` get as their first argument.
    pub data: *mut c_void,
    /// Runs the command and returns the outcome as [`outcome_code`] numbers it, or [`PANICKED`].
    pub run: extern "C" fn(*mut c_void, *const CallRecord) -> i32,
    /// Frees `data`. Called once, when the server no longer needs the command.
    pub release: extern "C" fn(*mut c_void),
}

/// The ids as the text that crosses the table: the numbers separated by blanks.
pub(crate) fn join_ids(ids: &[u64]) -> String {
    ids.iter().map(u64::to_string).collect::<Vec<_>>().join(" ")
}

/// The ids in a text that [`join_ids`] made; what is no number is left out.
pub(crate) fn split_ids(text: &str) -> Vec<u64> {
    text.split_whitespace()
        .filter_map(|id| id.parse().ok())
        .collect()
}

/// What a command handler gets to know about a call.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CallRecord {
    /// The client that ran the command.
    pub caller: i32,
    /// Where it was typed, as [`channel_code`] numbers it.
    pub channel: i32,
    /// The words of the message, the name of the command first.
    pub words: *const Text,
    /// How many words there are.
    pub word_count: usize,
    /// What `reply` gets as its first argument.
    pub reply_context: *const c_void,
    /// Answers in the channel the command was typed in.
    pub reply: extern "C" fn(*const c_void, Text),
    /// Keeps the channel the command was typed in and gives its id, which `reply_to` and
    /// `drop_reply` of the host table take; it gets `reply_context`.
    pub keep_reply: extern "C" fn(*const c_void) -> u64,
}

/// The server as the library sees it: function pointers that all get `context` first.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HostTable {
    /// Must be [`ABI_VERSION`].
    pub abi_version: u32,
    /// What every function gets as its first argument.
    pub context: *const c_void,
    /// Writes a line to the log, at a [`level`].
    pub log: extern "C" fn(*const c_void, i32, Text),
    /// Reads a cvar: `0` and the value in the sink, [`NONE`] if there is no such cvar.
    pub cvar: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Sets a cvar.
    pub set_cvar: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Creates a cvar with the flags unless it exists: `0` if it was created, [`NONE`] if it
    /// existed.
    pub create_cvar: extern "C" fn(*const c_void, Text, Text, i32) -> i32,
    /// Creates a cvar with the value (after the name), the minimum, the maximum and the flags, or
    /// gives an existing one the limits: `0` if it was created, [`NONE`] if it existed.
    pub create_limited_cvar: extern "C" fn(*const c_void, Text, Text, Text, Text, i32) -> i32,
    /// Runs a command in the console of the server.
    pub execute: extern "C" fn(*const c_void, Text) -> i32,
    /// Runs a command in the console of the server and gives what the console printed meanwhile.
    pub execute_with_output: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Gives the status of the recorder of the matches as text.
    pub demo_status: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Gives the recordings as text, a line for each, the oldest first.
    pub recordings: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Asks to keep a recording and gives it as text: `0` if there is one, [`NONE`] if there is no
    /// recording to keep. The first argument is the SteamID of the requester, `0` for none.
    pub request_demo: extern "C" fn(*const c_void, u64, Text, TextSink) -> i32,
    /// Gives the maps a vote can name as text, a line for each: the name, the long name and the long
    /// names of the arenas, separated by tabs and unit separators.
    pub votable_maps: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Gives the ids of the factories as text, a line for each.
    pub factory_ids: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Changes the plugins: the second argument is `0` to load, `1` to unload and `2` to reload the
    /// plugin of the third argument, and `3` to load the plugins of `qlx_plugins`. Gives `0` on
    /// success, and [`UNAVAILABLE`] with the message of the plugin loader in the sink if it failed.
    pub change_plugin: extern "C" fn(*const c_void, u32, Text, TextSink) -> i32,
    /// Gives the names of the loaded plugins as text, a line for each.
    pub loaded_plugins: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Prints a text on the console of the server.
    pub print: extern "C" fn(*const c_void, Text) -> i32,
    /// Sends a server command to every client.
    pub broadcast: extern "C" fn(*const c_void, Text) -> i32,
    /// Says a message in the chat of everybody: `0`, or [`UNAVAILABLE`] if the engine is not there.
    pub say: extern "C" fn(*const c_void, Text) -> i32,
    /// Removes a client and shows it the reason: [`NONE`] if there is no client in the slot.
    pub kick: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Has the server run a command as if the client in the slot had typed it: [`NONE`] if there is
    /// no connected client in the slot.
    pub client_command: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Writes the Unix time now into the number behind the pointer: `0`.
    pub unix_time: extern "C" fn(*const c_void, *mut f64) -> i32,
    /// Writes the local time at a Unix time into the sink: `0`, or [`UNAVAILABLE`] if the time is out
    /// of range.
    pub local_time: extern "C" fn(*const c_void, i64, TextSink) -> i32,
    /// Changes the player in the slot as [`change`] numbers it, to the value: [`NONE`] if there is no
    /// player and [`NOTHING_TO_CHANGE`] if the player is as wanted.
    pub change_player: extern "C" fn(*const c_void, i32, i32, i32) -> i32,
    /// The same for the changes that take a list of numbers, which come as text with blanks
    /// between them.
    pub change_player_values: extern "C" fn(*const c_void, i32, i32, Text) -> i32,
    /// Writes the entities, a line for each: the number, the classname, the type, the position as
    /// three numbers and whether it is in use. The number says whether only those in use count: `0`
    /// or [`UNAVAILABLE`] without a game module.
    pub entities: extern "C" fn(*const c_void, i32, TextSink) -> i32,
    /// Changes the entity as [`entity_change`] numbers it, with the text that belongs to the change:
    /// `0`, [`NONE`] for an entity that is not in use, [`INVALID_ARGUMENT`], or [`UNAVAILABLE`].
    pub change_entity: extern "C" fn(*const c_void, i32, i32, Text) -> i32,
    /// Spawns an entity of a classname with keys, written as the key, a tab and the value, the
    /// pairs separated by unit separators, and writes the new entity like [`HostTable::entities`]:
    /// `0`, [`NONE`] if the game did not spawn one, [`INVALID_ARGUMENT`], or [`UNAVAILABLE`].
    pub spawn_entity: extern "C" fn(*const c_void, Text, Text, TextSink) -> i32,
    /// Writes the classnames of the items, a line for each: `0`, or [`UNAVAILABLE`].
    pub item_classnames: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Spawns the item with the number at the position: `0`, [`INVALID_ARGUMENT`] for a number that
    /// is no item, or [`UNAVAILABLE`].
    pub spawn_item: extern "C" fn(*const c_void, i32, i32, i32, i32) -> i32,
    /// Does what [`world`] numbers with the number: `0`, [`INVALID_ARGUMENT`], or [`UNAVAILABLE`].
    pub world_action: extern "C" fn(*const c_void, i32, i32) -> i32,
    /// Reads the permission level of a client into the number behind the pointer: [`NONE`] if the
    /// slot is free.
    pub permission: extern "C" fn(*const c_void, i32, *mut i32) -> i32,
    /// Reads the text at a key of the database into the sink: `0`, or [`NONE`] if there is none and
    /// [`DATABASE`] if the database does not answer.
    pub db_get: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Asks whether a key of the database exists, with a value of any type: `0`, [`NONE`] if there
    /// is none, or [`DATABASE`].
    pub db_exists: extern "C" fn(*const c_void, Text) -> i32,
    /// Stores a text at a key of the database: `0` or [`DATABASE`].
    pub db_set: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Stores a text at a key of the database only if the key does not exist: `0`, [`NONE`] if it
    /// did exist, or [`DATABASE`].
    pub db_set_nx: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Reads the texts at a number of keys of the database, given as a pointer and a count, into the
    /// sink, two texts for each key: `"1"` and the text where the key has one, `"0"` and an empty
    /// text where it has none. `0` or [`DATABASE`].
    pub db_mget: extern "C" fn(*const c_void, *const Text, usize, TextSink) -> i32,
    /// Adds a number to the whole number at a key of the database and writes the new number into the
    /// number behind the pointer: `0` or [`DATABASE`], also where the text is no whole number.
    pub db_incr_by: extern "C" fn(*const c_void, Text, i64, *mut i64) -> i32,
    /// Asks whether a text is a member of a set of the database: `0` for a member, [`NONE`] if it is
    /// none, or [`DATABASE`].
    pub db_sismember: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Adds a number to the whole number in a field of a hash of the database and writes the new
    /// number into the number behind the pointer: `0` or [`DATABASE`].
    pub db_hincr_by: extern "C" fn(*const c_void, Text, Text, i64, *mut i64) -> i32,
    /// Removes a key of the database: `0`, [`NONE`] if there was none, or [`DATABASE`].
    pub db_delete: extern "C" fn(*const c_void, Text) -> i32,
    /// Adds a member to a set of the database: `0`, [`NONE`] if it was a member already, or
    /// [`DATABASE`].
    pub db_sadd: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Removes a member from a set of the database: `0`, [`NONE`] if it was none, or [`DATABASE`].
    pub db_srem: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Reads the members of a set of the database, one text each, into the sink: `0` or
    /// [`DATABASE`].
    pub db_smembers: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Reads the keys of the database that match a glob pattern, one text each, into the sink: `0` or
    /// [`DATABASE`].
    pub db_keys: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Reads the type of the value at a key as the name Redis gives it (`none`, `string`, `list`,
    /// `set`, `zset`, `hash`): `0` and the name in the sink.
    pub db_type: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Reads the text of a field of a hash of the database into the sink: `0`, or [`NONE`] if there
    /// is none and [`DATABASE`] if the database does not answer.
    pub db_hget: extern "C" fn(*const c_void, Text, Text, TextSink) -> i32,
    /// Stores a text in a field of a hash of the database: `0`, [`NONE`] if the field existed
    /// already, or [`DATABASE`].
    pub db_hset: extern "C" fn(*const c_void, Text, Text, Text) -> i32,
    /// Removes a field from a hash of the database: `0`, [`NONE`] if there was none, or [`DATABASE`].
    pub db_hdel: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Reads the fields of a hash of the database into the sink, a field and its text after the
    /// other: `0` or [`DATABASE`].
    pub db_hgetall: extern "C" fn(*const c_void, Text, TextSink) -> i32,
    /// Adds a member with a score to a sorted set of the database: `0`, [`NONE`] if it was a member
    /// already, or [`DATABASE`].
    pub db_zadd: extern "C" fn(*const c_void, Text, Text, f64) -> i32,
    /// Removes a member from a sorted set of the database: `0`, [`NONE`] if it was none, or
    /// [`DATABASE`].
    pub db_zrem: extern "C" fn(*const c_void, Text, Text) -> i32,
    /// Reads the members of a sorted set with a score from the first to the second number, both
    /// included, into the sink, a member and its score as a text after the other: `0` or
    /// [`DATABASE`].
    pub db_zrange_by_score: extern "C" fn(*const c_void, Text, f64, f64, TextSink) -> i32,
    /// Reads the number of members of a sorted set into the number behind the pointer: `0` or
    /// [`DATABASE`].
    pub db_zcard: extern "C" fn(*const c_void, Text, *mut u64) -> i32,
    /// Adds a number to the score of a member of a sorted set of the database and writes the new
    /// score into the number behind the pointer: `0` or [`DATABASE`].
    pub db_zincr_by: extern "C" fn(*const c_void, Text, Text, f64, *mut f64) -> i32,
    /// Reads the members of a sorted set by rank from the first number to the second, both included,
    /// into the sink, a member and its score as a text after the other. The third number is `0` for
    /// the lowest score first and `1` for the highest: `0` or [`DATABASE`].
    pub db_zrange: extern "C" fn(*const c_void, Text, i64, i64, i32, TextSink) -> i32,
    /// Reads the score of a member of a sorted set into the number behind the pointer: `0`, [`NONE`]
    /// if it is no member, or [`DATABASE`].
    pub db_zscore: extern "C" fn(*const c_void, Text, Text, *mut f64) -> i32,
    /// Removes the members of a sorted set with a score from the first number to the second, both
    /// included, and writes how many there were into the number behind the pointer: `0` or
    /// [`DATABASE`].
    pub db_zrem_range_by_score: extern "C" fn(*const c_void, Text, f64, f64, *mut u64) -> i32,
    /// Puts a text at the front of a list of the database and writes the new length into the number
    /// behind the pointer: `0` or [`DATABASE`].
    pub db_lpush: extern "C" fn(*const c_void, Text, Text, *mut u64) -> i32,
    /// Puts a text at the back of a list of the database and writes the new length into the number
    /// behind the pointer: `0` or [`DATABASE`].
    pub db_rpush: extern "C" fn(*const c_void, Text, Text, *mut u64) -> i32,
    /// Reads the items of a list of the database from the first index to the second, both included,
    /// one text each, into the sink: `0` or [`DATABASE`].
    pub db_lrange: extern "C" fn(*const c_void, Text, i64, i64, TextSink) -> i32,
    /// Reads the items from the first index to the second, both included, of the lists at a number
    /// of keys of the database, given as a pointer and a count, into the sink: for each key the
    /// number of its items as a text, then the items. `0` or [`DATABASE`].
    pub db_lrange_many: extern "C" fn(*const c_void, *const Text, usize, i64, i64, TextSink) -> i32,
    /// Reads the item at an index of a list of the database into the sink: `0`, [`NONE`] if the
    /// index is out of the list, or [`DATABASE`].
    pub db_lindex: extern "C" fn(*const c_void, Text, i64, TextSink) -> i32,
    /// Reads the length of a list of the database into the number behind the pointer: `0` or
    /// [`DATABASE`].
    pub db_llen: extern "C" fn(*const c_void, Text, *mut u64) -> i32,
    /// Keeps only the items of a list of the database from the first index to the second: `0` or
    /// [`DATABASE`].
    pub db_ltrim: extern "C" fn(*const c_void, Text, i64, i64) -> i32,
    /// Shows a message to one client in the console and the chat: [`NONE`] if there is no player in
    /// the slot.
    pub tell: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Shows a message in the middle of the screen of one client: [`NONE`] if there is no player in
    /// the slot.
    pub center_print: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Sends a server command to one client: [`NONE`] if there is no player in the slot.
    pub send_server_command: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Reads a configstring into the sink: `0`, or [`UNAVAILABLE`] if the engine is not there.
    pub configstring: extern "C" fn(*const c_void, i32, TextSink) -> i32,
    /// Replaces a configstring and sends it to the clients: `0` or [`UNAVAILABLE`].
    pub set_configstring: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Changes the name of a player: [`NONE`] if there is no player in the slot.
    pub set_player_name: extern "C" fn(*const c_void, i32, Text) -> i32,
    /// Reads one player: `0` and the player in the sink, [`NONE`] if the slot is free.
    pub player: extern "C" fn(*const c_void, i32, PlayerSink) -> i32,
    /// Reads all the players.
    pub players: extern "C" fn(*const c_void, PlayerSink) -> i32,
    /// Reads how one player is doing: `0` and the state in the sink, [`NONE`] if there is no player.
    pub player_state: extern "C" fn(*const c_void, i32, PlayerStateSink) -> i32,
    /// Reads the running game: `0` and the game in the sink, [`NONE`] if there is none.
    pub game: extern "C" fn(*const c_void, GameSink) -> i32,
    /// Reads the votes of the vote that runs: `0` and the yes and no votes, [`NONE`] if no vote
    /// runs or nobody has voted.
    pub vote: extern "C" fn(*const c_void, *mut i32, *mut i32) -> i32,
    /// Lets everybody vote yes (`1`) or no (`0`): `0` if it ended the vote, [`NONE`] if no vote runs.
    pub force_vote: extern "C" fn(*const c_void, i32) -> i32,
    /// Registers a command: `0` and its id, [`COMMAND_NO_NAME`] or [`COMMAND_REGISTERED`] with the
    /// name in the sink. The server owns the handler from the call on, whatever the result is.
    pub register_command:
        extern "C" fn(*const c_void, *const SpecRecord, HandlerRecord, *mut u64, TextSink) -> i32,
    /// Removes a command: `0` if it was removed, [`NONE`] if there is none with that id.
    pub unregister_command: extern "C" fn(*const c_void, u64) -> i32,
    /// Reads the workshop items of the game as their ids separated by blanks.
    pub workshop_items: extern "C" fn(*const c_void, TextSink) -> i32,
    /// Sets the workshop items of the game from their ids separated by blanks.
    pub set_workshop_items: extern "C" fn(*const c_void, Text) -> i32,
    /// Answers in a kept channel: `0` if it was sent, [`NONE`] if there is no such channel.
    pub reply_to: extern "C" fn(*const c_void, u64, Text) -> i32,
    /// Gives up a kept channel: `0` if it was given up, [`NONE`] if there is no such channel.
    pub drop_reply: extern "C" fn(*const c_void, u64) -> i32,
}

// SAFETY: the table holds a context that the server made for use from any thread, and plain
// function pointers.
unsafe impl Send for HostTable {}
// SAFETY: see above, nothing in the table changes after it is made.
unsafe impl Sync for HostTable {}

/// The command has no name.
pub const COMMAND_NO_NAME: i32 = 2;
/// The command is registered already, the sink has the name.
pub const COMMAND_REGISTERED: i32 = 3;

/// A chat message as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ChatRecord {
    /// The slot of the player.
    pub client_id: i32,
    /// Who it is meant for, as [`scope_code`] numbers it.
    pub scope: i32,
    /// The message.
    pub message: Text,
}

/// A client that wants to connect, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ConnectRecord {
    /// The slot of the client.
    pub client_id: i32,
    /// Human or bot, as [`kind_code`] numbers it.
    pub kind: i32,
}

/// A client that left, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DisconnectRecord {
    /// The slot of the client.
    pub client_id: i32,
    /// Why the client left.
    pub reason: Text,
}

/// A hit, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DamageRecord {
    /// The player who was hurt.
    pub target: i32,
    /// Whether `attacker` is set.
    pub has_attacker: bool,
    /// The player who did it.
    pub attacker: i32,
    /// The damage.
    pub amount: i32,
    /// The damage flags of the game.
    pub flags: i32,
    /// What did it, as [`cause_code`] numbers it.
    pub cause: i32,
}

/// A death, as it crosses the border.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DeathRecord {
    /// The player who died.
    pub victim: i32,
    /// Whether `killer` is set.
    pub has_killer: bool,
    /// The player who killed them.
    pub killer: i32,
    /// What killed them, in the words of the stats.
    pub cause: Text,
    /// How they died, as [`death_kind_code`] numbers it.
    pub kind: i32,
}

/// The events that share the one entry `event` of the [`PluginTable`], as [`EventRecord::kind`]
/// numbers them. A library that does not know a number lets the event pass.
pub mod event {
    /// A server frame starts.
    pub const FRAME: u32 = 1;
    /// A player finished loading the map.
    pub const CLIENT_LOADED: u32 = 2;
    /// A player spawned.
    pub const CLIENT_SPAWN: u32 = 3;
    /// A player used a kamikaze.
    pub const KAMIKAZE_USE: u32 = 4;
    /// A kamikaze exploded; `a` is `1` if the player set it off.
    pub const KAMIKAZE_EXPLODE: u32 = 5;
    /// A weapon was fired; `a` is the weapon.
    pub const WEAPON_FIRED: u32 = 6;
    /// An objective; `first` is the kind and `a` the count.
    pub const OBJECTIVE: u32 = 7;
    /// A medal; `first` is the medal and `a` the total.
    pub const MEDAL: u32 = 8;
    /// A flag; `a` is the team (as `team_code` numbers it), `b` the status, and the client the carrier.
    pub const FLAG_STATUS: u32 = 9;
    /// A cvar changed; `first` is the name, `second` the old and `third` the new value.
    pub const CVAR_CHANGED: u32 = 10;
    /// An item was picked up; `a` is the entity and `first` the class.
    pub const ITEM_PICKUP: u32 = 11;
    /// An item is touched; like the pickup, and `1` as the answer blocks it.
    pub const ITEM_TOUCH: u32 = 12;
    /// The map changes; `first` is the map, `second` the factory if `b` is `1`; `1` blocks it.
    pub const MAP_CHANGE_ATTEMPT: u32 = 13;
    /// A scan of the maps finished.
    pub const CATALOG_READY: u32 = 14;
    /// A client command; `first` is the command.
    pub const CLIENT_COMMAND: u32 = 15;
    /// A server command; `first` is the command and the client is the receiver, if there is one.
    pub const SERVER_COMMAND: u32 = 16;
    /// A text for the console; `first` is the text.
    pub const CONSOLE_PRINT: u32 = 17;
    /// A configstring; `a` is the index and `first` the value.
    pub const SET_CONFIGSTRING: u32 = 18;
    /// A console command of an administrator; `first` is the command.
    pub const RCON: u32 = 19;
    /// A vote is called; the client is the caller, `first` the vote and `second` its arguments;
    /// `1` as the answer drops the call.
    pub const VOTE_CALLED: u32 = 20;
    /// A player votes; `a` is `1` for yes and `0` for no; `1` as the answer drops the vote.
    pub const VOTE: u32 = 21;
    /// A player asks for a team; `a` is the current team (as `team_code` numbers it), `b` the one
    /// asked for or `-1` for any; `1` as the answer keeps the player where they are.
    pub const TEAM_SWITCH_ATTEMPT: u32 = 22;
    /// The userinfo of a player changes; `first` is what changed as userinfo text; `1` as the answer
    /// drops the change and a replacement text in the sink changes what goes on.
    pub const USERINFO: u32 = 23;
    /// A vote started; the client is the caller, if the server saw the call, `first` is the vote and
    /// `second` its arguments.
    pub const VOTE_STARTED: u32 = 24;
    /// A vote ended; `a` is `1` if it passed.
    pub const VOTE_ENDED: u32 = 25;
    /// The countdown before the game starts.
    pub const GAME_COUNTDOWN: u32 = 26;
    /// The countdown before a round; `a` is the round.
    pub const ROUND_COUNTDOWN: u32 = 27;
    /// A round starts; `a` is the round.
    pub const ROUND_START: u32 = 28;
    /// A map was loaded; `first` is the map and `second` the factory.
    pub const MAP: u32 = 29;
    /// A match starts; `first` is the map, `second` the factory and `third` the data as JSON.
    pub const GAME_START: u32 = 30;
    /// A round is over; `a` is the round, `b` the team that won it (as `team_code` numbers it) or
    /// `-1` and `third` the data as JSON.
    pub const ROUND_END: u32 = 31;
    /// A match is over; `a` is `1` if it was aborted, `first` is the map, `second` the message
    /// about why it ended and `third` the data as JSON.
    pub const GAME_END: u32 = 32;
    /// A player went to another team; `a` is the old and `b` the new team (as `team_code` numbers
    /// them).
    pub const TEAM_SWITCH: u32 = 33;
    /// A stats message; `first` is its type and `second` the whole message as JSON.
    pub const STATS: u32 = 34;
    /// A recording is finished; `a` is `1` if a match was played, `first` is the name, `second` the
    /// path and `third` the recording as JSON.
    pub const DEMO_FINISHED: u32 = 35;
    /// A command of a player is about to run; `client_id` is the caller, `first` the name that was
    /// typed and `second` the whole message.
    pub const COMMAND: u32 = 36;
}

/// What `b` of a [`event::TEAM_SWITCH_ATTEMPT`] holds if the player leaves the team to the server,
/// and what `b` of a [`event::ROUND_END`] holds if no team won.
pub const ANY_TEAM: i32 = -1;

/// The event goes on as it is.
pub const PASS: i32 = 0;
/// The event is stopped.
pub const BLOCK: i32 = 1;
/// The text that the call put into the sink replaces the text of the event.
pub const REPLACE: i32 = 2;

/// An event of the kinds in [`event`], as it crosses the border. Which fields count depends on the
/// kind; the others are zero or empty.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct EventRecord {
    /// What happened, one of the numbers in [`event`].
    pub kind: u32,
    /// Whether `client_id` is set.
    pub has_client: bool,
    /// The slot of the client.
    pub client_id: i32,
    /// The first number of the event.
    pub a: i32,
    /// The second number of the event.
    pub b: i32,
    /// The third number of the event.
    pub c: i32,
    /// The first text of the event.
    pub first: Text,
    /// The second text of the event.
    pub second: Text,
    /// The third text of the event.
    pub third: Text,
}

impl EventRecord {
    /// A record of this kind with nothing else set.
    #[must_use]
    pub fn of(kind: u32) -> Self {
        Self {
            kind,
            has_client: false,
            client_id: 0,
            a: 0,
            b: 0,
            c: 0,
            first: Text::new(""),
            second: Text::new(""),
            third: Text::new(""),
        }
    }
}

/// What a plugin is for the server: function pointers that all get `state` first.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PluginTable {
    /// Must be [`ABI_VERSION`].
    pub abi_version: u32,
    /// What every function gets as its first argument.
    pub state: *mut c_void,
    /// Puts the name of the plugin into the sink.
    pub name: extern "C" fn(*mut c_void, TextSink) -> i32,
    /// The plugin starts.
    pub init: extern "C" fn(*mut c_void) -> i32,
    /// A chat message: `0` lets it go on, `1` blocks it.
    pub chat: extern "C" fn(*mut c_void, *const ChatRecord) -> i32,
    /// A client connects: `0` lets it in, `1` turns it away with the reason in the sink.
    pub client_connect: extern "C" fn(*mut c_void, *const ConnectRecord, TextSink) -> i32,
    /// A client left.
    pub client_disconnect: extern "C" fn(*mut c_void, *const DisconnectRecord) -> i32,
    /// A game starts, `1` if the map restarts.
    pub new_game: extern "C" fn(*mut c_void, i32) -> i32,
    /// A player was hurt.
    pub damage: extern "C" fn(*mut c_void, *const DamageRecord) -> i32,
    /// A player died.
    pub death: extern "C" fn(*mut c_void, *const DeathRecord) -> i32,
    /// A player killed another one.
    pub kill: extern "C" fn(*mut c_void, *const DeathRecord) -> i32,
    /// Every other event: [`PASS`], [`BLOCK`], or [`REPLACE`] with the new text in the sink.
    pub event: extern "C" fn(*mut c_void, *const EventRecord, TextSink) -> i32,
    /// Frees `state`. Called once.
    pub release: extern "C" fn(*mut c_void),
}

// SAFETY: the state belongs to a plugin, which is `Send` and `Sync`.
unsafe impl Send for PluginTable {}
// SAFETY: see above.
unsafe impl Sync for PluginTable {}

/// The numbers of the changes of a player, as the first number of a change that crosses the border.
pub mod change {
    /// Sets the health to the value.
    pub const HEALTH: i32 = 1;
    /// Sets the armor to the value.
    pub const ARMOR: i32 = 2;
    /// Sets the score to the value.
    pub const SCORE: i32 = 3;
    /// Switches noclip on (a value that is not `0`) or off.
    pub const NOCLIP: i32 = 4;
    /// Spawns the player again.
    pub const SPAWN: i32 = 5;
    /// Makes the weapon of the number the one in use.
    pub const WEAPON: i32 = 6;
    /// Gives the holdable item of the number.
    pub const HOLDABLE: i32 = 7;
    /// Makes the player invulnerable for the value in milliseconds.
    pub const INVULNERABILITY: i32 = 8;
    /// Sets the privileges to the number of the level.
    pub const PRIVILEGES: i32 = 9;
    /// Drops the holdable item.
    pub const DROP_HOLDABLE: i32 = 10;
    /// Sets which weapons the player holds: 15 numbers, `1` or `0`.
    pub const WEAPONS: i32 = 11;
    /// Sets the ammo: 15 numbers.
    pub const AMMOS: i32 = 12;
    /// Sets the powerups: 6 numbers.
    pub const POWERUPS: i32 = 13;
    /// Sets the flight: 4 numbers.
    pub const FLIGHT: i32 = 14;
    /// Sets the velocity: 3 numbers.
    pub const VELOCITY: i32 = 15;
    /// Moves the player: 3 numbers.
    pub const POSITION: i32 = 16;
}

/// A change of a player as it crosses the border: one number, or a list of numbers as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeCode {
    /// The kind and the value.
    Value(i32, i32),
    /// The kind and the numbers, separated by blanks.
    Values(i32, String),
}

fn numbers<T: core::fmt::Display>(values: &[T]) -> String {
    values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The kind and the value, or the values, of a change, as they cross the border.
#[must_use]
pub fn change_code(change: PlayerChange) -> ChangeCode {
    match change {
        PlayerChange::Health(value) => ChangeCode::Value(change::HEALTH, value),
        PlayerChange::Armor(value) => ChangeCode::Value(change::ARMOR, value),
        PlayerChange::Score(value) => ChangeCode::Value(change::SCORE, value),
        PlayerChange::Noclip(on) => ChangeCode::Value(change::NOCLIP, i32::from(on)),
        PlayerChange::Spawn => ChangeCode::Value(change::SPAWN, 0),
        PlayerChange::Weapon(weapon) => ChangeCode::Value(change::WEAPON, weapon.number()),
        PlayerChange::Holdable(holdable) => ChangeCode::Value(change::HOLDABLE, holdable.number()),
        PlayerChange::DropHoldable => ChangeCode::Value(change::DROP_HOLDABLE, 0),
        PlayerChange::Invulnerability(value) => ChangeCode::Value(change::INVULNERABILITY, value),
        PlayerChange::Privileges(level) => ChangeCode::Value(change::PRIVILEGES, level.number()),
        PlayerChange::Weapons(held) => {
            ChangeCode::Values(change::WEAPONS, numbers(&held.map(i32::from)))
        }
        PlayerChange::Ammos(ammo) => ChangeCode::Values(change::AMMOS, numbers(&ammo)),
        PlayerChange::Powerups(powerups) => {
            ChangeCode::Values(change::POWERUPS, numbers(&powerups.to_array()))
        }
        PlayerChange::Flight(flight) => {
            ChangeCode::Values(change::FLIGHT, numbers(&flight.to_array()))
        }
        PlayerChange::Velocity(velocity) => {
            ChangeCode::Values(change::VELOCITY, numbers(&velocity))
        }
        PlayerChange::Position(position) => {
            ChangeCode::Values(change::POSITION, numbers(&position))
        }
    }
}

/// The change of a kind and a value, `None` for a kind that is unknown or one that takes a list.
#[must_use]
pub fn change_from_code(kind: i32, value: i32) -> Option<PlayerChange> {
    match kind {
        change::HEALTH => Some(PlayerChange::Health(value)),
        change::ARMOR => Some(PlayerChange::Armor(value)),
        change::SCORE => Some(PlayerChange::Score(value)),
        change::NOCLIP => Some(PlayerChange::Noclip(value != 0)),
        change::SPAWN => Some(PlayerChange::Spawn),
        change::WEAPON => Weapon::from_number(value).map(PlayerChange::Weapon),
        change::HOLDABLE => Holdable::from_number(value).map(PlayerChange::Holdable),
        change::DROP_HOLDABLE => Some(PlayerChange::DropHoldable),
        change::INVULNERABILITY => Some(PlayerChange::Invulnerability(value)),
        change::PRIVILEGES => PrivilegeLevel::from_number(value).map(PlayerChange::Privileges),
        _ => None,
    }
}

fn parsed<T: core::str::FromStr, const N: usize>(text: &str) -> Option<[T; N]> {
    let values = text
        .split_whitespace()
        .map(|word| word.parse().ok())
        .collect::<Option<Vec<T>>>()?;
    values.try_into().ok()
}

/// The change of a kind and a list of numbers, `None` for a kind that is unknown, one that takes a
/// single value, or a list that is too short, too long or no numbers.
#[must_use]
pub fn change_from_values(kind: i32, text: &str) -> Option<PlayerChange> {
    match kind {
        change::WEAPONS => {
            parsed::<i32, 15>(text).map(|held| PlayerChange::Weapons(held.map(|flag| flag != 0)))
        }
        change::AMMOS => parsed(text).map(PlayerChange::Ammos),
        change::POWERUPS => {
            parsed(text).map(|times| PlayerChange::Powerups(Powerups::from_array(times)))
        }
        change::FLIGHT => {
            parsed(text).map(|values| PlayerChange::Flight(Flight::from_array(values)))
        }
        change::VELOCITY => parsed(text).map(PlayerChange::Velocity),
        change::POSITION => parsed(text).map(PlayerChange::Position),
        _ => None,
    }
}

/// The numbers of the teams.
#[must_use]
pub fn team_code(team: Team) -> i32 {
    match team {
        Team::Free => 0,
        Team::Red => 1,
        Team::Blue => 2,
        Team::Spectator => 3,
    }
}

/// The team of a number, the free team for one that is unknown.
#[must_use]
pub fn team_from_code(code: i32) -> Team {
    match code {
        1 => Team::Red,
        2 => Team::Blue,
        3 => Team::Spectator,
        _ => Team::Free,
    }
}

/// The number that stands for a state the server does not tell.
pub const NO_STATE: i32 = -1;

/// The numbers of the game states, [`NO_STATE`] for none.
#[must_use]
pub fn game_state_code(state: Option<GameState>) -> i32 {
    match state {
        Some(GameState::Warmup) => 0,
        Some(GameState::Countdown) => 1,
        Some(GameState::InProgress) => 2,
        None => NO_STATE,
    }
}

/// The game state of a number, `None` for [`NO_STATE`] and for one that is unknown.
#[must_use]
pub fn game_state_from_code(code: i32) -> Option<GameState> {
    match code {
        0 => Some(GameState::Warmup),
        1 => Some(GameState::Countdown),
        2 => Some(GameState::InProgress),
        _ => None,
    }
}

/// The numbers of the round states, [`NO_STATE`] for none.
#[must_use]
pub fn round_state_code(state: Option<RoundState>) -> i32 {
    match state {
        Some(RoundState::Pregame) => 0,
        Some(RoundState::RoundWarmup) => 1,
        Some(RoundState::RoundShuffle) => 2,
        Some(RoundState::RoundBegun) => 3,
        Some(RoundState::RoundOver) => 4,
        Some(RoundState::Postgame) => 5,
        None => NO_STATE,
    }
}

/// The round state of a number, `None` for [`NO_STATE`] and for one that is unknown.
#[must_use]
pub fn round_state_from_code(code: i32) -> Option<RoundState> {
    match code {
        0 => Some(RoundState::Pregame),
        1 => Some(RoundState::RoundWarmup),
        2 => Some(RoundState::RoundShuffle),
        3 => Some(RoundState::RoundBegun),
        4 => Some(RoundState::RoundOver),
        5 => Some(RoundState::Postgame),
        _ => None,
    }
}

const CHANNELS: [Channel; 8] = [
    Channel::Chat,
    Channel::RedTeamChat,
    Channel::BlueTeamChat,
    Channel::FreeChat,
    Channel::SpectatorChat,
    Channel::Tell,
    Channel::Console,
    Channel::ClientCommand,
];

/// The numbers of the channels.
#[must_use]
pub fn channel_code(channel: Channel) -> i32 {
    let position = CHANNELS.iter().position(|known| *known == channel);
    position.map_or(0, |index| i32::try_from(index).unwrap_or(0))
}

/// The channel of a number, `None` for one that is unknown.
#[must_use]
pub fn channel_from_code(code: i32) -> Option<Channel> {
    usize::try_from(code)
        .ok()
        .and_then(|index| CHANNELS.get(index))
        .copied()
}

const PRIORITIES: [Priority; 5] = [
    Priority::Highest,
    Priority::High,
    Priority::Normal,
    Priority::Low,
    Priority::Lowest,
];

/// The numbers of the priorities.
#[must_use]
pub fn priority_code(priority: Priority) -> i32 {
    let position = PRIORITIES.iter().position(|known| *known == priority);
    position.map_or(2, |index| i32::try_from(index).unwrap_or(2))
}

/// The priority of a number, the normal one for a number that is unknown.
#[must_use]
pub fn priority_from_code(code: i32) -> Priority {
    usize::try_from(code)
        .ok()
        .and_then(|index| PRIORITIES.get(index))
        .copied()
        .unwrap_or_default()
}

/// The numbers of the outcomes of a command.
#[must_use]
pub fn outcome_code(outcome: crate::command::CommandOutcome) -> i32 {
    use crate::command::CommandOutcome;

    match outcome {
        CommandOutcome::Done => 0,
        CommandOutcome::Stop => 1,
        CommandOutcome::StopAll => 2,
        CommandOutcome::StopEvent => 3,
        CommandOutcome::Usage => 4,
    }
}

/// The outcome of a number, `None` for one that is unknown.
#[must_use]
pub fn outcome_from_code(code: i32) -> Option<crate::command::CommandOutcome> {
    use crate::command::CommandOutcome;

    match code {
        0 => Some(CommandOutcome::Done),
        1 => Some(CommandOutcome::Stop),
        2 => Some(CommandOutcome::StopAll),
        3 => Some(CommandOutcome::StopEvent),
        4 => Some(CommandOutcome::Usage),
        _ => None,
    }
}

/// The numbers of the chat scopes.
#[must_use]
pub fn scope_code(scope: ChatScope) -> i32 {
    match scope {
        ChatScope::Everybody => 0,
        ChatScope::Team => 1,
    }
}

/// The scope of a number, everybody for one that is unknown.
#[must_use]
pub fn scope_from_code(code: i32) -> ChatScope {
    if code == 1 {
        ChatScope::Team
    } else {
        ChatScope::Everybody
    }
}

/// The numbers of the kinds of clients.
#[must_use]
pub fn kind_code(kind: ClientKind) -> i32 {
    match kind {
        ClientKind::Human => 0,
        ClientKind::Bot => 1,
    }
}

/// The kind of a number, human for one that is unknown.
#[must_use]
pub fn kind_from_code(code: i32) -> ClientKind {
    if code == 1 {
        ClientKind::Bot
    } else {
        ClientKind::Human
    }
}

/// The numbers of the starts of a game.
#[must_use]
pub fn start_code(start: GameStart) -> i32 {
    match start {
        GameStart::NewMap => 0,
        GameStart::Restart => 1,
    }
}

/// The start of a number, a new map for one that is unknown.
#[must_use]
pub fn start_from_code(code: i32) -> GameStart {
    if code == 1 {
        GameStart::Restart
    } else {
        GameStart::NewMap
    }
}

/// The numbers of the kinds of death.
#[must_use]
pub fn death_kind_code(kind: DeathKind) -> i32 {
    match kind {
        DeathKind::Kill => 0,
        DeathKind::TeamKill => 1,
        DeathKind::Suicide => 2,
        DeathKind::World => 3,
    }
}

/// The kind of death of a number, a world death for one that is unknown.
#[must_use]
pub fn death_kind_from_code(code: i32) -> DeathKind {
    match code {
        0 => DeathKind::Kill,
        1 => DeathKind::TeamKill,
        2 => DeathKind::Suicide,
        _ => DeathKind::World,
    }
}

/// The numbers of the causes, the position in the list of the causes.
#[must_use]
pub fn cause_code(cause: MeansOfDeath) -> i32 {
    let position = MeansOfDeath::ALL.iter().position(|known| *known == cause);
    position.map_or(0, |index| i32::try_from(index).unwrap_or(0))
}

/// The cause of a number, unknown for one that is not in the list.
#[must_use]
pub fn cause_from_code(code: i32) -> MeansOfDeath {
    usize::try_from(code)
        .ok()
        .and_then(|index| MeansOfDeath::ALL.get(index))
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod abi_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        CHANNELS, ChangeCode, PRIORITIES, Text, TextSink, cause_code, cause_from_code, change,
        change_code, change_from_code, change_from_values, channel_code, channel_from_code,
        death_kind_code, death_kind_from_code, kind_code, kind_from_code, outcome_code,
        outcome_from_code, priority_code, priority_from_code, scope_code, scope_from_code,
        start_code, start_from_code, team_code, team_from_code,
    };
    use crate::command::CommandOutcome;
    use crate::plugin::{ClientKind, DeathKind, GameStart};
    use crate::types::{
        ChatScope, Flight, Holdable, MeansOfDeath, PlayerChange, Powerups, PrivilegeLevel, Team,
        Weapon,
    };

    #[test]
    fn every_change_of_a_player_survives_the_trip() {
        for change in [
            PlayerChange::Health(50),
            PlayerChange::Armor(-3),
            PlayerChange::Score(7),
            PlayerChange::Noclip(true),
            PlayerChange::Noclip(false),
            PlayerChange::Spawn,
            PlayerChange::Weapon(Weapon::Railgun),
            PlayerChange::Holdable(Holdable::Portal),
            PlayerChange::DropHoldable,
            PlayerChange::Invulnerability(5_000),
            PlayerChange::Privileges(PrivilegeLevel::Moderator),
        ] {
            let ChangeCode::Value(kind, value) = change_code(change) else {
                panic!("{change:?} should cross as one number");
            };
            assert_eq!(change_from_code(kind, value), Some(change));
        }
        assert_eq!(change_from_code(0, 1), None);
        assert_eq!(change_from_code(99, 1), None);
        assert_eq!(change_from_code(change::WEAPON, 99), None);
        assert_eq!(change_from_code(change::WEAPONS, 1), None);
    }

    #[test]
    fn every_list_change_of_a_player_survives_the_trip() {
        let mut held = [false; 15];
        held[4] = true;
        let mut ammo = [0; 15];
        ammo[6] = 12;
        for change in [
            PlayerChange::Weapons(held),
            PlayerChange::Ammos(ammo),
            PlayerChange::Powerups(Powerups::from_array([30_000, 0, 5_000, 0, 0, 1_000])),
            PlayerChange::Flight(Flight::from_array([16_000, 16_000, 800, 200])),
            PlayerChange::Velocity([0.5, -2.25, 100.0]),
            PlayerChange::Position([1.5, -2.5, 3.0]),
        ] {
            let ChangeCode::Values(kind, values) = change_code(change) else {
                panic!("{change:?} should cross as a list");
            };
            assert_eq!(change_from_values(kind, &values), Some(change));
        }
    }

    #[test]
    fn a_list_that_does_not_fit_is_no_change() {
        assert_eq!(change_from_values(change::VELOCITY, "1 2"), None);
        assert_eq!(change_from_values(change::VELOCITY, "1 2 3 4"), None);
        assert_eq!(change_from_values(change::VELOCITY, "1 two 3"), None);
        assert_eq!(change_from_values(change::HEALTH, "1 2 3"), None);
        assert_eq!(change_from_values(99, "1 2 3"), None);
    }

    #[test]
    fn a_text_is_read_back_and_an_invalid_one_is_empty() {
        let text = Text::new("grüße ^1bob");
        let bytes = [0xff_u8, 0xfe];
        let invalid = Text {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        };
        let null = Text {
            ptr: core::ptr::null(),
            len: 4,
        };

        // SAFETY: the texts borrow memory that lives through the test.
        unsafe {
            assert_eq!(text.as_str(), "grüße ^1bob");
            assert_eq!(invalid.as_str(), "");
            assert_eq!(null.as_str(), "");
        }
    }

    #[test]
    fn a_sink_appends_what_it_is_given() {
        let mut out = String::from("a");

        let sink = TextSink::appending_to(&mut out);
        sink.push("b");
        sink.push("ç");

        assert_eq!(out, "abç");
    }

    #[test]
    fn every_team_survives_the_trip() {
        for team in [Team::Free, Team::Red, Team::Blue, Team::Spectator] {
            assert_eq!(team_from_code(team_code(team)), team);
        }
        assert_eq!(team_from_code(99), Team::Free);
    }

    #[test]
    fn every_channel_and_priority_survives_the_trip() {
        for channel in CHANNELS {
            assert_eq!(channel_from_code(channel_code(channel)), Some(channel));
        }
        for priority in PRIORITIES {
            assert_eq!(priority_from_code(priority_code(priority)), priority);
        }
        assert_eq!(channel_from_code(-1), None);
        assert_eq!(channel_from_code(8), None);
        assert_eq!(priority_from_code(9), crate::command::Priority::Normal);
    }

    #[rstest]
    #[case(CommandOutcome::Done)]
    #[case(CommandOutcome::Stop)]
    #[case(CommandOutcome::StopAll)]
    #[case(CommandOutcome::StopEvent)]
    #[case(CommandOutcome::Usage)]
    fn every_outcome_survives_the_trip(#[case] outcome: CommandOutcome) {
        assert_eq!(outcome_from_code(outcome_code(outcome)), Some(outcome));
    }

    #[test]
    fn an_unknown_outcome_is_none() {
        assert_eq!(outcome_from_code(-2), None);
        assert_eq!(outcome_from_code(5), None);
    }

    #[test]
    fn the_small_enums_survive_the_trip() {
        for scope in [ChatScope::Everybody, ChatScope::Team] {
            assert_eq!(scope_from_code(scope_code(scope)), scope);
        }
        for kind in [ClientKind::Human, ClientKind::Bot] {
            assert_eq!(kind_from_code(kind_code(kind)), kind);
        }
        for start in [GameStart::NewMap, GameStart::Restart] {
            assert_eq!(start_from_code(start_code(start)), start);
        }
        for kind in [
            DeathKind::Kill,
            DeathKind::TeamKill,
            DeathKind::Suicide,
            DeathKind::World,
        ] {
            assert_eq!(death_kind_from_code(death_kind_code(kind)), kind);
        }
        assert_eq!(death_kind_from_code(77), DeathKind::World);
    }

    #[test]
    fn every_cause_survives_the_trip() {
        for cause in MeansOfDeath::ALL {
            assert_eq!(cause_from_code(cause_code(cause)), cause);
        }
        assert_eq!(cause_from_code(-1), MeansOfDeath::Unknown);
        assert_eq!(cause_from_code(999), MeansOfDeath::Unknown);
    }
}
