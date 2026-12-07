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
//! * `patches`: enables `clientkick-fix`, `zmq-rcon-fix`, `steam-query-limit` and `botlib-route-fix`. Disabled by
//!   default as a group, `zmq-rcon-fix` and `steam-query-limit` are part of the default features on their own.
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
mod python;
pub use engine::patterns as quake_live_functions;
use log::{debug, error};
#[cfg(feature = "bench-support")]
#[doc(hidden)]
pub use python::bench_support;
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
        Activator, Client, CurrentLevel, GameClient, GameEntity, GameItem, QuakeLiveEngineError,
        ServerStatic,
    };
}

/// What nearly every test needs: serial execution, the engine mocks and the Python setup.
#[cfg(test)]
pub(crate) mod test_prelude {
    pub(crate) use serial_test::serial;

    pub(crate) use crate::{
        composition::{
            replace_client_commands, replace_command_line, replace_configstrings, replace_console,
            replace_cvars, replace_entities, replace_entity_control, replace_level,
            replace_player_control, replace_players,
        },
        domain::{
            client_commands::memory::MemoryClientCommands,
            command_line::memory::MemoryCommandLine,
            configstring::{ConfigstringStore, memory::MemoryConfigstrings},
            console::memory::MemoryConsole,
            cvar::memory::MemoryCvars,
            entities::memory::MemoryEntities,
            entity_control::{
                EntityChange,
                memory::{EntityCall, MemoryEntityControl},
            },
            level::{LevelCall, memory::MemoryLevel},
            player_control::{PlayerChange, PlayerEvent, memory::MemoryPlayerControl},
            players::memory::MemoryPlayers,
        },
        engine::{
            MockActivator, MockClient, MockCurrentLevel, MockEngineBuilder, MockGameClient,
            MockGameEntity, MockGameEntityBuilder, MockGameItem, MockServerStatic,
        },
        python::{
            client_command_dispatcher_context, client_connect_dispatcher_context,
            client_disconnect_dispatcher_context, client_loaded_dispatcher_context,
            client_spawn_dispatcher_context, console_print_dispatcher_context,
            cvar_changed_dispatcher_context, damage_dispatcher_context,
            flag_status_dispatcher_context, frame_dispatcher_context,
            handle_client_command_outcome_context, handle_console_print_outcome_context,
            handle_cvar_changed_context, handle_damage_context, handle_flag_status_context,
            handle_frame_context, handle_item_pickup_context, handle_item_touch_context,
            handle_kamikaze_explode_context, handle_kamikaze_use_context, handle_medal_context,
            handle_new_game_context, handle_objective_context, handle_player_connect_context,
            handle_player_disconnect_context, handle_player_loaded_context,
            handle_player_spawn_context, handle_rcon_context,
            handle_server_command_outcome_context, handle_set_configstring_outcome_context,
            handle_weapon_fired_context, item_pickup_dispatcher_context,
            item_touch_dispatcher_context, kamikaze_explode_dispatcher_context,
            kamikaze_use_dispatcher_context, medal_dispatcher_context, new_game_dispatcher_context,
            objective_dispatcher_context, pyshinqlx_initialize_context,
            pyshinqlx_is_initialized_context, pyshinqlx_reload_context,
            pyshinqlx_setup_fixture::pyshinqlx_setup, rcon_dispatcher_context,
            server_command_dispatcher_context, set_configstring_dispatcher_context,
            stats_feed_dispatcher_context, weapon_fired_dispatcher_context,
        },
    };
}

use core::hint::cold_path;
use std::{env, sync::LazyLock, time::Instant};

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
