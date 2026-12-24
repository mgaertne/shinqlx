//! Everything that reaches into the dedicated server and its game module: finding functions and globals, hooking
//! them and calling them.

pub(crate) mod callbacks;
mod client_commands;
#[cfg(test)]
mod engine_layout_tests;
mod entities;
mod entity_control;
mod error;
mod instance;
mod level;
#[cfg(test)]
mod mock;
pub(crate) mod modules;
#[allow(
    missing_docs,
    reason = "the variants of the module are the C symbol names of the engine functions"
)]
pub mod patterns;
mod player_control;
mod players;
pub(crate) mod qagame;
pub(crate) mod qzeroded;
mod symbols;
#[cfg(test)]
mod test_helpers;
pub(crate) mod types;
mod workshop_mounts;

pub(crate) use client_commands::EngineClientCommands;
pub(crate) use entities::EngineEntities;
pub(crate) use entity_control::EngineEntityControl;
pub use error::{InitError, PythonInitializationError, QuakeLiveEngineError};
pub(crate) use instance::QuakeLiveEngine;
pub(crate) use level::EngineLevel;
pub(crate) use player_control::EnginePlayerControl;
pub(crate) use players::EnginePlayers;
#[cfg(feature = "last-standing-fix")]
pub(crate) use qagame::entity::LastStandingOriginal;
#[cfg(feature = "target-push-fix")]
pub(crate) use qagame::entity::SoundOriginal;
pub(crate) use qagame::entity::{
    FireWeaponOriginal, FreeEntity, GameAddEvent, LinkEntity, RegisterDamage, SpawnEntityFromVars,
    StartKamikaze, StatsFlagStatusOriginal, StatsMedalOriginal, TouchItem, UnlinkEntity,
};
#[cfg(feature = "demo-recording")]
pub(crate) use qagame::game::ClientThinkOriginal;
pub(crate) use qagame::game::{
    BuildScoreboard, ClientConnect, ClientSpawn, InitGame, RunFrame, ShutdownGame,
};
pub(crate) use qagame::item::TryLaunchItem;
pub(crate) use qagame::module::SetModuleOffset;
use qagame::module::VmFunctions;
pub(crate) use qzeroded::console::{
    AddCommand, CmdArgc, CmdArgv, CmdTokenizeString, ComPrintf, EngineCommandLine, EngineConsole,
};
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
pub(crate) use qzeroded::cvar::GetCvarUndetected;
pub(crate) use qzeroded::cvar::{CVar, EngineCvars, FindCVar, SetCVarForced, SetCvarUndetected};
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
pub(crate) use qzeroded::server::HandleSteamPacket;
pub(crate) use qzeroded::server::{
    ClientEnterWorld, EngineConfigstrings, ExecuteClientCommand, GetConfigstring, MapCommand,
    SendServerCommand, SpawnServer,
};
use qzeroded::{StaticDetours, StaticFunctions};
#[cfg(test)]
pub(crate) use qzeroded::{
    console::{CmdArgs, ConsoleCommand},
    cvar::{GetCVar, SetCVarLimit},
    server::SetConfigstring,
};
pub(crate) use workshop_mounts::EngineWorkshopMounts;
#[cfg(test)]
pub(crate) use {
    mock::{MockEngineBuilder, MockQuakeEngine, mock_quake_functions},
    qagame::{
        activator::{MockActivator, MockActivator as Activator},
        current_level::{MockCurrentLevel, MockCurrentLevel as CurrentLevel},
        game_client::{MockGameClient, MockGameClient as GameClient},
        game_entity::{MockGameEntity, MockGameEntity as GameEntity, MockGameEntityBuilder},
        game_item::{MockGameItem, MockGameItem as GameItem},
    },
    qzeroded::{
        client::{MockClient, MockClient as Client},
        server_static::{MockServerStatic, MockServerStatic as ServerStatic},
    },
};
#[cfg(not(test))]
pub(crate) use {
    qagame::{
        activator::Activator, current_level::CurrentLevel, game_client::GameClient,
        game_entity::GameEntity, game_item::GameItem,
    },
    qzeroded::{client::Client, server_static::ServerStatic},
};

#[cfg_attr(
    any(not(target_os = "linux"), test),
    allow(
        dead_code,
        reason = "stand-ins for engine symbols that not every test calls"
    )
)]
pub(crate) const QAGAME: &str = "qagamex64.so";
