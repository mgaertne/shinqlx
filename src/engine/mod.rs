//! Everything that reaches into the dedicated server and its game module: finding functions and globals, hooking
//! them and calling them.

pub(crate) mod callbacks;
#[cfg(test)]
mod engine_layout_tests;
mod error;
mod instance;
#[cfg(test)]
mod mock;
#[allow(
    missing_docs,
    reason = "the variants of the module are the C symbol names of the engine functions"
)]
pub mod patterns;
pub(crate) mod qagame;
pub(crate) mod qzeroded;
mod symbols;
#[cfg(test)]
mod test_helpers;
pub(crate) mod types;

pub use error::{PythonInitializationError, QuakeLiveEngineError};
pub(crate) use instance::QuakeLiveEngine;
#[cfg(test)]
pub(crate) use mock::{MockEngineBuilder, MockQuakeEngine, mock_quake_functions};
#[cfg(feature = "demo-recording")]
pub(crate) use qagame::game::ClientThinkOriginal;
use qagame::module::VmFunctions;
#[cfg(not(test))]
pub(crate) use qagame::{
    activator::Activator, current_level::CurrentLevel, game_client::GameClient,
    game_entity::GameEntity, game_item::GameItem,
};
#[cfg(test)]
pub(crate) use qagame::{
    activator::{MockActivator, MockActivator as Activator},
    current_level::{MockCurrentLevel, MockCurrentLevel as CurrentLevel},
    game_client::{MockGameClient, MockGameClient as GameClient},
    game_entity::{MockGameEntity, MockGameEntity as GameEntity, MockGameEntityBuilder},
    game_item::{MockGameItem, MockGameItem as GameItem},
};
pub(crate) use qagame::{
    entity::{
        FireWeaponOriginal, FreeEntity, GameAddEvent, LinkEntity, RegisterDamage,
        SpawnEntityFromVars, StartKamikaze, StatsFlagStatusOriginal, StatsMedalOriginal, TouchItem,
    },
    game::{BuildScoreboard, ClientConnect, ClientSpawn, InitGame, RunFrame, ShutdownGame},
    item::TryLaunchItem,
    module::SetModuleOffset,
};
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
pub(crate) use qzeroded::cvar::GetCvarUndetected;
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
pub(crate) use qzeroded::server::HandleSteamPacket;
use qzeroded::{StaticDetours, StaticFunctions};
#[cfg(not(test))]
pub(crate) use qzeroded::{client::Client, server_static::ServerStatic};
#[cfg(test)]
pub(crate) use qzeroded::{
    client::{MockClient, MockClient as Client},
    server_static::{MockServerStatic, MockServerStatic as ServerStatic},
};
pub(crate) use qzeroded::{
    console::{AddCommand, CmdArgc, CmdArgs, CmdArgv, ComPrintf, ConsoleCommand},
    cvar::{CVar, FindCVar, GetCVar, SetCVarForced, SetCVarLimit, SetCvarUndetected},
    server::{
        ClientEnterWorld, ExecuteClientCommand, GetConfigstring, SendServerCommand,
        SetConfigstring, SpawnServer,
    },
};

#[cfg_attr(
    any(not(target_os = "linux"), test),
    allow(
        dead_code,
        reason = "stand-ins for engine symbols that not every test calls"
    )
)]
pub(crate) const QAGAME: &str = "qagamex64.so";
