//! The API for plugins of shinqlx that are written in Rust.
//!
//! A Rust plugin is a small library that the server loads at runtime. It depends on this crate only,
//! implements [`Plugin`] for the events it cares about and hands itself to the server with
//! [`export_plugin!`]. With every event and every command the server hands the plugin a [`Host`], to
//! read the cvars, the players and the game and to act on the server. The crate does not depend on
//! shinqlx, so a plugin is tested without a server, with the [`testing::MemoryHost`].
//!
//! The interface is young: its version, 0.1, can still change, and the server does not load a
//! library that was built for another version of it.
//!
//! # A plugin
//!
//! The library is built as a `cdylib` and names this crate as its only dependency:
//!
//! ```toml
//! [lib]
//! crate-type = ["cdylib"]
//!
//! [dependencies]
//! shinqlx_plugin_api = { path = "../shinqlx/shinqlx_plugin_api" }
//! ```
//!
//! The plugin below counts the kills of a game and answers the command `!kills`. The events come as
//! methods of [`Plugin`], a command is registered with the [`Host`] in [`Plugin::init`], and
//! [`export_plugin!`] makes the entry point that the server looks up:
//!
//! ```
//! use std::sync::Arc;
//! use std::sync::atomic::{AtomicU32, Ordering};
//!
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{
//!     Channel, ClientId, CommandContext, CommandOutcome, CommandSpec, DeathEvent, DeathKind, Host,
//!     NewGameEvent, Plugin,
//! };
//!
//! #[derive(Default)]
//! struct KillCounter {
//!     kills: Arc<AtomicU32>,
//! }
//!
//! impl Plugin for KillCounter {
//!     fn name(&self) -> &str {
//!         "kill_counter"
//!     }
//!
//!     fn init(&self, host: &dyn Host) {
//!         let kills = Arc::clone(&self.kills);
//!         let ask = move |context: &CommandContext<'_>| {
//!             let count = kills.load(Ordering::Relaxed);
//!             context.reply(&format!("^7{count} kills in this game."));
//!             CommandOutcome::Done
//!         };
//!         if let Err(error) = host.register_command(CommandSpec::new(["kills"]), Arc::new(ask)) {
//!             let _ = host.print(&format!("kill_counter: {error}\n"));
//!         }
//!     }
//!
//!     fn new_game(&self, _host: &dyn Host, _event: &NewGameEvent) {
//!         self.kills.store(0, Ordering::Relaxed);
//!     }
//!
//!     fn kill(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
//!         if event.kind == DeathKind::Kill {
//!             self.kills.fetch_add(1, Ordering::Relaxed);
//!         }
//!     }
//! }
//!
//! shinqlx_plugin_api::export_plugin!(KillCounter::default());
//!
//! // A test needs no server: the MemoryHost stands in for it.
//! # fn main() {
//! let host = MemoryHost::default();
//! let plugin = KillCounter::default();
//! plugin.init(&host);
//!
//! let death = DeathEvent::new(ClientId::new(1), Some(ClientId::new(2)), "ROCKET", DeathKind::Kill);
//! plugin.kill(&host, &death);
//! plugin.kill(&host, &death);
//!
//! let run = host
//!     .run_command(ClientId::new(2), Channel::Chat, "!kills")
//!     .expect("the command is registered");
//! assert_eq!(run.replies, ["^72 kills in this game."]);
//! # }
//! ```
//!
//! The server loads the file when the cvar `qlx_rustPlugins` names it, and looks for it in the folder
//! `shinqlx-rust-plugins` of its working directory.
//!
//! # What a plugin can do
//!
//! | To | Look at |
//! |----|---------|
//! | react to chat, connections, deaths, votes, rounds, items and the rest of the game | the methods of [`Plugin`] and their events, [`ChatEvent`], [`DeathEvent`] and [`VoteCalledEvent`] for example |
//! | add a command | [`CommandSpec`], [`Host::register_command`], [`CommandContext`] |
//! | read and set cvars, with types, defaults and limits | [`Host::cvar`], [`Host::set_cvar`], [`CvarsExt`], [`Cvar`] |
//! | read the players and the game | [`Host::players`], [`Host::player`], [`Host::player_state`], [`Host::game`], [`PlayerVariablesExt`] |
//! | act on players and the game | [`Host::change_player`], [`Host::kick`], [`GameControlExt`] |
//! | talk to the players | [`Host::say`], [`Host::tell`], [`Host::center_print`], [`Host::print`] |
//! | find a player by a name or a number | [`resolve`], [`Target`] |
//! | read and change the entities and items of the map | [`Host::entities`], [`Host::change_entity`], [`Host::spawn_entity`], [`EntityInfo`] |
//! | keep data between games | the [`database`], and [`permissions`] for the levels of the players |
//! | do something later, or a long calculation off the game thread | [`Timers`], [`timed`] |
//! | ask for maps, demos and other plugins | [`Host::votable_maps`], [`Host::recordings`], [`Host::loaded_plugins`] |
//!
//! # Verdicts
//!
//! A few events let the plugin decide: a chat message is let through or blocked, a client is let in
//! or turned away. The plugin answers with [`ChatVerdict`] or [`ConnectVerdict`], and with [`Verdict`]
//! or [`TextVerdict`] for the rest:
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{
//!     ChatEvent, ChatScope, ChatVerdict, ClientId, Host, Plugin,
//! };
//!
//! struct WordFilter;
//!
//! impl Plugin for WordFilter {
//!     fn name(&self) -> &str {
//!         "word_filter"
//!     }
//!
//!     fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
//!         if event.message.contains("spam") {
//!             let _ = host.print("blocked a message");
//!             ChatVerdict::Block
//!         } else {
//!             ChatVerdict::Allow
//!         }
//!     }
//! }
//!
//! let host = MemoryHost::default();
//! let event = ChatEvent::new(ClientId::new(1), ChatScope::Everybody, "buy spam");
//! assert_eq!(WordFilter.chat(&host, &event), ChatVerdict::Block);
//! assert_eq!(host.printed(), ["blocked a message"]);
//! ```
//!
//! # Errors
//!
//! Every call that can fail answers a [`HostError`], and the `# Errors` section of the method says
//! which ones. A host that has no engine answers [`HostError::EngineUnavailable`], a slot without a
//! client [`HostError::NoSuchPlayer`], and a database that does not answer [`HostError::Database`].
//! The [`testing::MemoryHost`] answers like a server that runs, so a test sets up what the plugin
//! reads.
//!
//! # The game thread
//!
//! The server calls a plugin on its game thread, so a method that takes long stops the game. A long
//! calculation goes to [`Timers::background`], which hands its result back to the game thread in a
//! frame.

extern crate alloc;

#[doc(hidden)]
pub mod abi;
mod arguments;
mod codec;
mod command;
mod cvars;
pub mod database;
mod demos;
mod entities;
mod events;
mod game_control;
mod host;
mod logging;
mod maps;
pub mod permissions;
mod player_handle;
mod plugin;
mod plugins;
mod targets;
pub mod testing;
mod text;
pub mod timed;
mod timers;
mod types;
mod variables;

pub use arguments::{Arguments, Failure, FromWord};
pub use command::{
    Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome, CommandSpec,
    IntoCommandOutcome, Priority, ReplyId,
};
pub use cvars::{Cvar, CvarsExt};
pub use demos::{DemoRequest, DemoState, DemoStatus, RecordedDemo};
pub use entities::{ENTITY_TYPE_ITEM, EntityChange, EntityInfo, check_spawn};
pub use events::{
    ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
    CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent, ItemEvent,
    KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent, RconEvent,
    RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent, TeamSwitchAttemptEvent,
    TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict, VoteCalledEvent, VoteEndedEvent,
    VoteEvent, VoteStartedEvent, WeaponFiredEvent,
};
pub use game_control::GameControlExt;
pub use host::{Host, HostError};
pub use logging::{LogExt, LogLevel};
pub use maps::MapEntry;
pub use player_handle::{PlayerHandle, PlayerHandleExt};
pub use plugin::{
    ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
    DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
};
pub use plugins::PluginError;
pub use targets::{
    Candidate, INVALID_CLIENT_ID, Lookup, NameSearches, RecentDepartures, Resolution,
    SearchRunning, Target, find_connected, matches_no_connected_player, resolve, resolve_reporting,
    resolve_with_departures, tell_candidates, with_known_player,
};
pub use text::{clean_text, without_excessive_colors};
pub use timers::Timers;
pub use types::{
    CS_PLAYERS, ChatScope, ClientId, ConnectionState, CvarFlags, Flight, GameInfo, GameState,
    Holdable, MAX_CLIENTS, MeansOfDeath, OWNER_LEVEL, ParseNameError, PlayerChange, PlayerInfo,
    PlayerState, Powerups, PrivilegeLevel, RoundState, Team, TeamChoice, VoteCount, Weapon,
};
pub use variables::{PlayerVariablesExt, Variables};

/// Compiles the example of the README, so that it does not go out of date.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
