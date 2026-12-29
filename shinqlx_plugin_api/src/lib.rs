//! The API for plugins of shinqlx that are written in Rust.
//!
//! A plugin implements [`Plugin`] and reacts to the events it cares about. The server hands it a
//! [`Host`] with every event, to read the cvars and the players and to act on the server. A plugin
//! registers its commands with [`Host::register_command`]. The crate does not depend on shinqlx, so
//! a plugin is tested without a server, with the [`testing::MemoryHost`].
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

extern crate alloc;

#[doc(hidden)]
pub mod abi;
mod codec;
mod command;
mod cvars;
pub mod database;
mod demos;
mod entities;
mod events;
mod game_control;
mod host;
mod maps;
pub mod permissions;
mod plugin;
mod plugins;
mod targets;
pub mod testing;
mod text;
pub mod timed;
mod timers;
mod types;
mod variables;

pub use command::{
    Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome, CommandSpec,
    Priority, ReplyId,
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
pub use maps::MapEntry;
pub use plugin::{
    ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
    DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
};
pub use plugins::PluginError;
pub use targets::{
    Candidate, INVALID_CLIENT_ID, Lookup, NameSearches, RecentDepartures, Resolution,
    SearchRunning, Target, find_connected, matches_no_connected_player, resolve,
    resolve_with_departures, tell_candidates, with_known_player,
};
pub use text::{clean_text, without_excessive_colors};
pub use timers::Timers;
pub use types::{
    CS_PLAYERS, ChatScope, ClientId, ConnectionState, CvarFlags, Flight, GameInfo, GameState,
    Holdable, MAX_CLIENTS, MeansOfDeath, OWNER_LEVEL, PlayerChange, PlayerInfo, PlayerState,
    Powerups, PrivilegeLevel, RoundState, Team, TeamChoice, VoteCount, Weapon,
};
pub use variables::{PlayerVariablesExt, Variables};
