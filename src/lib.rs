//! # ShiNQLX
//!
//! A Rust implementation of the [minqlx](https://github.com/MinoMino/minqlx)
//! Quake Live server modification.
//!
//! This library provides hooks into the Quake Live dedicated server,
//! allowing for extensive modification and extension of the game.
//!
//! ## Features
//!
//! * Python scripting interface for game extensions
//! * Event-based plugin system
//! * Game state manipulation
//! * Player management and permissions
//! * Guards for large matches: spreads bursts of reliable commands over several frames and trims overlong scoreboards
//!
//! ## Usage
//!
//! This library is loaded by the Quake Live dedicated server at startup
//! and provides a Python API for interacting with the game.
//!
//! ## Cargo features
//!
//! * `alloc` (default): uses jemalloc, on Windows mimalloc, as global allocator.
//! * `steam-query-limit` (default): rate limits server queries (`A2S_INFO`, `A2S_PLAYER`, `A2S_RULES`) per source
//!   address and overall, see `DDOS-PROTECTION.md` in the repository. Configured through the cvars
//!   `qlx_steamQueryRate`, `qlx_steamQueryBurst` and `qlx_steamQueryGlobalRate`; the rules query has its own limits
//!   in `qlx_steamQueryRulesRate`, `qlx_steamQueryRulesBurst` and `qlx_steamQueryRulesGlobalRate`, and
//!   `qlx_steamQueryDropRules` drops it.
//! * `patches`: enables `clientkick-fix`, `zmq-rcon-fix`, `steam-query-limit`, `botlib-route-fix`, `target-push-fix`
//!   and `last-standing-fix`. Disabled by default as a group, `zmq-rcon-fix`, `steam-query-limit`, `target-push-fix`
//!   and `last-standing-fix` are part of the default features on their own.
//! * `last-standing-fix` (default): Freeze Tag only. `G_Damage` checks for "one player left on the team" after every
//!   hit on a player without health, also after hits on a frozen player who still has armor, and every one of them plays
//!   the "last standing" sound for the whole team again. Only the hit that takes the health runs the check now. Found in
//!   the minqlx fix of the QLFT community.
//! * `target-push-fix` (default): drops sounds without a sound index. The game sends one for every `target_push`
//!   without the `BOUNCEPAD` spawnflag, as converted Quake 3 maps have them, and clients can crash on it.
//! * `botlib-route-fix`: keeps the bots from crashing the server in the botlib of the engine. A route to an area
//!   without a cluster leaves a cache without data in the slot of the first area of cluster 1, and `AAS_PredictRoute`
//!   (`bot_predictobstacles`) reads reachabilities behind its end. The replacement of `AAS_AreaRouteToGoalArea` reports
//!   no route for such areas. Disabled by default.
//! * `zmq-rcon-fix` (default): protects the server from dead ZMQ RCON clients. It drops the engine's report
//!   `zmq RCON client disconnected: ...` before it reaches `Com_Printf`, because the engine reports each deletion of a
//!   dead client through `Com_Printf`, which enters its client loop again and can leave the outer loop with a freed
//!   entry. It also sets a send timeout on the RCON socket (`qlx_zmqRconSendTimeout`, milliseconds, default 25, `0` for
//!   non-blocking sends, negative for the engine's unlimited wait), because the engine otherwise waits for a dead
//!   client without a limit and the server stops. Plugins no longer see the report in `console_print`.
//! * `zmq-stats`: reads the stats from the ZMQ socket of the server (`zmq_stats_enable`) with the `StatsListener`
//!   (`shinqlx.stats_listener()`). Disabled by default, because the stats events work without it: the crate hooks the
//!   functions of the engine that the game module passes its stats messages to.
//! * `clientkick-fix`: patches the callvote clientkick lookup in `qagame`. Experimental, disabled by
//!   default.
//! * `fps-patch`: registers `sv_fps` latched with the default 125 instead of the read-only 40, in the engine and the
//!   game. Values from 10 to 250 are accepted and take effect with the next map. Experimental, disabled by default.
//! * `race-hooks`: for race maps, touching a start point again keeps the run time and `target_init` triggers honour
//!   their KEEP* spawnflags. Experimental, disabled by default.
//! * `demo-recording`: records matches with the view of every player, which `ql_demo` converts to demos.
//!   Experimental, disabled by default.
//! * `bench-support`: exposes internals to the benchmarks. Not meant for production builds.

#![cfg_attr(not(test), no_main)]
#![allow(
    stable_features,
    reason = "the feature gates stay for toolchains where they are not yet stable"
)]
#![feature(arbitrary_self_types, c_variadic)]
#![cfg_attr(test, feature(stmt_expr_attributes))]

extern crate alloc;
extern crate core;

#[cfg(all(feature = "alloc", not(miri)))]
cfg_if::cfg_if! {
    if #[cfg(not(windows))] {
        #[global_allocator]
        static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;
    } else {
        #[global_allocator]
        static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
    }
}

#[cfg(test)]
mod architecture_tests;
mod commands;
mod composition;
#[cfg(feature = "demo-recording")]
mod demo_capture;
mod domain;
mod engine;
mod fixes;
mod gametypes;
mod hooks;
mod logging;
#[allow(
    dead_code,
    reason = "the scan that uses the module follows in the next steps"
)]
mod maps;
mod native_plugins;
mod preload;
mod python;
mod redis_database;
mod rust_plugins;
pub use engine::patterns as quake_live_functions;
use log::{debug, error};
#[cfg(feature = "bench-support")]
#[doc(hidden)]
pub use python::bench_support;
#[cfg(feature = "bench-support")]
#[doc(hidden)]
pub use rust_plugins::bench_support as plugin_bench_support;
pub use rust_plugins::register_plugin;
pub use shinqlx_plugin_api as plugin_api;
mod workshop;

/// The handles to the engine, which tests swap for their mocks, so that one import serves both builds.
///
/// This prelude, `test_prelude` and `python::prelude` are the only modules imported with a glob.
pub(crate) mod prelude {
    #[cfg(test)]
    pub(crate) use crate::engine::MockQuakeEngine as QuakeLiveEngine;
    #[cfg(not(test))]
    pub(crate) use crate::engine::QuakeLiveEngine;
    pub(crate) use crate::engine::{
        Activator, Client, CurrentLevel, GameClient, GameEntity, GameItem, InitError,
        QuakeLiveEngineError, ServerStatic,
    };
}

/// What nearly every test needs: serial execution, the engine mocks and the Python setup.
#[cfg(test)]
pub(crate) mod test_prelude {
    pub(crate) use serial_test::serial;

    pub(crate) use crate::composition::{
        replace_client_commands, replace_command_line, replace_configstrings, replace_console,
        replace_cvars, replace_entities, replace_entity_control, replace_game_events,
        replace_level, replace_player_control, replace_players, replace_scripting,
        replace_workshop_mounts,
    };
    pub(crate) use crate::domain::client_commands::memory::MemoryClientCommands;
    pub(crate) use crate::domain::command_line::memory::MemoryCommandLine;
    pub(crate) use crate::domain::configstring::ConfigstringStore;
    pub(crate) use crate::domain::configstring::memory::MemoryConfigstrings;
    pub(crate) use crate::domain::console::memory::MemoryConsole;
    pub(crate) use crate::domain::cvar::memory::MemoryCvars;
    pub(crate) use crate::domain::entities::memory::MemoryEntities;
    pub(crate) use crate::domain::entity_control::EntityChange;
    pub(crate) use crate::domain::entity_control::memory::{EntityCall, MemoryEntityControl};
    pub(crate) use crate::domain::game_events::memory::{GameEvent, MemoryGameEvents};
    pub(crate) use crate::domain::level::LevelCall;
    pub(crate) use crate::domain::level::memory::MemoryLevel;
    pub(crate) use crate::domain::player_control::memory::MemoryPlayerControl;
    pub(crate) use crate::domain::player_control::{PlayerChange, PlayerEvent};
    pub(crate) use crate::domain::players::memory::MemoryPlayers;
    pub(crate) use crate::domain::scripting::memory::MemoryScripting;
    pub(crate) use crate::domain::workshop_mounts::memory::MemoryWorkshopMounts;
    pub(crate) use crate::engine::{
        MockActivator, MockClient, MockCurrentLevel, MockEngineBuilder, MockGameClient,
        MockGameEntity, MockGameEntityBuilder, MockGameItem, MockServerStatic,
    };
    pub(crate) use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    pub(crate) use crate::python::python_initialized;
}

use core::hint::cold_path;
use std::env;
use std::sync::LazyLock;
use std::time::Instant;

use arc_swap::ArcSwapOption;

use crate::prelude::*;

#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
pub(crate) const QZERODED: &str = "qzeroded.x64";

pub(crate) static MAIN_ENGINE: LazyLock<ArcSwapOption<QuakeLiveEngine>> =
    LazyLock::new(ArcSwapOption::empty);

pub(crate) static _INIT_TIME: LazyLock<Instant> = LazyLock::new(Instant::now);

#[cfg_attr(not(test), ctor::ctor(unsafe))]
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
fn initialize() {
    if env::args()
        .next()
        .filter(|progname| progname.ends_with(QZERODED))
        .is_none()
    {
        cold_path();
        return;
    }

    preload::drop_from_environment();
    logging::initialize_logging();
    let main_engine = QuakeLiveEngine::with_callbacks(&composition::ENGINE_CALLBACKS);
    if let Err(err) = main_engine.search_static_functions() {
        error!(target: "shinqlx", func = "initialize"; "{err:?}");
        error!(target: "shinqlx", func = "initialize"; "Static functions could not be initializied. Exiting.");
        panic!("Static functions could not be initializied. Exiting.");
    }

    debug!(target: "shinqlx", func = "initialize"; "Shared library loaded");
    if let Err(err) = main_engine.hook_static() {
        error!(target: "shinqlx", func = "initialize"; "{err:?}");
        error!(target: "shinqlx", func = "initialize"; "Failed to hook static methods. Exiting.");
        panic!("Failed to hook static methods. Exiting.");
    }

    MAIN_ENGINE.store(Some(main_engine.into()));

    LazyLock::force(&_INIT_TIME);
}

#[cfg(test)]
mod lib_tests {
    use super::*;
    use crate::test_prelude::serial;

    #[test]
    #[serial]
    fn test_initialize_non_qzeroded_program() {
        // SAFETY: the tests changing the environment run serially.
        unsafe {
            env::set_var("RUST_TEST_PROGRAM", "some_other_program");
        }

        initialize();

        assert!(MAIN_ENGINE.load().is_none());
    }
}
