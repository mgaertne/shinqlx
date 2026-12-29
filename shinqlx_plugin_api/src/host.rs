//! What a plugin can read and do on the server.

use alloc::sync::Arc;
use core::error::Error;
use core::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::command::{CommandError, CommandHandler, CommandId, CommandSpec, ReplyId};
use crate::database::Database;
use crate::demos::{DemoStatus, RecordedDemo};
use crate::entities::{EntityChange, EntityInfo};
use crate::maps::MapEntry;
use crate::plugins::PluginError;
use crate::types::{
    ClientId, CvarFlags, GameInfo, PlayerChange, PlayerInfo, PlayerState, VoteCount,
};

/// Why the server could not do what a plugin asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum HostError {
    /// The engine of the game is not there, so there is nothing to read or to act on.
    EngineUnavailable,
    /// There is no client in the game in the slot the call was about.
    NoSuchPlayer,
    /// The player is as the change wants it already, or has nothing the change could act on.
    NothingToChange,
    /// The database could not be reached or refused the command.
    Database,
    /// There is no kept channel with that id, because the plugin gave it up or it never existed.
    NoSuchReply,
    /// An argument holds a character that the console would take as the end of the command, or
    /// the entity or item that a call names is of another kind than the call wants.
    InvalidArgument,
    /// There is no entity in use with that number.
    NoSuchEntity,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("the engine is not available"),
            Self::NoSuchPlayer => f.write_str("there is no player in that slot"),
            Self::NothingToChange => f.write_str("there is nothing to change"),
            Self::Database => f.write_str("the database did not answer"),
            Self::NoSuchReply => f.write_str("there is no kept channel with that id"),
            Self::InvalidArgument => {
                f.write_str("an argument is of a kind that the call does not take")
            }
            Self::NoSuchEntity => f.write_str("there is no entity in use with that number"),
        }
    }
}

impl Error for HostError {}

/// The server as a plugin sees it. The server hands it to every event and every command.
///
/// A [`Host`] is also a [`Database`], so a plugin keeps data with `host.set(..)` and the other calls
/// of the [`database`](crate::database) traits that it imports. A method that needs the game answers
/// [`HostError::EngineUnavailable`] where there is no engine, and the methods about a player answer
/// [`HostError::NoSuchPlayer`] for a slot without a client.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, Host, PlayerInfo, Team};
///
/// let host = MemoryHost::default()
///     .with_cvar("g_gametype", "4")
///     .with_player(PlayerInfo::new(ClientId::new(2), "Ada", 76_561_198_000_000_001, Team::Red));
///
/// assert_eq!(host.cvar("g_gametype"), Ok(Some("4".to_owned())));
/// assert_eq!(host.players().len(), 1);
/// assert!(host.player(ClientId::new(3)).is_none());
///
/// host.tell(ClientId::new(2), "welcome").expect("the player is there");
/// assert_eq!(host.tells_to(ClientId::new(2)), ["welcome"]);
/// ```
pub trait Host: Database + Send + Sync {
    /// The value of the cvar, `None` if there is no such cvar.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn cvar(&self, name: &str) -> Result<Option<String>, HostError>;

    /// Sets the cvar to the value.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_cvar(&self, name: &str, value: &str) -> Result<(), HostError>;

    /// Creates the cvar with the value and the flags unless it exists already, `true` if it was
    /// created. An existing cvar keeps its value and its flags.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there, which is also the answer of a
    /// host that cannot create cvars.
    fn create_cvar(&self, _name: &str, _value: &str, _flags: CvarFlags) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Creates the cvar with the value and the flags, and keeps its value between the minimum and
    /// the maximum from now on. A cvar that exists already keeps its value and gets the limits.
    /// `true` if it was created.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there, which is also the answer of a
    /// host that cannot limit cvars.
    fn create_limited_cvar(
        &self,
        _name: &str,
        _value: &str,
        _minimum: &str,
        _maximum: &str,
        _flags: CvarFlags,
    ) -> Result<bool, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Runs the command in the console of the server.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn execute(&self, command: &str) -> Result<(), HostError>;

    /// Runs a command in the console of the server and gives what the console printed meanwhile,
    /// without what a plugin swallowed.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn execute_with_output(&self, _command: &str) -> Result<String, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// What the recorder of the matches is doing, `Unavailable` for a host that cannot record.
    fn demo_status(&self) -> DemoStatus {
        DemoStatus::unavailable()
    }

    /// All recordings, the oldest first, the running one included.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the recordings cannot be read.
    fn recordings(&self) -> Result<Vec<RecordedDemo>, HostError> {
        Ok(Vec::new())
    }

    /// Asks to keep the running recording, or the last one if none runs. `None` if there is no
    /// recording to keep.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the request cannot be written.
    fn request_demo(
        &self,
        _requested_by: Option<u64>,
        _reason: &str,
    ) -> Result<Option<RecordedDemo>, HostError> {
        Ok(None)
    }

    /// The maps a vote can name: the installed ones and those of workshop items that are not
    /// mounted yet, sorted by the lowercase name. Empty while the server has not scanned its maps.
    fn votable_maps(&self) -> Vec<MapEntry> {
        Vec::new()
    }

    /// The ids of the factories of the server, for example `ca`.
    fn factory_ids(&self) -> Vec<String> {
        Vec::new()
    }

    /// The entities of the game in the order of their numbers; with `in_use_only` only those that
    /// are in use.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the game module is not there.
    fn entities(&self, _in_use_only: bool) -> Result<Vec<EntityInfo>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Changes the entity that is in use.
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchEntity`] if there is no such entity in use,
    /// [`HostError::InvalidArgument`] if the entity is no item for replacing it, and
    /// [`HostError::EngineUnavailable`] if the game module is not there or the moved entity could
    /// not be put into the world again.
    fn change_entity(&self, _entity_id: i32, _change: EntityChange) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Spawns an entity like the entity string of a map does, with the keys and values given, and
    /// answers the new entity, `None` if the game did not spawn one. The keys are passed on as
    /// they are; [`check_spawn`](crate::check_spawn) says what a call refuses.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] if [`check_spawn`](crate::check_spawn) refuses the classname
    /// or the keys, and [`HostError::EngineUnavailable`] if the game module is not there.
    fn spawn_entity(
        &self,
        _classname: &str,
        _keys: &[(&str, &str)],
    ) -> Result<Option<EntityInfo>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The classnames of the items of the game: the item with the number `n` has the one at
    /// `n - 1`, the number `0` is no item.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the game module is not there.
    fn item_classnames(&self) -> Result<Vec<String>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Spawns the item with the number at the position.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] if the number is no item of the game, and
    /// [`HostError::EngineUnavailable`] if the game module is not there.
    fn spawn_item(&self, _item_id: i32, _position: [i32; 3]) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Frees all items that players dropped.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the game module is not there.
    fn remove_dropped_items(&self) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the kamikaze flag of the dead and frees the timers of the kamikazes.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the game module is not there.
    fn destroy_kamikaze_timers(&self) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Sets the respawn time, in milliseconds, of all weapons that are waiting to respawn.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] for a negative time, and [`HostError::EngineUnavailable`] if
    /// the game module is not there.
    fn set_weapon_respawn_time(&self, _respawn_time: i32) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Loads the plugin. The name may carry the source: `p!name` for a Python plugin and `r!name`
    /// for a Rust plugin.
    ///
    /// # Errors
    ///
    /// [`PluginError`] with what the plugin loader said if the plugin cannot be loaded.
    fn load_plugin(&self, _plugin: &str) -> Result<(), PluginError> {
        Err(PluginError::unavailable())
    }

    /// Unloads the plugin.
    ///
    /// # Errors
    ///
    /// [`PluginError`] with what the plugin loader said if the plugin is not loaded or cannot be
    /// unloaded.
    fn unload_plugin(&self, _plugin: &str) -> Result<(), PluginError> {
        Err(PluginError::unavailable())
    }

    /// Unloads the plugin and loads it again.
    ///
    /// # Errors
    ///
    /// [`PluginError`] with what the plugin loader said if the plugin cannot be reloaded.
    fn reload_plugin(&self, _plugin: &str) -> Result<(), PluginError> {
        Err(PluginError::unavailable())
    }

    /// Loads the plugins that the cvar `qlx_plugins` names.
    ///
    /// # Errors
    ///
    /// [`PluginError`] with what the plugin loader said if a plugin cannot be loaded.
    fn load_preset_plugins(&self) -> Result<(), PluginError> {
        Err(PluginError::unavailable())
    }

    /// The names of the plugins that are loaded.
    fn loaded_plugins(&self) -> Vec<String> {
        Vec::new()
    }

    /// Prints the text on the console of the server.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn print(&self, text: &str) -> Result<(), HostError>;

    /// Writes a line to the log of the server, led by the name of the plugin. A host that has no log
    /// drops it.
    fn log(&self, _level: crate::logging::LogLevel, _plugin: &str, _message: &str) {}

    /// Sends the server command to every client.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn broadcast(&self, command: &str) -> Result<(), HostError>;

    /// Says the message in the chat of everybody, like `Plugin.msg` of the Python plugins does: long
    /// messages are split into lines of at most 100 characters, and a message goes on with the color
    /// the one before it ended with.
    ///
    /// A host that does not know the chat answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn say(&self, _message: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Shows the message in the console and the chat of one player. Long messages are split into
    /// several, and a message goes on with the color the one before it ended with.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no client in the game in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn tell(&self, _client_id: ClientId, _message: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Shows the message in the middle of the screen of one player.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no client in the game in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn center_print(&self, _client_id: ClientId, _message: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Sends a server command to one client, for example `playSound <path>`.
    ///
    /// The command is not checked: a text with a semicolon or a line break reaches the client as
    /// it is. A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no client in the game in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn send_server_command(&self, _client_id: ClientId, _command: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Reads a configstring of the game; the text is empty if it was never set.
    ///
    /// A host that does not know the engine answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn configstring(&self, _index: u32) -> Result<String, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Replaces a configstring of the game and sends it to the clients.
    ///
    /// The plugins do not see this change as the event `set_configstring`.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_configstring(&self, _index: u32, _value: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Changes the name of a player. The players and the plugins see it as a change of the userinfo.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no client in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_player_name(&self, _client_id: ClientId, _name: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Removes the client from the server and shows it the reason.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no client in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn kick(&self, _client_id: ClientId, _reason: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Has the server run a command as if the client had typed it, for example to let a chat message
    /// through that a plugin held back.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no connected client in the slot, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn client_command(&self, _client_id: ClientId, _command: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The Unix time now, in seconds with the fractions. A host that does not tell reads the clock of
    /// the system.
    fn unix_time(&self) -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |elapsed| elapsed.as_secs_f64())
    }

    /// The time of the day at the given Unix time in the time zone of the server, as
    /// `2025-12-31 23:59:59`.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the host cannot tell, for example because the time is
    /// out of range.
    fn local_time(&self, _epoch_seconds: i64) -> Result<String, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Changes something about the player in the game.
    ///
    /// A host that does not know the players answers [`HostError::EngineUnavailable`].
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if there is no player in the slot,
    /// [`HostError::NothingToChange`] if the player is as the change wants it, and
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn change_player(&self, _client_id: ClientId, _change: PlayerChange) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// The permission level of the player in the slot, [`OWNER_LEVEL`](crate::OWNER_LEVEL) for the
    /// owner of the server, `None` if the slot is free.
    ///
    /// A host that does not know the players answers `None`.
    fn permission(&self, _client_id: ClientId) -> Option<i32> {
        None
    }

    /// The player in the slot, `None` if the slot is free.
    fn player(&self, client_id: ClientId) -> Option<PlayerInfo>;

    /// All the players that are connected.
    fn players(&self) -> Vec<PlayerInfo>;

    /// How the player in the slot is doing, `None` if the slot is free or the game has no player there.
    ///
    /// A host that does not know the players answers `None`.
    fn player_state(&self, _client_id: ClientId) -> Option<PlayerState> {
        None
    }

    /// The game that is running, `None` while the server loads a map or the engine is not there.
    ///
    /// A host that does not know the game answers `None`.
    fn game(&self) -> Option<GameInfo> {
        None
    }

    /// The votes of the vote that is running, `None` if no vote runs or nobody has voted.
    ///
    /// A host that does not know the vote answers `None`.
    fn vote(&self) -> Option<VoteCount> {
        None
    }

    /// Lets everybody vote yes if `pass` is set and no otherwise, which ends the vote that is
    /// running. `Ok(false)` if no vote runs.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the host cannot end the vote.
    fn force_vote(&self, pass: bool) -> Result<bool, HostError> {
        let _ = pass;
        Err(HostError::EngineUnavailable)
    }

    /// Registers a command that runs without Python.
    ///
    /// # Errors
    ///
    /// [`CommandError::NoName`] without a name, and [`CommandError::AlreadyRegistered`] if the same
    /// handler is registered under one of the names already.
    fn register_command(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError>;

    /// Removes a command, `false` if there is none with that id.
    fn unregister_command(&self, id: CommandId) -> bool;

    /// The ids of the workshop items that the running game tells its players to have, none if there
    /// is no game.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn workshop_items(&self) -> Result<Vec<u64>, HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Sets the workshop items that the running game tells its players to have; the players load
    /// them when they connect.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_workshop_items(&self, _items: &[u64]) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Answers in a channel that a command kept with [`CommandContext::keep_reply`](crate::CommandContext::keep_reply).
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchReply`] if the plugin gave the channel up, and
    /// [`HostError::EngineUnavailable`] if the host cannot keep channels.
    fn reply_to(&self, _id: ReplyId, _message: &str) -> Result<(), HostError> {
        Err(HostError::EngineUnavailable)
    }

    /// Gives up a kept channel, `false` if there was none with that id.
    fn drop_reply(&self, _id: ReplyId) -> bool {
        false
    }
}

#[cfg(test)]
mod host_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::{Host, HostError};
    use crate::command::{CommandError, CommandHandler, CommandId, CommandSpec, ReplyId};
    use crate::database::{Hashes, Keyspace, Lists, Sets, SortedSets, Strings};
    use crate::demos::{DemoStatus, RecordedDemo};
    use crate::entities::EntityChange;
    use crate::plugins::PluginError;
    use crate::types::{ClientId, CvarFlags, PlayerChange, PlayerInfo};

    struct Blind;

    impl Keyspace for Blind {}
    impl Strings for Blind {}
    impl Sets for Blind {}
    impl Hashes for Blind {}
    impl Lists for Blind {}
    impl SortedSets for Blind {}

    impl Host for Blind {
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
            _handler: Arc<dyn CommandHandler>,
        ) -> Result<CommandId, CommandError> {
            Err(CommandError::Failed)
        }

        fn unregister_command(&self, _id: CommandId) -> bool {
            false
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads the clock of the system, which Miri does not allow"
    )]
    fn a_host_that_does_not_tell_the_time_reads_the_clock_of_the_system() {
        assert!(Blind.unix_time() > 1_700_000_000.0);
    }

    #[test]
    fn a_host_that_does_not_load_plugins_has_none_and_cannot_change_them() {
        assert_eq!(Blind.loaded_plugins(), Vec::<String>::new());
        assert_eq!(Blind.load_plugin("ban"), Err(PluginError::unavailable()));
        assert_eq!(Blind.unload_plugin("ban"), Err(PluginError::unavailable()));
        assert_eq!(Blind.reload_plugin("ban"), Err(PluginError::unavailable()));
        assert_eq!(Blind.load_preset_plugins(), Err(PluginError::unavailable()));
    }

    #[test]
    fn a_host_that_does_not_know_the_players_cannot_act_on_them() {
        assert_eq!(
            Blind.kick(ClientId::new(1), "bye"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.client_command(ClientId::new(1), "say hi"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Blind.local_time(0), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.change_player(ClientId::new(1), PlayerChange::Spawn),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Blind.permission(ClientId::new(1)), None);
    }

    #[test]
    fn a_host_that_does_not_know_the_players_cannot_show_them_anything() {
        assert_eq!(Blind.say("hello"), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.tell(ClientId::new(1), "psst"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.center_print(ClientId::new(1), "look"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.send_server_command(ClientId::new(1), "playSound a.wav"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Blind.configstring(544), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.set_configstring(544, "ca"),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.set_player_name(ClientId::new(1), "Anna"),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn a_host_that_is_not_the_server_cannot_create_cvars_or_read_the_console() {
        assert_eq!(
            Blind.create_cvar("sample", "1", CvarFlags::ARCHIVE),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.create_limited_cvar("sample", "1", "0", "2", CvarFlags::ARCHIVE),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.execute_with_output("cvarlist"),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn a_host_without_a_game_has_nothing_to_look_at() {
        assert_eq!(Blind.demo_status(), DemoStatus::unavailable());
        assert_eq!(Blind.recordings(), Ok(Vec::<RecordedDemo>::new()));
        assert_eq!(Blind.request_demo(Some(1), "why"), Ok(None));
        assert_eq!(Blind.votable_maps(), Vec::new());
        assert_eq!(Blind.factory_ids(), Vec::<String>::new());
        assert_eq!(Blind.player_state(ClientId::new(1)), None);
        assert!(Blind.game().is_none());
        assert!(Blind.vote().is_none());
        assert_eq!(Blind.force_vote(true), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.workshop_items(), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.set_workshop_items(&[1]),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.reply_to(ReplyId::new(1), "later"),
            Err(HostError::EngineUnavailable)
        );
        assert!(!Blind.drop_reply(ReplyId::new(1)));
    }

    #[test]
    fn a_host_without_a_game_module_has_no_entities_and_no_items() {
        assert_eq!(Blind.entities(true), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.change_entity(70, EntityChange::Free),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.spawn_entity("func_door", &[]),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(Blind.item_classnames(), Err(HostError::EngineUnavailable));
        assert_eq!(
            Blind.spawn_item(1, [0; 3]),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.remove_dropped_items(),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.destroy_kamikaze_timers(),
            Err(HostError::EngineUnavailable)
        );
        assert_eq!(
            Blind.set_weapon_respawn_time(250),
            Err(HostError::EngineUnavailable)
        );
    }

    #[test]
    fn the_error_says_what_is_missing() {
        assert_eq!(
            HostError::NoSuchEntity.to_string(),
            "there is no entity in use with that number"
        );
        assert_eq!(
            HostError::EngineUnavailable.to_string(),
            "the engine is not available"
        );
        assert_eq!(
            HostError::NoSuchPlayer.to_string(),
            "there is no player in that slot"
        );
        assert_eq!(
            HostError::NothingToChange.to_string(),
            "there is nothing to change"
        );
        assert_eq!(
            HostError::Database.to_string(),
            "the database did not answer"
        );
        assert_eq!(
            HostError::NoSuchReply.to_string(),
            "there is no kept channel with that id"
        );
        assert_eq!(
            HostError::InvalidArgument.to_string(),
            "an argument is of a kind that the call does not take"
        );
    }

    #[test]
    fn a_host_without_a_database_cannot_be_asked() {
        assert_eq!(Blind.exists("k"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.get("k"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.set("k", "v"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.del("k"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.sadd("k", "m"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.srem("k", "m"), Err(HostError::EngineUnavailable));
        assert_eq!(Blind.smembers("k"), Err(HostError::EngineUnavailable));
    }
}
