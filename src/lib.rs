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
//! * `patches`: enables `clientkick-fix`, `zmq-rcon-fix` and `steam-query-limit`. Disabled by
//!   default as a group, the last two are part of the default features on their own.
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

mod commands;
mod composition;
#[cfg(feature = "demo-recording")]
mod demo_capture;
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
#[cfg(feature = "bench-support")]
#[doc(hidden)]
pub use python::bench_support;
mod workshop;

pub(crate) mod prelude {
    pub(crate) use alloc::format;
    pub(crate) use core::{mem, ptr};

    pub(crate) use log::{debug, error, warn};
    #[cfg(test)]
    pub(crate) use serial_test::serial;

    #[cfg(not(test))]
    pub(crate) use crate::engine::QuakeLiveEngine;
    pub(crate) use crate::engine::QuakeLiveEngineError;
    #[cfg(test)]
    pub(crate) use crate::engine::{MockEngineBuilder, MockQuakeEngine as QuakeLiveEngine};
}

use core::hint::cold_path;
use std::{env, sync::LazyLock};

use arc_swap::ArcSwapOption;
use chrono::{DateTime, Utc};
#[cfg(not(test))]
use ctor::ctor;
use tap::TapFallible;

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

pub(crate) static _INIT_TIME: LazyLock<DateTime<Utc>> = LazyLock::new(Utc::now);

#[cfg_attr(not(test), ctor(unsafe))]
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
    let _ = main_engine.search_static_functions().tap_err(|err| {
        error!(target: "shinqlx", func = "initialize"; "{err:?}");
        error!(target: "shinqlx", func = "initialize"; "Static functions could not be initializied. Exiting.");
        panic!("Static functions could not be initializied. Exiting.");
    });

    debug!(target: "shinqlx", func = "initialize"; "Shared library loaded");
    let _ = main_engine.hook_static().tap_err(|err| {
        error!(target: "shinqlx", func = "initialize"; "{err:?}");
        error!(target: "shinqlx", func = "initialize"; "Failed to hook static methods. Exiting.");
        panic!("Failed to hook static methods. Exiting.");
    });

    MAIN_ENGINE.store(Some(main_engine.into()));

    let _ = _INIT_TIME.timestamp();
}

#[cfg(test)]
mod lib_tests {
    use super::*;
    use crate::prelude::serial;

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
