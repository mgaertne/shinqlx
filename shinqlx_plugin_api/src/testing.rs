//! A host to test plugins without a server.
//!
//! [`MemoryHost`] keeps cvars, players and registered commands in memory and records what the plugin
//! does to the server. A test calls the methods of the plugin with the events it wants to see, and
//! runs commands with [`MemoryHost::run_command`]. Permission levels are not simulated: every
//! caller may run every command.
//!
//! A test sets up what the plugin reads with the `with_*` builders and reads what the plugin did
//! with the accessors, `printed()`, `tells_to()`, `changes()`, `executed()` and the like:
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{ClientId, CvarsExt, Host};
//!
//! let host = MemoryHost::default().with_cvar("sample_limit", "15");
//!
//! assert_eq!(host.cvar_or("sample_limit", 10_i32), 15);
//! assert_eq!(host.cvar_or("sample_missing", 10_i32), 10);
//!
//! host.execute("map campgrounds").expect("the console is there");
//! assert_eq!(host.executed(), ["map campgrounds"]);
//! ```

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use core::cell::RefCell;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::command::{
    Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome, CommandSpec,
    ReplyId,
};
use crate::database::{Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};
use crate::demos::{DemoStatus, RecordedDemo};
use crate::entities::{EntityChange, EntityInfo, check_spawn};
use crate::host::{Host, HostError};
use crate::logging::LogLevel;
use crate::maps::MapEntry;
use crate::plugins::PluginError;
use crate::types::{
    ClientId, CvarFlags, GameInfo, PlayerChange, PlayerInfo, PlayerState, VoteCount,
};

struct Registered {
    id: CommandId,
    spec: CommandSpec,
    handler: Arc<dyn CommandHandler>,
}

#[derive(Default)]
struct State {
    cvars: BTreeMap<String, String>,
    cvar_flags: BTreeMap<String, CvarFlags>,
    cvar_limits: BTreeMap<String, (String, String)>,
    players: Vec<PlayerInfo>,
    player_states: BTreeMap<ClientId, PlayerState>,
    game: Option<GameInfo>,
    vote: Option<VoteCount>,
    forced_votes: Vec<bool>,
    executed: Vec<String>,
    outputs: BTreeMap<String, String>,
    kept_replies: BTreeSet<u64>,
    workshop_items: Vec<u64>,
    demo_status: Option<DemoStatus>,
    demos: Vec<RecordedDemo>,
    demo_requests: Vec<(Option<u64>, String)>,
    demos_down: bool,
    maps: Vec<MapEntry>,
    plugins: Vec<String>,
    plugin_failures: Vec<(String, String)>,
    plugin_actions: Vec<String>,
    factories: Vec<String>,
    next_reply: u64,
    later_replies: Vec<(ReplyId, String)>,
    printed: Vec<String>,
    logged: Vec<(LogLevel, String, String)>,
    broadcasts: Vec<String>,
    said: Vec<String>,
    tells: Vec<(ClientId, String)>,
    center_prints: Vec<(ClientId, String)>,
    server_commands: Vec<(ClientId, String)>,
    configstrings: BTreeMap<u32, String>,
    renames: Vec<(ClientId, String)>,
    kicks: Vec<(ClientId, String)>,
    client_commands: Vec<(ClientId, String)>,
    unix_time: Option<f64>,
    changes: Vec<(ClientId, PlayerChange)>,
    entities: Vec<EntityInfo>,
    item_names: Vec<String>,
    entity_changes: Vec<(i32, EntityChange)>,
    spawned: Vec<(String, Vec<(String, String)>)>,
    spawned_items: Vec<(i32, [i32; 3])>,
    world_calls: Vec<String>,
    permissions: BTreeMap<ClientId, i32>,
    texts: BTreeMap<String, String>,
    sets: BTreeMap<String, BTreeSet<String>>,
    hashes: BTreeMap<String, BTreeMap<String, String>>,
    lists: BTreeMap<String, Vec<String>>,
    sorted: BTreeMap<String, Vec<(String, f64)>>,
    database_down: bool,
    console_down: bool,
    commands: Vec<Registered>,
    next_command_id: u64,
}

/// What the commands that ran for a message did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandRun {
    /// What the last command that ran answered.
    pub outcome: CommandOutcome,
    /// What the commands answered in the channel, with the usage if one asked for it.
    pub replies: Vec<String>,
}

/// A host that lives in memory.
#[derive(Default)]
pub struct MemoryHost {
    state: Mutex<State>,
}

impl core::fmt::Debug for MemoryHost {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MemoryHost").finish_non_exhaustive()
    }
}

impl MemoryHost {
    fn change_plugin(&self, action: &str, plugin: &str) -> Result<(), PluginError> {
        let mut state = self.state();
        state.plugin_actions.push(format!("{action} {plugin}"));
        match state
            .plugin_failures
            .iter()
            .find(|(name, _)| name == plugin)
        {
            Some((_, message)) => Err(PluginError::new(message.clone())),
            None => Ok(()),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn database(&self) -> Result<MutexGuard<'_, State>, HostError> {
        let state = self.state();
        if state.database_down {
            Err(HostError::Database)
        } else {
            Ok(state)
        }
    }

    /// Gives the server a cvar with this value.
    #[must_use]
    pub fn with_cvar(self, name: &str, value: &str) -> Self {
        self.state().cvars.insert(name.to_owned(), value.to_owned());
        self
    }

    /// Puts a player on the server.
    #[must_use]
    pub fn with_player(self, player: PlayerInfo) -> Self {
        self.state().players.push(player);
        self
    }

    /// Puts several players on the server.
    ///
    /// ```
    /// use shinqlx_plugin_api::testing::MemoryHost;
    /// use shinqlx_plugin_api::{ClientId, Host, PlayerInfo, Team};
    ///
    /// let host = MemoryHost::default().with_players([
    ///     PlayerInfo::new(ClientId::new(0), "Ada", 1, Team::Red),
    ///     PlayerInfo::new(ClientId::new(1), "Bob", 2, Team::Blue),
    /// ]);
    ///
    /// assert_eq!(host.players().len(), 2);
    /// ```
    #[must_use]
    pub fn with_players(self, players: impl IntoIterator<Item = PlayerInfo>) -> Self {
        self.state().players.extend(players);
        self
    }

    /// Gives the server the prefix of the chat commands, as the cvar `qlx_commandPrefix` sets it.
    #[must_use]
    pub fn with_command_prefix(self, prefix: &str) -> Self {
        self.with_cvar("qlx_commandPrefix", prefix)
    }

    /// Gives the player in the slot a permission level.
    #[must_use]
    pub fn with_permission(self, client_id: ClientId, level: i32) -> Self {
        self.state().permissions.insert(client_id, level);
        self
    }

    /// Puts a text at a key of the database.
    #[must_use]
    pub fn with_text(self, key: &str, value: &str) -> Self {
        self.state().texts.insert(key.to_owned(), value.to_owned());
        self
    }

    /// Puts a member into the set at a key of the database.
    #[must_use]
    pub fn with_member(self, key: &str, member: &str) -> Self {
        self.state()
            .sets
            .entry(key.to_owned())
            .or_default()
            .insert(member.to_owned());
        self
    }

    /// Puts a field with a text into the hash at a key of the database.
    #[must_use]
    pub fn with_field(self, key: &str, field: &str, value: &str) -> Self {
        self.state()
            .hashes
            .entry(key.to_owned())
            .or_default()
            .insert(field.to_owned(), value.to_owned());
        self
    }

    /// Puts an item at the back of the list at a key of the database.
    #[must_use]
    pub fn with_item(self, key: &str, item: &str) -> Self {
        self.state()
            .lists
            .entry(key.to_owned())
            .or_default()
            .push(item.to_owned());
        self
    }

    /// Puts a member with a score into the sorted set at a key of the database.
    #[must_use]
    pub fn with_scored(self, key: &str, member: &str, score: f64) -> Self {
        put_scored(
            self.state().sorted.entry(key.to_owned()).or_default(),
            member,
            score,
        );
        self
    }

    /// Makes the database refuse every call, as one that is not reachable.
    #[must_use]
    pub fn with_database_down(self) -> Self {
        self.state().database_down = true;
        self
    }

    /// Makes the console refuse the commands whose output is read, as one the engine does not run.
    #[must_use]
    pub fn with_console_down(self) -> Self {
        self.state().console_down = true;
        self
    }

    /// The text at a key of the database, as the plugin left it.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<String> {
        self.state().texts.get(key).cloned()
    }

    /// The text of a field of the hash at a key of the database, as the plugin left it.
    #[must_use]
    pub fn field(&self, key: &str, field: &str) -> Option<String> {
        self.state()
            .hashes
            .get(key)
            .and_then(|fields| fields.get(field))
            .cloned()
    }

    /// The items of the list at a key of the database, as the plugin left them.
    #[must_use]
    pub fn list(&self, key: &str) -> Vec<String> {
        self.state().lists.get(key).cloned().unwrap_or_default()
    }

    /// The score of a member of the sorted set at a key of the database, as the plugin left it.
    #[must_use]
    pub fn score(&self, key: &str, member: &str) -> Option<f64> {
        self.state().sorted.get(key).and_then(|members| {
            members
                .iter()
                .find(|(name, _)| name == member)
                .map(|(_, score)| *score)
        })
    }

    /// Tells how the player in the slot is doing.
    #[must_use]
    pub fn with_player_state(self, client_id: ClientId, state: PlayerState) -> Self {
        self.state().player_states.insert(client_id, state);
        self
    }

    /// Lets a game run on the server.
    #[must_use]
    pub fn with_game(self, game: GameInfo) -> Self {
        self.state().game = Some(game);
        self
    }

    /// Lets a vote run with the votes so far.
    #[must_use]
    pub fn with_vote(self, yes: i32, no: i32) -> Self {
        self.state().vote = Some(VoteCount::new(yes, no));
        self
    }

    /// Sets the workshop items of the game.
    #[must_use]
    pub fn with_workshop_items(self, items: &[u64]) -> Self {
        self.state().workshop_items = items.to_vec();
        self
    }

    /// Sets the state of the recorder and the recordings the host knows, the oldest first.
    #[must_use]
    pub fn with_demos(self, status: DemoStatus, recordings: &[RecordedDemo]) -> Self {
        {
            let mut state = self.state();
            state.demo_status = Some(status);
            state.demos = recordings.to_vec();
        }
        self
    }

    /// Sets the maps a vote can name and the ids of the factories the host knows.
    #[must_use]
    pub fn with_maps(self, maps: &[MapEntry], factories: &[&str]) -> Self {
        {
            let mut state = self.state();
            state.maps = maps.to_vec();
            state.factories = factories.iter().map(|id| (*id).to_owned()).collect();
        }
        self
    }

    /// Sets the plugins that are loaded.
    #[must_use]
    pub fn with_plugins(self, plugins: &[&str]) -> Self {
        self.state().plugins = plugins.iter().map(|plugin| (*plugin).to_owned()).collect();
        self
    }

    /// Lets every action on the plugin fail with the message.
    #[must_use]
    pub fn with_plugin_failure(self, plugin: &str, message: &str) -> Self {
        self.state()
            .plugin_failures
            .push((plugin.to_owned(), message.to_owned()));
        self
    }

    /// What the plugins did to the plugins, in order, for example `load ban` or `load_preset`.
    #[must_use]
    pub fn plugin_actions(&self) -> Vec<String> {
        self.state().plugin_actions.clone()
    }

    /// Lets reading the recordings and asking to keep one fail, like a recorder whose files cannot
    /// be read.
    #[must_use]
    pub fn with_demos_down(self) -> Self {
        self.state().demos_down = true;
        self
    }

    /// The requests to keep a recording that the plugins made, with the SteamID and the reason.
    #[must_use]
    pub fn demo_requests(&self) -> Vec<(Option<u64>, String)> {
        self.state().demo_requests.clone()
    }

    /// What the plugins said with `reply_to` in a kept channel, in order.
    #[must_use]
    pub fn later_replies(&self) -> Vec<(ReplyId, String)> {
        self.state().later_replies.clone()
    }

    /// The channels that commands kept and the plugins have not given up.
    #[must_use]
    pub fn kept_replies(&self) -> Vec<ReplyId> {
        self.state()
            .kept_replies
            .iter()
            .copied()
            .map(ReplyId::new)
            .collect()
    }

    /// Lets the console print `output` when the command runs, for `execute_with_output`.
    #[must_use]
    pub fn with_output(self, command: &str, output: &str) -> Self {
        self.state()
            .outputs
            .insert(command.to_owned(), output.to_owned());
        self
    }

    /// How the votes were forced, `true` for yes, in order.
    #[must_use]
    pub fn forced_votes(&self) -> Vec<bool> {
        self.state().forced_votes.clone()
    }

    /// The commands that the plugin ran in the console.
    #[must_use]
    pub fn executed(&self) -> Vec<String> {
        self.state().executed.clone()
    }

    /// The flags that the cvar was created with, `None` if the plugin did not create it.
    #[must_use]
    pub fn cvar_flags_of(&self, name: &str) -> Option<CvarFlags> {
        self.state().cvar_flags.get(name).copied()
    }

    /// The minimum and the maximum that the plugin gave the cvar.
    #[must_use]
    pub fn cvar_limits_of(&self, name: &str) -> Option<(String, String)> {
        self.state().cvar_limits.get(name).cloned()
    }

    /// The texts that the plugin printed on the console.
    #[must_use]
    pub fn printed(&self) -> Vec<String> {
        self.state().printed.clone()
    }

    /// The lines that the plugin wrote to the log, with the level and the name of the plugin.
    #[must_use]
    pub fn logged(&self) -> Vec<(LogLevel, String, String)> {
        self.state().logged.clone()
    }

    /// The server commands that the plugin sent to every client.
    #[must_use]
    pub fn broadcasts(&self) -> Vec<String> {
        self.state().broadcasts.clone()
    }

    /// The messages that the plugin said in the chat of everybody.
    #[must_use]
    pub fn said(&self) -> Vec<String> {
        self.state().said.clone()
    }

    /// The messages that the plugin told to one player, with the slot.
    #[must_use]
    pub fn tells(&self) -> Vec<(ClientId, String)> {
        self.state().tells.clone()
    }

    /// The messages that the plugin told to one player, whoever it was.
    #[must_use]
    pub fn tell_texts(&self) -> Vec<String> {
        self.state()
            .tells
            .iter()
            .map(|(_, text)| text.clone())
            .collect()
    }

    /// The messages that the plugin told to this player.
    #[must_use]
    pub fn tells_to(&self, client_id: ClientId) -> Vec<String> {
        self.state()
            .tells
            .iter()
            .filter(|(id, _)| *id == client_id)
            .map(|(_, text)| text.clone())
            .collect()
    }

    /// The messages that the plugin showed in the middle of the screen of one player, with the slot.
    #[must_use]
    pub fn center_prints(&self) -> Vec<(ClientId, String)> {
        self.state().center_prints.clone()
    }

    /// The server commands that the plugin sent to one player, with the slot.
    #[must_use]
    pub fn server_commands(&self) -> Vec<(ClientId, String)> {
        self.state().server_commands.clone()
    }

    /// The names that the plugin gave to players, with the slot, in order.
    #[must_use]
    pub fn renames(&self) -> Vec<(ClientId, String)> {
        self.state().renames.clone()
    }

    /// Gives the game a configstring with this value.
    #[must_use]
    pub fn with_configstring(self, index: u32, value: &str) -> Self {
        self.state().configstrings.insert(index, value.to_owned());
        self
    }

    /// Sets the Unix time that the host tells. Without it, the host tells a fixed time in November
    /// 2023, so tests do not depend on the clock.
    #[must_use]
    pub fn with_unix_time(self, seconds: f64) -> Self {
        self.state().unix_time = Some(seconds);
        self
    }

    /// The commands that the plugin had the server run for a client, with the slot.
    #[must_use]
    pub fn client_commands(&self) -> Vec<(ClientId, String)> {
        self.state().client_commands.clone()
    }

    /// The players that the plugin kicked, with the reason.
    #[must_use]
    pub fn kicks(&self) -> Vec<(ClientId, String)> {
        self.state().kicks.clone()
    }

    /// The changes that the plugin made to players, in order.
    #[must_use]
    pub fn changes(&self) -> Vec<(ClientId, PlayerChange)> {
        self.state().changes.clone()
    }

    /// Adds an entity of the game; a spawned entity gets the number above the highest one.
    #[must_use]
    pub fn with_entity(self, entity: EntityInfo) -> Self {
        self.state().entities.push(entity);
        self
    }

    /// Sets the classnames of the items; the first one is the item `1`.
    #[must_use]
    pub fn with_item_classnames(self, classnames: &[&str]) -> Self {
        self.state().item_names = classnames.iter().map(|name| (*name).to_owned()).collect();
        self
    }

    /// The changes that the plugin made to entities, in order.
    #[must_use]
    pub fn entity_changes(&self) -> Vec<(i32, EntityChange)> {
        self.state().entity_changes.clone()
    }

    /// The classnames and keys of the entities that the plugin spawned, in order.
    #[must_use]
    pub fn spawned_entities(&self) -> Vec<(String, Vec<(String, String)>)> {
        self.state().spawned.clone()
    }

    /// The items that the plugin spawned, with the position, in order.
    #[must_use]
    pub fn spawned_items(&self) -> Vec<(i32, [i32; 3])> {
        self.state().spawned_items.clone()
    }

    /// What the plugin did to the whole world, in order: `remove_dropped_items`,
    /// `destroy_kamikaze_timers` and `weapon_respawn_time` with the time.
    #[must_use]
    pub fn world_calls(&self) -> Vec<String> {
        self.state().world_calls.clone()
    }

    /// The commands that are registered, in the order of their registration.
    #[must_use]
    pub fn registered_commands(&self) -> Vec<CommandSpec> {
        self.state()
            .commands
            .iter()
            .map(|registered| registered.spec.clone())
            .collect()
    }

    /// Runs the commands that match the message the way the server would, by priority and then by
    /// registration. `None` if no command matched.
    #[must_use]
    pub fn run_command(
        &self,
        caller: ClientId,
        channel: Channel,
        message: &str,
    ) -> Option<CommandRun> {
        let typed = message.split_whitespace().next()?;
        let prefix = self.state().cvars.get("qlx_commandPrefix").cloned();
        let mut matching = self
            .state()
            .commands
            .iter()
            .filter(|registered| matches(&registered.spec, typed, prefix.as_deref(), channel))
            .map(|registered| {
                (
                    registered.spec.priority,
                    registered.spec.usage.clone(),
                    Arc::clone(&registered.handler),
                )
            })
            .collect::<Vec<_>>();
        matching.sort_by_key(|(priority, _, _)| *priority);

        let replies = RefCell::new(Vec::new());
        let reply = |text: &str| replies.borrow_mut().push(text.to_owned());
        let keep = || {
            let mut state = self.state();
            state.next_reply += 1;
            let id = state.next_reply;
            state.kept_replies.insert(id);
            Some(ReplyId::new(id))
        };
        let mut outcome = None;
        for (_, usage, handler) in matching {
            let context = CommandContext::new(
                caller,
                channel,
                message.split_whitespace().collect(),
                self,
                &reply,
            )
            .with_keeper(&keep);
            let answer = handler.run(&context);
            outcome = Some(answer);
            match answer {
                CommandOutcome::Stop | CommandOutcome::StopAll => break,
                CommandOutcome::Usage if !usage.is_empty() => {
                    reply(&format!("^7Usage: ^6{} {usage}", typed.to_lowercase()));
                }
                _ => (),
            }
        }
        outcome.map(|outcome| CommandRun {
            outcome,
            replies: replies.into_inner(),
        })
    }
}

fn matches(spec: &CommandSpec, typed: &str, prefix: Option<&str>, channel: Channel) -> bool {
    let name = if spec.prefix {
        typed.strip_prefix(prefix.unwrap_or("!"))
    } else {
        Some(typed)
    };
    name.map(str::to_lowercase)
        .is_some_and(|name| spec.names.iter().any(|own| own.to_lowercase() == name))
        && (spec.channels.is_empty() || spec.channels.contains(&channel))
        && !spec.exclude_channels.contains(&channel)
}

impl Keyspace for MemoryHost {
    fn exists(&self, key: &str) -> Result<bool, HostError> {
        let state = self.database()?;
        Ok(state.texts.contains_key(key)
            || state.sets.contains_key(key)
            || state.hashes.contains_key(key)
            || state.lists.contains_key(key)
            || state.sorted.contains_key(key))
    }

    fn del(&self, key: &str) -> Result<bool, HostError> {
        let mut state = self.database()?;
        let text = state.texts.remove(key).is_some();
        let set = state.sets.remove(key).is_some();
        let hash = state.hashes.remove(key).is_some();
        let list = state.lists.remove(key).is_some();
        let sorted = state.sorted.remove(key).is_some();
        Ok(text || set || hash || list || sorted)
    }

    fn key_type(&self, key: &str) -> Result<KeyType, HostError> {
        let state = self.database()?;
        Ok(if state.texts.contains_key(key) {
            KeyType::Text
        } else if state.sets.contains_key(key) {
            KeyType::Set
        } else if state.hashes.contains_key(key) {
            KeyType::Hash
        } else if state.lists.contains_key(key) {
            KeyType::List
        } else if state.sorted.contains_key(key) {
            KeyType::SortedSet
        } else {
            KeyType::Missing
        })
    }

    fn keys(&self, pattern: &str) -> Result<Vec<String>, HostError> {
        let state = self.database()?;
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
}

impl Strings for MemoryHost {
    fn get(&self, key: &str) -> Result<Option<String>, HostError> {
        let state = self.database()?;
        Ok(state.texts.get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), HostError> {
        self.database()?
            .texts
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn set_nx(&self, key: &str, value: &str) -> Result<bool, HostError> {
        let mut state = self.database()?;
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

    fn mget(&self, keys: &[&str]) -> Result<Vec<Option<String>>, HostError> {
        let state = self.database()?;
        Ok(keys
            .iter()
            .map(|key| state.texts.get(*key).cloned())
            .collect())
    }

    fn incr_by(&self, key: &str, delta: i64) -> Result<i64, HostError> {
        let mut state = self.database()?;
        let current = match state.texts.get(key) {
            Some(text) => text.parse::<i64>().map_err(|_| HostError::Database)?,
            None => 0,
        };
        let number = current.checked_add(delta).ok_or(HostError::Database)?;
        state.texts.insert(key.to_owned(), number.to_string());
        Ok(number)
    }
}

impl Sets for MemoryHost {
    fn sadd(&self, key: &str, member: &str) -> Result<bool, HostError> {
        Ok(self
            .database()?
            .sets
            .entry(key.to_owned())
            .or_default()
            .insert(member.to_owned()))
    }

    fn srem(&self, key: &str, member: &str) -> Result<bool, HostError> {
        Ok(self
            .database()?
            .sets
            .get_mut(key)
            .is_some_and(|set| set.remove(member)))
    }

    fn smembers(&self, key: &str) -> Result<Vec<String>, HostError> {
        Ok(self
            .database()?
            .sets
            .get(key)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default())
    }

    fn sismember(&self, key: &str, member: &str) -> Result<bool, HostError> {
        Ok(self
            .database()?
            .sets
            .get(key)
            .is_some_and(|set| set.contains(member)))
    }
}

impl Hashes for MemoryHost {
    fn hget(&self, key: &str, field: &str) -> Result<Option<String>, HostError> {
        Ok(self
            .database()?
            .hashes
            .get(key)
            .and_then(|fields| fields.get(field))
            .cloned())
    }

    fn hset(&self, key: &str, field: &str, value: &str) -> Result<bool, HostError> {
        Ok(self
            .database()?
            .hashes
            .entry(key.to_owned())
            .or_default()
            .insert(field.to_owned(), value.to_owned())
            .is_none())
    }

    fn hdel(&self, key: &str, field: &str) -> Result<bool, HostError> {
        let mut state = self.database()?;
        let Some(fields) = state.hashes.get_mut(key) else {
            return Ok(false);
        };
        let removed = fields.remove(field).is_some();
        if fields.is_empty() {
            state.hashes.remove(key);
        }
        Ok(removed)
    }

    fn hincr_by(&self, key: &str, field: &str, delta: i64) -> Result<i64, HostError> {
        let mut state = self.database()?;
        let fields = state.hashes.entry(key.to_owned()).or_default();
        let current = match fields.get(field) {
            Some(text) => text.parse::<i64>().map_err(|_| HostError::Database)?,
            None => 0,
        };
        let number = current.checked_add(delta).ok_or(HostError::Database)?;
        fields.insert(field.to_owned(), number.to_string());
        Ok(number)
    }

    fn hgetall(&self, key: &str) -> Result<Vec<(String, String)>, HostError> {
        Ok(self
            .database()?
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
}

impl Lists for MemoryHost {
    fn lpush(&self, key: &str, value: &str) -> Result<usize, HostError> {
        let mut state = self.database()?;
        let items = state.lists.entry(key.to_owned()).or_default();
        items.insert(0, value.to_owned());
        Ok(items.len())
    }

    fn rpush(&self, key: &str, value: &str) -> Result<usize, HostError> {
        let mut state = self.database()?;
        let items = state.lists.entry(key.to_owned()).or_default();
        items.push(value.to_owned());
        Ok(items.len())
    }

    fn lrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<String>, HostError> {
        Ok(self
            .database()?
            .lists
            .get(key)
            .map(|items| items[list_window(items.len(), start, stop)].to_vec())
            .unwrap_or_default())
    }

    fn lrange_many(
        &self,
        keys: &[&str],
        start: i64,
        stop: i64,
    ) -> Result<Vec<Vec<String>>, HostError> {
        let state = self.database()?;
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

    fn lindex(&self, key: &str, index: i64) -> Result<Option<String>, HostError> {
        Ok(self.database()?.lists.get(key).and_then(|items| {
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

    fn llen(&self, key: &str) -> Result<usize, HostError> {
        Ok(self.database()?.lists.get(key).map_or(0, Vec::len))
    }

    fn ltrim(&self, key: &str, start: i64, stop: i64) -> Result<(), HostError> {
        let mut state = self.database()?;
        if let Some(items) = state.lists.get_mut(key) {
            let window = list_window(items.len(), start, stop);
            *items = items[window].to_vec();
            if items.is_empty() {
                state.lists.remove(key);
            }
        }
        Ok(())
    }
}

/// The part of a list of the length that `start` to `stop` name, both included, where a negative
/// index counts from the back; empty if they name nothing.
fn list_window(length: usize, start: i64, stop: i64) -> core::ops::Range<usize> {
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

impl SortedSets for MemoryHost {
    fn zadd(&self, key: &str, member: &str, score: f64) -> Result<bool, HostError> {
        Ok(put_scored(
            self.database()?.sorted.entry(key.to_owned()).or_default(),
            member,
            score,
        ))
    }

    fn zrem(&self, key: &str, member: &str) -> Result<bool, HostError> {
        let mut state = self.database()?;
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

    fn zrange_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<Vec<(String, f64)>, HostError> {
        Ok(self
            .database()?
            .sorted
            .get(key)
            .into_iter()
            .flatten()
            .filter(|(_, score)| (min..=max).contains(score))
            .cloned()
            .collect())
    }

    fn zcard(&self, key: &str) -> Result<usize, HostError> {
        Ok(self.database()?.sorted.get(key).map_or(0, Vec::len))
    }

    fn zincr_by(&self, key: &str, member: &str, delta: f64) -> Result<f64, HostError> {
        let mut state = self.database()?;
        let members = state.sorted.entry(key.to_owned()).or_default();
        let current = members
            .iter()
            .find(|(name, _)| name == member)
            .map_or(0.0, |(_, score)| *score);
        let score = current + delta;
        put_scored(members, member, score);
        Ok(score)
    }

    fn zrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<(String, f64)>, HostError> {
        Ok(self
            .database()?
            .sorted
            .get(key)
            .map(|members| members[list_window(members.len(), start, stop)].to_vec())
            .unwrap_or_default())
    }

    fn zrevrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<(String, f64)>, HostError> {
        Ok(self
            .database()?
            .sorted
            .get(key)
            .map(|members| {
                let mut highest_first = members.clone();
                highest_first.reverse();
                highest_first[list_window(members.len(), start, stop)].to_vec()
            })
            .unwrap_or_default())
    }

    fn zscore(&self, key: &str, member: &str) -> Result<Option<f64>, HostError> {
        Ok(self.database()?.sorted.get(key).and_then(|members| {
            members
                .iter()
                .find(|(name, _)| name == member)
                .map(|(_, score)| *score)
        }))
    }

    fn zrem_range_by_score(&self, key: &str, min: f64, max: f64) -> Result<usize, HostError> {
        let mut state = self.database()?;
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

/// Puts the member at the score, keeping the members in the order of their scores and, for the same
/// score, of their names; `true` if the member is new.
/// The time in UTC as the server shows local times, `2025-12-31 23:59:59`.
fn utc_time(epoch_seconds: i64) -> String {
    let seconds = epoch_seconds.rem_euclid(86_400);
    let shifted = epoch_seconds.div_euclid(86_400) + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    )
}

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

/// Whether the text matches the pattern, where `*` stands for any text and `?` for any character.
fn glob_matches(pattern: &str, text: &str) -> bool {
    fn matches(pattern: &[char], text: &[char]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            Some((&'*', rest)) => (0..=text.len()).any(|skipped| matches(rest, &text[skipped..])),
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

impl Host for MemoryHost {
    fn cvar(&self, name: &str) -> Result<Option<String>, HostError> {
        Ok(self.state().cvars.get(name).cloned())
    }

    fn set_cvar(&self, name: &str, value: &str) -> Result<(), HostError> {
        self.state().cvars.insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn create_cvar(&self, name: &str, value: &str, flags: CvarFlags) -> Result<bool, HostError> {
        let mut state = self.state();
        if state.cvars.contains_key(name) {
            return Ok(false);
        }
        state.cvars.insert(name.to_owned(), value.to_owned());
        state.cvar_flags.insert(name.to_owned(), flags);
        Ok(true)
    }

    fn create_limited_cvar(
        &self,
        name: &str,
        value: &str,
        minimum: &str,
        maximum: &str,
        flags: CvarFlags,
    ) -> Result<bool, HostError> {
        let mut state = self.state();
        let created = !state.cvars.contains_key(name);
        if created {
            state.cvars.insert(name.to_owned(), value.to_owned());
            state.cvar_flags.insert(name.to_owned(), flags);
        }
        state
            .cvar_limits
            .insert(name.to_owned(), (minimum.to_owned(), maximum.to_owned()));
        Ok(created)
    }

    fn execute(&self, command: &str) -> Result<(), HostError> {
        self.state().executed.push(command.to_owned());
        Ok(())
    }

    fn demo_status(&self) -> DemoStatus {
        self.state()
            .demo_status
            .clone()
            .unwrap_or_else(DemoStatus::unavailable)
    }

    fn load_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin("load", plugin)?;
        self.state().plugins.push(plugin.to_owned());
        Ok(())
    }

    fn unload_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin("unload", plugin)?;
        self.state().plugins.retain(|loaded| loaded != plugin);
        Ok(())
    }

    fn reload_plugin(&self, plugin: &str) -> Result<(), PluginError> {
        self.change_plugin("reload", plugin)
    }

    fn load_preset_plugins(&self) -> Result<(), PluginError> {
        self.change_plugin("load_preset", "")
    }

    fn loaded_plugins(&self) -> Vec<String> {
        self.state().plugins.clone()
    }

    fn votable_maps(&self) -> Vec<MapEntry> {
        self.state().maps.clone()
    }

    fn factory_ids(&self) -> Vec<String> {
        self.state().factories.clone()
    }

    fn entities(&self, in_use_only: bool) -> Result<Vec<EntityInfo>, HostError> {
        Ok(self
            .state()
            .entities
            .iter()
            .filter(|entity| !in_use_only || entity.in_use)
            .cloned()
            .collect())
    }

    fn change_entity(&self, entity_id: i32, change: EntityChange) -> Result<(), HostError> {
        let mut state = self.state();
        let entity = state
            .entities
            .iter_mut()
            .find(|entity| entity.id == entity_id && entity.in_use)
            .ok_or(HostError::NoSuchEntity)?;
        match change {
            EntityChange::Free => entity.in_use = false,
            EntityChange::Move(position) => entity.position = position,
            EntityChange::ReplaceItem(_) if !entity.is_item() => {
                return Err(HostError::InvalidArgument);
            }
            EntityChange::ReplaceItem(_) => {}
        }
        state.entity_changes.push((entity_id, change));
        Ok(())
    }

    fn spawn_entity(
        &self,
        classname: &str,
        keys: &[(&str, &str)],
    ) -> Result<Option<EntityInfo>, HostError> {
        check_spawn(classname, keys)?;
        let mut state = self.state();
        let id = state
            .entities
            .iter()
            .map(|entity| entity.id + 1)
            .max()
            .unwrap_or(0)
            .max(64);
        let entity = EntityInfo::new(id, classname, 0, [0.0; 3], true);
        state.entities.push(entity.clone());
        state.spawned.push((
            classname.to_owned(),
            keys.iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        ));
        Ok(Some(entity))
    }

    fn item_classnames(&self) -> Result<Vec<String>, HostError> {
        Ok(self.state().item_names.clone())
    }

    fn spawn_item(&self, item_id: i32, position: [i32; 3]) -> Result<(), HostError> {
        let mut state = self.state();
        let known =
            usize::try_from(item_id).is_ok_and(|id| (1..=state.item_names.len()).contains(&id));
        if !known {
            return Err(HostError::InvalidArgument);
        }
        state.spawned_items.push((item_id, position));
        Ok(())
    }

    fn remove_dropped_items(&self) -> Result<(), HostError> {
        self.state()
            .world_calls
            .push("remove_dropped_items".to_owned());
        Ok(())
    }

    fn destroy_kamikaze_timers(&self) -> Result<(), HostError> {
        self.state()
            .world_calls
            .push("destroy_kamikaze_timers".to_owned());
        Ok(())
    }

    fn set_weapon_respawn_time(&self, respawn_time: i32) -> Result<(), HostError> {
        if respawn_time < 0 {
            return Err(HostError::InvalidArgument);
        }
        self.state()
            .world_calls
            .push(format!("weapon_respawn_time {respawn_time}"));
        Ok(())
    }

    fn recordings(&self) -> Result<Vec<RecordedDemo>, HostError> {
        let state = self.state();
        if state.demos_down {
            return Err(HostError::EngineUnavailable);
        }
        Ok(state.demos.clone())
    }

    fn request_demo(
        &self,
        requested_by: Option<u64>,
        reason: &str,
    ) -> Result<Option<RecordedDemo>, HostError> {
        let mut state = self.state();
        if state.demos_down {
            return Err(HostError::EngineUnavailable);
        }
        state.demo_requests.push((requested_by, reason.to_owned()));
        let kept = state
            .demo_status
            .as_ref()
            .and_then(|status| status.current.clone())
            .or_else(|| state.demos.last().cloned());
        Ok(kept)
    }

    fn workshop_items(&self) -> Result<Vec<u64>, HostError> {
        Ok(self.state().workshop_items.clone())
    }

    fn set_workshop_items(&self, items: &[u64]) -> Result<(), HostError> {
        self.state().workshop_items = items.to_vec();
        Ok(())
    }

    fn reply_to(&self, id: ReplyId, message: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state.kept_replies.contains(&id.get()) {
            return Err(HostError::NoSuchReply);
        }
        state.later_replies.push((id, message.to_owned()));
        Ok(())
    }

    fn drop_reply(&self, id: ReplyId) -> bool {
        self.state().kept_replies.remove(&id.get())
    }

    fn execute_with_output(&self, command: &str) -> Result<String, HostError> {
        let mut state = self.state();
        if state.console_down {
            return Err(HostError::EngineUnavailable);
        }
        state.executed.push(command.to_owned());
        Ok(state.outputs.get(command).cloned().unwrap_or_default())
    }

    fn print(&self, text: &str) -> Result<(), HostError> {
        self.state().printed.push(text.to_owned());
        Ok(())
    }

    fn log(&self, level: LogLevel, plugin: &str, message: &str) {
        self.state()
            .logged
            .push((level, plugin.to_owned(), message.to_owned()));
    }

    fn broadcast(&self, command: &str) -> Result<(), HostError> {
        self.state().broadcasts.push(command.to_owned());
        Ok(())
    }

    fn say(&self, message: &str) -> Result<(), HostError> {
        self.state().said.push(message.to_owned());
        Ok(())
    }

    fn tell(&self, client_id: ClientId, message: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.tells.push((client_id, message.to_owned()));
        Ok(())
    }

    fn center_print(&self, client_id: ClientId, message: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.center_prints.push((client_id, message.to_owned()));
        Ok(())
    }

    fn send_server_command(&self, client_id: ClientId, command: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.server_commands.push((client_id, command.to_owned()));
        Ok(())
    }

    fn configstring(&self, index: u32) -> Result<String, HostError> {
        Ok(self
            .state()
            .configstrings
            .get(&index)
            .cloned()
            .unwrap_or_default())
    }

    fn set_configstring(&self, index: u32, value: &str) -> Result<(), HostError> {
        self.state().configstrings.insert(index, value.to_owned());
        Ok(())
    }

    fn set_player_name(&self, client_id: ClientId, name: &str) -> Result<(), HostError> {
        let mut state = self.state();
        let player = state
            .players
            .iter_mut()
            .find(|player| player.client_id == client_id)
            .ok_or(HostError::NoSuchPlayer)?;
        player.name = name.to_owned();
        state.renames.push((client_id, name.to_owned()));
        Ok(())
    }

    fn kick(&self, client_id: ClientId, reason: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.kicks.push((client_id, reason.to_owned()));
        state.players.retain(|player| player.client_id != client_id);
        Ok(())
    }

    fn client_command(&self, client_id: ClientId, command: &str) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.client_commands.push((client_id, command.to_owned()));
        Ok(())
    }

    fn unix_time(&self) -> f64 {
        self.state().unix_time.unwrap_or(1_700_000_000.0)
    }

    fn local_time(&self, epoch_seconds: i64) -> Result<String, HostError> {
        Ok(utc_time(epoch_seconds))
    }

    fn change_player(&self, client_id: ClientId, change: PlayerChange) -> Result<(), HostError> {
        let mut state = self.state();
        if !state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
        {
            return Err(HostError::NoSuchPlayer);
        }
        state.changes.push((client_id, change));
        Ok(())
    }

    fn permission(&self, client_id: ClientId) -> Option<i32> {
        let state = self.state();
        state
            .players
            .iter()
            .any(|player| player.client_id == client_id)
            .then(|| {
                state
                    .permissions
                    .get(&client_id)
                    .copied()
                    .unwrap_or_default()
            })
    }

    fn player(&self, client_id: ClientId) -> Option<PlayerInfo> {
        self.state()
            .players
            .iter()
            .find(|player| player.client_id == client_id)
            .cloned()
    }

    fn players(&self) -> Vec<PlayerInfo> {
        self.state().players.clone()
    }

    fn player_state(&self, client_id: ClientId) -> Option<PlayerState> {
        self.state().player_states.get(&client_id).copied()
    }

    fn game(&self) -> Option<GameInfo> {
        self.state().game.clone()
    }

    fn vote(&self) -> Option<VoteCount> {
        self.state().vote
    }

    fn force_vote(&self, pass: bool) -> Result<bool, HostError> {
        let mut state = self.state();
        if state.vote.take().is_none() {
            return Ok(false);
        }
        state.forced_votes.push(pass);
        Ok(true)
    }

    fn register_command(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError> {
        if spec.names.is_empty() {
            return Err(CommandError::NoName);
        }
        let mut state = self.state();
        let taken = state
            .commands
            .iter()
            .filter(|registered| Arc::ptr_eq(&registered.handler, &handler))
            .flat_map(|registered| registered.spec.names.iter())
            .find(|name| spec.names.contains(name));
        if let Some(name) = taken {
            return Err(CommandError::AlreadyRegistered(name.clone()));
        }

        let id = CommandId::new(state.next_command_id);
        state.next_command_id += 1;
        state.commands.push(Registered { id, spec, handler });
        Ok(id)
    }

    fn unregister_command(&self, id: CommandId) -> bool {
        let mut state = self.state();
        let before = state.commands.len();
        state.commands.retain(|registered| registered.id != id);
        state.commands.len() != before
    }
}

#[cfg(test)]
mod memory_host_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::MemoryHost;
    use crate::command::{
        Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome,
        CommandSpec, Priority,
    };
    use crate::database::{Hashes, Keyspace, Lists, Sets, SortedSets, Strings};
    use crate::host::{Host, HostError};
    use crate::types::{
        ClientId, GameInfo, GameState, PlayerChange, PlayerInfo, PlayerState, Team,
    };

    const CALLER: ClientId = ClientId::new(2);

    fn answering(outcome: CommandOutcome) -> Arc<dyn CommandHandler> {
        Arc::new(move |_: &CommandContext<'_>| outcome)
    }

    #[test]
    fn the_host_reads_and_sets_cvars() {
        let host = MemoryHost::default().with_cvar("sv_hostname", "arena");

        assert_eq!(host.cvar("sv_hostname"), Ok(Some("arena".to_owned())));
        assert_eq!(host.cvar("unknown"), Ok(None));
        assert_eq!(host.set_cvar("sv_hostname", "crimson"), Ok(()));
        assert_eq!(host.cvar("sv_hostname"), Ok(Some("crimson".to_owned())));
    }

    #[test]
    fn the_host_records_what_the_plugin_does() {
        let host = MemoryHost::default();

        assert_eq!(host.execute("map campgrounds"), Ok(()));
        assert_eq!(host.print("hello"), Ok(()));
        assert_eq!(host.broadcast("cp \"hi\""), Ok(()));
        assert_eq!(host.say("hello all"), Ok(()));

        assert_eq!(host.executed(), ["map campgrounds"]);
        assert_eq!(host.printed(), ["hello"]);
        assert_eq!(host.broadcasts(), ["cp \"hi\""]);
        assert_eq!(host.said(), ["hello all"]);
    }

    #[test]
    fn the_host_records_what_it_shows_to_a_player() {
        let host = MemoryHost::default().with_player(PlayerInfo::new(
            ClientId::new(3),
            "^1carol",
            33,
            Team::Red,
        ));

        assert_eq!(host.tell(ClientId::new(3), "psst"), Ok(()));
        assert_eq!(host.center_print(ClientId::new(3), "look"), Ok(()));
        assert_eq!(
            host.send_server_command(ClientId::new(3), "playSound a.wav"),
            Ok(())
        );

        assert_eq!(
            host.server_commands(),
            [(ClientId::new(3), "playSound a.wav".to_owned())]
        );
        assert_eq!(host.tells(), [(ClientId::new(3), "psst".to_owned())]);
        assert_eq!(
            host.center_prints(),
            [(ClientId::new(3), "look".to_owned())]
        );
    }

    #[test]
    fn the_host_records_what_is_done_to_a_player() {
        let host = MemoryHost::default()
            .with_player(PlayerInfo::new(ClientId::new(3), "^1carol", 33, Team::Red))
            .with_permission(ClientId::new(3), 4);

        assert_eq!(host.permission(ClientId::new(3)), Some(4));
        assert_eq!(
            host.change_player(ClientId::new(3), PlayerChange::Health(50)),
            Ok(())
        );
        assert_eq!(host.client_command(ClientId::new(3), "say hi"), Ok(()));
        assert_eq!(host.kick(ClientId::new(3), "bye"), Ok(()));
        assert_eq!(
            host.client_command(ClientId::new(3), "say hi"),
            Err(HostError::NoSuchPlayer)
        );

        assert_eq!(
            host.changes(),
            [(ClientId::new(3), PlayerChange::Health(50))]
        );
        assert_eq!(host.kicks(), [(ClientId::new(3), "bye".to_owned())]);
        assert_eq!(
            host.client_commands(),
            [(ClientId::new(3), "say hi".to_owned())]
        );
        assert_eq!(host.player(ClientId::new(3)), None);
    }

    #[test]
    fn the_host_tells_a_fixed_time_unless_it_is_given_one() {
        assert_eq!(MemoryHost::default().unix_time(), 1_700_000_000.0);
        assert_eq!(MemoryHost::default().with_unix_time(42.5).unix_time(), 42.5);
    }

    #[rstest]
    #[case(0, "1970-01-01 00:00:00")]
    #[case(86_399, "1970-01-01 23:59:59")]
    #[case(951_782_400, "2000-02-29 00:00:00")]
    #[case(1_700_000_000, "2023-11-14 22:13:20")]
    #[case(-1, "1969-12-31 23:59:59")]
    fn the_host_tells_the_time_in_utc(#[case] epoch: i64, #[case] expected: &str) {
        assert_eq!(
            MemoryHost::default().local_time(epoch).as_deref(),
            Ok(expected)
        );
    }

    #[test]
    fn the_database_of_the_host_keeps_texts_and_sets() {
        let host = MemoryHost::default()
            .with_text("a", "1")
            .with_member("s", "x");

        assert_eq!(host.get("a"), Ok(Some("1".to_owned())));
        assert_eq!(host.get("none"), Ok(None));
        assert_eq!(host.set("b", "2"), Ok(()));
        assert_eq!(host.text("b"), Some("2".to_owned()));
        assert_eq!(host.sadd("s", "x"), Ok(false));
        assert_eq!(host.sadd("s", "y"), Ok(true));
        assert_eq!(host.smembers("s"), Ok(vec!["x".to_owned(), "y".to_owned()]));
        assert_eq!(host.srem("s", "x"), Ok(true));
        assert_eq!(host.srem("s", "x"), Ok(false));
        assert_eq!(host.srem("none", "x"), Ok(false));
        assert_eq!(host.smembers("none"), Ok(vec![]));
        assert_eq!(host.del("a"), Ok(true));
        assert_eq!(host.del("a"), Ok(false));
        assert_eq!(host.del("s"), Ok(true));
    }

    #[test]
    fn the_database_of_the_host_counts_and_reads_many_texts_at_once() {
        let host = MemoryHost::default()
            .with_text("a", "1")
            .with_text("word", "x");

        assert_eq!(host.incr_by("a", 4), Ok(5));
        assert_eq!(host.incr_by("a", -7), Ok(-2));
        assert_eq!(host.incr_by("new", 1), Ok(1));
        assert_eq!(host.text("new"), Some("1".to_owned()));
        assert_eq!(host.incr_by("word", 1), Err(HostError::Database));
        assert_eq!(host.incr_by("a", i64::MAX), Ok(i64::MAX - 2));
        assert_eq!(host.incr_by("a", 9), Err(HostError::Database));
        assert_eq!(host.set_nx("a", "other"), Ok(false));
        assert_eq!(host.set_nx("fresh", "first"), Ok(true));
        assert_eq!(host.set_nx("fresh", "second"), Ok(false));
        assert_eq!(host.text("fresh"), Some("first".to_owned()));
        assert_eq!(
            host.mget(&["word", "none", "fresh"]),
            Ok(vec![Some("x".to_owned()), None, Some("first".to_owned())])
        );
        assert_eq!(host.mget(&[]), Ok(vec![]));
    }

    #[test]
    fn the_database_of_the_host_knows_the_members_of_a_set_and_counts_in_a_hash() {
        let host = MemoryHost::default().with_member("s", "x");

        assert_eq!(host.sismember("s", "x"), Ok(true));
        assert_eq!(host.sismember("s", "y"), Ok(false));
        assert_eq!(host.sismember("none", "x"), Ok(false));
        assert_eq!(host.hincr_by("h", "kills", 2), Ok(2));
        assert_eq!(host.hincr_by("h", "kills", 3), Ok(5));
        assert_eq!(host.field("h", "kills"), Some("5".to_owned()));
        assert_eq!(host.hset("h", "name", "bob"), Ok(true));
        assert_eq!(host.hincr_by("h", "name", 1), Err(HostError::Database));
    }

    #[test]
    fn the_database_of_the_host_keeps_hashes() {
        let host = MemoryHost::default().with_field("h", "a", "1");

        assert_eq!(host.hget("h", "a"), Ok(Some("1".to_owned())));
        assert_eq!(host.hget("h", "none"), Ok(None));
        assert_eq!(host.hset("h", "a", "2"), Ok(false));
        assert_eq!(host.hset("h", "b", "3"), Ok(true));
        assert_eq!(host.field("h", "a"), Some("2".to_owned()));
        assert_eq!(
            host.hgetall("h"),
            Ok(vec![
                ("a".to_owned(), "2".to_owned()),
                ("b".to_owned(), "3".to_owned())
            ])
        );
        assert_eq!(host.hgetall("none"), Ok(vec![]));
        assert_eq!(host.hdel("h", "a"), Ok(true));
        assert_eq!(host.hdel("h", "a"), Ok(false));
        assert_eq!(host.hdel("none", "a"), Ok(false));
        assert_eq!(host.exists("h"), Ok(true));
        assert_eq!(host.hdel("h", "b"), Ok(true));
        assert_eq!(host.exists("h"), Ok(false));
    }

    #[test]
    fn the_database_of_the_host_keeps_lists() {
        let host = MemoryHost::default().with_item("l", "b");

        assert_eq!(host.lpush("l", "a"), Ok(2));
        assert_eq!(host.rpush("l", "c"), Ok(3));
        assert_eq!(host.rpush("l", "d"), Ok(4));
        assert_eq!(host.list("l"), ["a", "b", "c", "d"]);
        assert_eq!(host.llen("l"), Ok(4));
        assert_eq!(host.llen("none"), Ok(0));
        assert_eq!(host.lindex("l", 0), Ok(Some("a".to_owned())));
        assert_eq!(host.lindex("l", -1), Ok(Some("d".to_owned())));
        assert_eq!(host.lindex("l", 4), Ok(None));
        assert_eq!(host.lindex("l", -5), Ok(None));
        assert_eq!(host.lindex("none", 0), Ok(None));
        assert_eq!(host.lrange("none", 0, -1), Ok(vec![]));
        assert_eq!(host.ltrim("none", 0, 1), Ok(()));
        assert_eq!(host.ltrim("l", 1, -2), Ok(()));
        assert_eq!(host.list("l"), ["b", "c"]);
        assert_eq!(host.ltrim("l", 5, 9), Ok(()));
        assert_eq!(host.exists("l"), Ok(false));
    }

    #[test]
    fn the_lists_at_many_keys_are_read_in_one_call() {
        let host = MemoryHost::default()
            .with_item("l1", "a")
            .with_item("l1", "b")
            .with_item("l2", "c");

        assert_eq!(
            host.lrange_many(&["l1", "none", "l2"], 0, -1),
            Ok(vec![
                vec!["a".to_owned(), "b".to_owned()],
                vec![],
                vec!["c".to_owned()]
            ])
        );
        assert_eq!(
            host.lrange_many(&["l1"], 1, 1),
            Ok(vec![vec!["b".to_owned()]])
        );
        assert_eq!(host.lrange_many(&[], 0, -1), Ok(vec![]));
    }

    #[rstest]
    #[case(0, -1, &["a", "b", "c", "d"])]
    #[case(1, 2, &["b", "c"])]
    #[case(-2, -1, &["c", "d"])]
    #[case(-9, 1, &["a", "b"])]
    #[case(2, 99, &["c", "d"])]
    #[case(3, 1, &[])]
    #[case(4, 9, &[])]
    #[case(0, -9, &[])]
    fn a_range_of_a_list_counts_from_both_ends(
        #[case] start: i64,
        #[case] stop: i64,
        #[case] expected: &[&str],
    ) {
        let host = ["a", "b", "c", "d"]
            .into_iter()
            .fold(MemoryHost::default(), |host, item| {
                host.with_item("l", item)
            });

        assert_eq!(
            host.lrange("l", start, stop),
            Ok(expected.iter().map(|item| (*item).to_owned()).collect())
        );
    }

    #[test]
    fn the_database_of_the_host_ranks_scores_and_counts_them_up() {
        let host = MemoryHost::default()
            .with_scored("z", "low", 1.0)
            .with_scored("z", "mid", 5.0)
            .with_scored("z", "high", 9.0);

        assert_eq!(
            host.zrange("z", 0, 1),
            Ok(vec![("low".to_owned(), 1.0), ("mid".to_owned(), 5.0)])
        );
        assert_eq!(host.zrange("z", -1, -1), Ok(vec![("high".to_owned(), 9.0)]));
        assert_eq!(
            host.zrevrange("z", 0, 1),
            Ok(vec![("high".to_owned(), 9.0), ("mid".to_owned(), 5.0)])
        );
        assert_eq!(
            host.zrevrange("z", -1, -1),
            Ok(vec![("low".to_owned(), 1.0)])
        );
        assert_eq!(host.zrange("none", 0, -1), Ok(vec![]));
        assert_eq!(host.zrevrange("z", 5, 9), Ok(vec![]));
        assert_eq!(host.zscore("z", "mid"), Ok(Some(5.0)));
        assert_eq!(host.zscore("z", "none"), Ok(None));
        assert_eq!(host.zscore("none", "mid"), Ok(None));
        assert_eq!(host.zincr_by("z", "mid", 10.0), Ok(15.0));
        assert_eq!(host.zincr_by("z", "new", 2.5), Ok(2.5));
        assert_eq!(host.score("z", "new"), Some(2.5));
        assert_eq!(
            host.zrevrange("z", 0, 0),
            Ok(vec![("mid".to_owned(), 15.0)])
        );
        assert_eq!(host.zrem_range_by_score("z", 0.0, 3.0), Ok(2));
        assert_eq!(host.zrem_range_by_score("z", 0.0, 3.0), Ok(0));
        assert_eq!(host.zrem_range_by_score("none", 0.0, 3.0), Ok(0));
        assert_eq!(host.zcard("z"), Ok(2));
        assert_eq!(
            host.zrem_range_by_score("z", f64::NEG_INFINITY, f64::INFINITY),
            Ok(2)
        );
        assert_eq!(host.exists("z"), Ok(false));
    }

    #[test]
    fn the_database_of_the_host_keeps_sorted_sets() {
        let host = MemoryHost::default().with_scored("z", "late", 30.0);

        assert_eq!(host.zadd("z", "early", 10.0), Ok(true));
        assert_eq!(host.zadd("z", "mid", 20.0), Ok(true));
        assert_eq!(host.zadd("z", "mid", 25.0), Ok(false));
        assert_eq!(host.score("z", "mid"), Some(25.0));
        assert_eq!(host.zcard("z"), Ok(3));
        assert_eq!(host.zcard("none"), Ok(0));
        assert_eq!(
            host.zrange_by_score("z", 20.0, f64::INFINITY),
            Ok(vec![("mid".to_owned(), 25.0), ("late".to_owned(), 30.0)])
        );
        assert_eq!(
            host.zrange_by_score("z", f64::NEG_INFINITY, 10.0),
            Ok(vec![("early".to_owned(), 10.0)])
        );
        assert_eq!(host.zrange_by_score("none", 0.0, 1.0), Ok(vec![]));
        assert_eq!(host.zrem("z", "mid"), Ok(true));
        assert_eq!(host.zrem("z", "mid"), Ok(false));
        assert_eq!(host.zrem("none", "mid"), Ok(false));
        assert_eq!(host.zrem("z", "early"), Ok(true));
        assert_eq!(host.zrem("z", "late"), Ok(true));
        assert_eq!(host.exists("z"), Ok(false));
    }

    #[rstest]
    #[case("minqlx:*", &["minqlx:a", "minqlx:b:c", "minqlx:h", "minqlx:s", "minqlx:z"])]
    #[case("minqlx:?", &["minqlx:a", "minqlx:h", "minqlx:s", "minqlx:z"])]
    #[case("*:c", &["minqlx:b:c"])]
    #[case("minqlx:a", &["minqlx:a"])]
    #[case("other:*", &[])]
    fn keys_of_every_type_are_found_by_a_pattern(#[case] pattern: &str, #[case] expected: &[&str]) {
        let host = MemoryHost::default()
            .with_text("minqlx:a", "1")
            .with_text("minqlx:b:c", "2")
            .with_member("minqlx:s", "x")
            .with_field("minqlx:h", "f", "v")
            .with_scored("minqlx:z", "m", 1.0);

        let mut keys = host.keys(pattern).unwrap_or_default();
        keys.sort();

        assert_eq!(keys, expected);
    }

    #[test]
    fn a_key_of_any_type_exists_and_is_removed() {
        let host = MemoryHost::default()
            .with_field("h", "f", "v")
            .with_scored("z", "m", 1.0);

        assert_eq!(host.exists("h"), Ok(true));
        assert_eq!(host.exists("z"), Ok(true));
        assert_eq!(host.del("h"), Ok(true));
        assert_eq!(host.del("z"), Ok(true));
        assert_eq!(host.exists("h"), Ok(false));
        assert_eq!(host.exists("z"), Ok(false));
    }

    #[test]
    fn a_database_that_is_down_refuses_every_call() {
        let host = MemoryHost::default().with_database_down();

        assert_eq!(host.get("a"), Err(HostError::Database));
        assert_eq!(host.set("a", "1"), Err(HostError::Database));
        assert_eq!(host.del("a"), Err(HostError::Database));
        assert_eq!(host.sadd("s", "x"), Err(HostError::Database));
        assert_eq!(host.srem("s", "x"), Err(HostError::Database));
        assert_eq!(host.smembers("s"), Err(HostError::Database));
        assert_eq!(host.exists("a"), Err(HostError::Database));
        assert_eq!(host.keys("*"), Err(HostError::Database));
        assert_eq!(host.hget("h", "f"), Err(HostError::Database));
        assert_eq!(host.hset("h", "f", "v"), Err(HostError::Database));
        assert_eq!(host.hdel("h", "f"), Err(HostError::Database));
        assert_eq!(host.hgetall("h"), Err(HostError::Database));
        assert_eq!(host.zadd("z", "m", 1.0), Err(HostError::Database));
        assert_eq!(host.zrem("z", "m"), Err(HostError::Database));
        assert_eq!(
            host.zrange_by_score("z", 0.0, 1.0),
            Err(HostError::Database)
        );
        assert_eq!(host.zcard("z"), Err(HostError::Database));
        assert_eq!(host.zincr_by("z", "m", 1.0), Err(HostError::Database));
        assert_eq!(host.zrange("z", 0, -1), Err(HostError::Database));
        assert_eq!(host.zrevrange("z", 0, -1), Err(HostError::Database));
        assert_eq!(host.zscore("z", "m"), Err(HostError::Database));
        assert_eq!(
            host.zrem_range_by_score("z", 0.0, 1.0),
            Err(HostError::Database)
        );
        assert_eq!(host.set_nx("a", "1"), Err(HostError::Database));
        assert_eq!(host.mget(&["a"]), Err(HostError::Database));
        assert_eq!(host.incr_by("a", 1), Err(HostError::Database));
        assert_eq!(host.sismember("s", "x"), Err(HostError::Database));
        assert_eq!(host.hincr_by("h", "f", 1), Err(HostError::Database));
        assert_eq!(host.lpush("l", "x"), Err(HostError::Database));
        assert_eq!(host.rpush("l", "x"), Err(HostError::Database));
        assert_eq!(host.lrange("l", 0, -1), Err(HostError::Database));
        assert_eq!(host.lindex("l", 0), Err(HostError::Database));
        assert_eq!(host.lrange_many(&["l"], 0, -1), Err(HostError::Database));
        assert_eq!(host.llen("l"), Err(HostError::Database));
        assert_eq!(host.ltrim("l", 0, 1), Err(HostError::Database));
    }

    #[test]
    fn a_player_without_a_permission_has_the_level_zero() {
        let host = MemoryHost::default().with_player(PlayerInfo::new(
            ClientId::new(3),
            "^1carol",
            33,
            Team::Red,
        ));

        assert_eq!(host.permission(ClientId::new(3)), Some(0));
    }

    #[test]
    fn nothing_is_done_to_an_empty_slot() {
        let host = MemoryHost::default();

        assert_eq!(
            host.kick(ClientId::new(3), "bye"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(
            host.change_player(ClientId::new(3), PlayerChange::Spawn),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(host.permission(ClientId::new(3)), None);
        assert_eq!(host.kicks(), []);
        assert_eq!(host.changes(), []);
    }

    #[test]
    fn the_host_does_not_show_anything_to_an_empty_slot() {
        let host = MemoryHost::default();

        assert_eq!(
            host.tell(ClientId::new(3), "psst"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(
            host.center_print(ClientId::new(3), "look"),
            Err(HostError::NoSuchPlayer)
        );
        assert_eq!(host.tells(), []);
        assert_eq!(host.center_prints(), []);
        assert_eq!(host.server_commands(), []);
        assert_eq!(
            host.send_server_command(ClientId::new(3), "playSound a.wav"),
            Err(HostError::NoSuchPlayer)
        );
    }

    #[test]
    fn the_host_knows_its_players() {
        let bob = PlayerInfo::new(ClientId::new(1), "bob", 11, Team::Red);
        let eve = PlayerInfo::new(ClientId::new(4), "eve", 22, Team::Spectator);
        let host = MemoryHost::default()
            .with_player(bob.clone())
            .with_player(eve.clone());

        assert_eq!(host.player(ClientId::new(4)), Some(eve.clone()));
        assert_eq!(host.player(ClientId::new(2)), None);
        assert_eq!(host.players(), [bob, eve]);
    }

    #[test]
    fn the_host_knows_how_a_player_is_doing() {
        let mut state = PlayerState::new();
        state.health = 80;
        state.kills = 3;

        let host = MemoryHost::default().with_player_state(ClientId::new(4), state);

        assert_eq!(host.player_state(ClientId::new(4)), Some(state));
        assert_eq!(host.player_state(ClientId::new(2)), None);
    }

    #[test]
    fn the_host_knows_the_game_that_runs() {
        let mut game = GameInfo::new("campgrounds", "ca");
        game.state = Some(GameState::InProgress);
        game.red_score = 4;

        assert_eq!(MemoryHost::default().game(), None);
        assert_eq!(
            MemoryHost::default().with_game(game.clone()).game(),
            Some(game)
        );
    }

    #[rstest]
    #[case("!slap 3", Channel::Chat, true)]
    #[case("!SLAP 3", Channel::Chat, true)]
    #[case("!hit", Channel::Chat, true)]
    #[case("slap 3", Channel::Chat, false)]
    #[case("!other", Channel::Chat, false)]
    #[case("!slap", Channel::Tell, false)]
    #[case("", Channel::Chat, false)]
    fn a_command_runs_for_its_names_and_channels(
        #[case] message: &str,
        #[case] channel: Channel,
        #[case] runs: bool,
    ) {
        let host = MemoryHost::default();
        let spec = CommandSpec::new(["slap", "hit"]).with_excluded_channels([Channel::Tell]);
        assert!(
            host.register_command(spec, answering(CommandOutcome::Done))
                .is_ok()
        );

        assert_eq!(host.run_command(CALLER, channel, message).is_some(), runs);
    }

    #[test]
    fn the_names_are_compared_in_lower_case_beyond_ascii() {
        let host = MemoryHost::default();
        let _ = host.register_command(
            CommandSpec::new(["Ärger"]).with_prefix(false),
            answering(CommandOutcome::Done),
        );

        assert!(host.run_command(CALLER, Channel::Chat, "ÄRGER").is_some());
        assert!(host.run_command(CALLER, Channel::Chat, "ärger").is_some());
    }

    #[test]
    fn the_server_can_change_the_prefix() {
        let host = MemoryHost::default().with_cvar("qlx_commandPrefix", "?");
        let _ = host.register_command(CommandSpec::new(["slap"]), answering(CommandOutcome::Done));

        assert!(host.run_command(CALLER, Channel::Chat, "!slap").is_none());
        assert!(host.run_command(CALLER, Channel::Chat, "?slap").is_some());
    }

    #[test]
    fn a_command_without_prefix_runs_by_its_bare_name() {
        let host = MemoryHost::default();
        let _ = host.register_command(
            CommandSpec::new(["slap"]).with_prefix(false),
            answering(CommandOutcome::Done),
        );

        assert!(
            host.run_command(CALLER, Channel::Console, "slap 3")
                .is_some()
        );
        assert!(
            host.run_command(CALLER, Channel::Console, "!slap")
                .is_none()
        );
    }

    #[test]
    fn a_command_can_answer_in_the_channel_and_use_the_host() {
        let host = MemoryHost::default();
        let _ = host.register_command(
            CommandSpec::new(["where"]),
            Arc::new(|context: &CommandContext<'_>| {
                let _ = context.host().print("asked");
                context.reply(&format!("^7caller {}", context.caller()));
                CommandOutcome::Done
            }),
        );

        let run = host.run_command(CALLER, Channel::Chat, "!where");

        assert_eq!(host.printed(), ["asked"]);
        let run = run.expect("the command should have run");
        assert_eq!(run.outcome, CommandOutcome::Done);
        assert_eq!(run.replies, ["^7caller 2"]);
    }

    #[test]
    fn the_usage_is_shown_when_a_command_asks_for_it() {
        let host = MemoryHost::default();
        let _ = host.register_command(
            CommandSpec::new(["slap"]).with_usage("<player>"),
            answering(CommandOutcome::Usage),
        );

        let run = host.run_command(CALLER, Channel::Chat, "!SLAP");

        assert_eq!(
            run.map(|run| run.replies),
            Some(vec!["^7Usage: ^6!slap <player>".to_owned()])
        );
    }

    #[test]
    fn the_commands_run_by_priority_and_a_stop_ends_the_row() {
        let host = MemoryHost::default();
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        for (name, priority, outcome) in [
            ("low", Priority::Low, CommandOutcome::Done),
            ("highest", Priority::Highest, CommandOutcome::Stop),
            ("normal", Priority::Normal, CommandOutcome::Done),
        ] {
            let order = Arc::clone(&order);
            let handler: Arc<dyn CommandHandler> = Arc::new(move |_: &CommandContext<'_>| {
                order.lock().expect("the lock is not poisoned").push(name);
                outcome
            });
            let _ =
                host.register_command(CommandSpec::new(["go"]).with_priority(priority), handler);
        }

        let run = host.run_command(CALLER, Channel::Chat, "!go");

        assert_eq!(
            *order.lock().expect("the lock is not poisoned"),
            ["highest"]
        );
        assert_eq!(run.map(|run| run.outcome), Some(CommandOutcome::Stop));
    }

    #[test]
    fn a_command_needs_a_name_and_may_be_registered_once_per_name() {
        let host = MemoryHost::default();
        let handler = answering(CommandOutcome::Done);

        assert_eq!(
            host.register_command(CommandSpec::new(Vec::<String>::new()), Arc::clone(&handler)),
            Err(CommandError::NoName)
        );
        assert!(
            host.register_command(CommandSpec::new(["slap"]), Arc::clone(&handler))
                .is_ok()
        );
        assert_eq!(
            host.register_command(CommandSpec::new(["hit", "slap"]), Arc::clone(&handler)),
            Err(CommandError::AlreadyRegistered("slap".to_owned()))
        );
        assert!(
            host.register_command(CommandSpec::new(["slap"]), answering(CommandOutcome::Done))
                .is_ok()
        );
        assert_eq!(host.registered_commands().len(), 2);
    }

    #[test]
    fn a_removed_command_does_not_run_any_more() {
        let host = MemoryHost::default();
        let id = host
            .register_command(CommandSpec::new(["slap"]), answering(CommandOutcome::Done))
            .expect("the command should be registered");

        assert!(host.unregister_command(id));
        assert!(!host.unregister_command(id));
        assert!(!host.unregister_command(CommandId::new(99)));
        assert!(host.run_command(CALLER, Channel::Chat, "!slap").is_none());
    }

    #[test]
    fn the_host_has_a_debug_output() {
        assert_eq!(format!("{:?}", MemoryHost::default()), "MemoryHost { .. }");
    }
}
