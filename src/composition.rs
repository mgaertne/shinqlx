//! Wires the engine to the code that reacts to it.

use alloc::sync::Arc;
use std::sync::LazyLock;

use arc_swap::ArcSwap;

#[cfg(test)]
use crate::domain::{command_line::memory::MemoryCommandLine, console::memory::MemoryConsole};
#[cfg(target_os = "linux")]
use crate::fixes::engine_functions_found;
#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_set_configstring;
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
use crate::hooks::shinqlx_cvar_get;
#[cfg(feature = "demo-recording")]
use crate::hooks::shinqlx_g_clientthink;
#[cfg(feature = "target-push-fix")]
use crate::hooks::shinqlx_g_sound;
#[cfg(not(test))]
use crate::hooks::shinqlx_set_configstring;
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
use crate::hooks::shinqlx_sv_handlesteampacket;
use crate::{
    commands::{
        cmd_center_print, cmd_plugin_commands, cmd_py_command, cmd_py_rcon, cmd_regular_print,
        cmd_reliable_guard, cmd_restart_python, cmd_scoreboard_trim, cmd_send_server_command,
        cmd_slap, cmd_slay,
    },
    domain::{
        client_commands::ClientCommands,
        command_line::CommandLine,
        configstring::ConfigstringStore,
        console::Console,
        cvar::CvarStore,
        entities::Entities,
        entity_control::EntityControl,
        game_events::GameEvents,
        level::Level,
        player_control::PlayerControl,
        players::Players,
        scripting::{PythonInitializationError, Scripting},
    },
    engine::{
        EngineClientCommands, EngineCommandLine, EngineConfigstrings, EngineConsole, EngineCvars,
        EngineEntities, EngineEntityControl, EngineLevel, EnginePlayerControl, EnginePlayers,
        callbacks::{
            ConsoleCallbacks, CvarCallbacks, EngineCallbacks, EntityCallbacks, GameCallbacks,
            ItemCallbacks, LookupCallbacks, ModuleLoaderCallbacks, ServerCallbacks, VmCallbacks,
        },
    },
    fixes::{game_module_hooked, scoreboard_trim::Scoreboard},
    hooks::{
        ShiNQlx_Com_Printf, ShiNQlx_SV_SendServerCommand, shinqlx_client_connect,
        shinqlx_clientspawn, shinqlx_cmd_addcommand, shinqlx_cvar_set2, shinqlx_fire_weapon,
        shinqlx_g_damage, shinqlx_g_initgame, shinqlx_g_runframe, shinqlx_g_shutdowngame,
        shinqlx_g_startkamikaze, shinqlx_scoreboard, shinqlx_stats_flag_status,
        shinqlx_stats_medal, shinqlx_sv_cliententerworld, shinqlx_sv_dropclient,
        shinqlx_sv_executeclientcommand, shinqlx_sv_setconfigstring, shinqlx_sv_spawnserver,
        shinqlx_sys_setmoduleoffset, shinqlx_touch_item,
    },
    python::{PythonGameEvents, PythonScripting},
};

pub(crate) static ENGINE_CALLBACKS: EngineCallbacks = EngineCallbacks {
    console: ConsoleCallbacks {
        cmd_addcommand: shinqlx_cmd_addcommand,
        com_printf: ShiNQlx_Com_Printf,
    },
    cvar: CvarCallbacks {
        cvar_set2: shinqlx_cvar_set2,
        #[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
        cvar_get: shinqlx_cvar_get,
    },
    server: ServerCallbacks {
        sv_executeclientcommand: shinqlx_sv_executeclientcommand,
        sv_cliententerworld: shinqlx_sv_cliententerworld,
        sv_sendservercommand: ShiNQlx_SV_SendServerCommand,
        sv_setconfigstring: shinqlx_sv_setconfigstring,
        sv_dropclient: shinqlx_sv_dropclient,
        sv_spawnserver: shinqlx_sv_spawnserver,
        #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
        sv_handlesteampacket: shinqlx_sv_handlesteampacket,
    },
    module_loader: ModuleLoaderCallbacks {
        sys_setmoduleoffset: shinqlx_sys_setmoduleoffset,
    },
    vm: VmCallbacks {
        g_initgame: shinqlx_g_initgame,
        g_runframe: shinqlx_g_runframe,
        g_shutdowngame: shinqlx_g_shutdowngame,
        #[cfg(feature = "demo-recording")]
        g_clientthink: shinqlx_g_clientthink,
    },
    game: GameCallbacks {
        client_connect: shinqlx_client_connect,
        client_spawn: shinqlx_clientspawn,
        scoreboards: [
            shinqlx_scoreboard::<{ Scoreboard::Ca as usize }>,
            shinqlx_scoreboard::<{ Scoreboard::Ctf as usize }>,
            shinqlx_scoreboard::<{ Scoreboard::Ffa as usize }>,
            shinqlx_scoreboard::<{ Scoreboard::Ft as usize }>,
            shinqlx_scoreboard::<{ Scoreboard::Rr as usize }>,
            shinqlx_scoreboard::<{ Scoreboard::Tdm as usize }>,
        ],
    },
    entity: EntityCallbacks {
        g_startkamikaze: shinqlx_g_startkamikaze,
        g_damage: shinqlx_g_damage,
        fire_weapon: shinqlx_fire_weapon,
        stats_medal: shinqlx_stats_medal,
        stats_flag_status: shinqlx_stats_flag_status,
        #[cfg(feature = "target-push-fix")]
        g_sound: shinqlx_g_sound,
    },
    item: ItemCallbacks {
        touch_item: shinqlx_touch_item,
    },
    lookup: LookupCallbacks {
        #[cfg(target_os = "linux")]
        engine_functions_found,
        game_module_hooked,
    },
    console_commands: &[
        ("cmd", cmd_send_server_command),
        ("cp", cmd_center_print),
        ("print", cmd_regular_print),
        ("slap", cmd_slap),
        ("slay", cmd_slay),
        ("qlx", cmd_py_rcon),
        ("pycmd", cmd_py_command),
        ("pyrestart", cmd_restart_python),
        ("reliable", cmd_reliable_guard),
        ("scoreboard", cmd_scoreboard_trim),
        ("plugincmds", cmd_plugin_commands),
    ],
    set_configstring: shinqlx_set_configstring,
    initialize_scripting,
};

static CONSOLE: LazyLock<ArcSwap<Arc<dyn Console>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineConsole)));

/// The console of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn console() -> Arc<dyn Console> {
    Arc::clone(&**CONSOLE.load())
}

/// Puts `console` in place of the console of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_console(console: MemoryConsole) -> ConsoleReset {
    CONSOLE.store(Arc::new(Arc::new(console.clone())));
    ConsoleReset(console)
}

/// Resets the console on drop and checks the commands the memory console was told to expect.
#[cfg(test)]
pub(crate) struct ConsoleReset(MemoryConsole);

#[cfg(test)]
impl Drop for ConsoleReset {
    fn drop(&mut self) {
        CONSOLE.store(Arc::new(Arc::new(EngineConsole)));
        if !std::thread::panicking() {
            self.0.assert_expected();
        }
    }
}

static COMMAND_LINE: LazyLock<ArcSwap<Arc<dyn CommandLine>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineCommandLine)));

/// The arguments of the running console command; the adapter of the running engine unless a test
/// replaced it.
pub(crate) fn command_line() -> Arc<dyn CommandLine> {
    Arc::clone(&**COMMAND_LINE.load())
}

/// Puts `command_line` in place of the command line of the engine until the returned guard is
/// dropped.
#[cfg(test)]
pub(crate) fn replace_command_line(command_line: MemoryCommandLine) -> CommandLineReset {
    COMMAND_LINE.store(Arc::new(Arc::new(command_line)));
    CommandLineReset
}

#[cfg(test)]
pub(crate) struct CommandLineReset;

#[cfg(test)]
impl Drop for CommandLineReset {
    fn drop(&mut self) {
        COMMAND_LINE.store(Arc::new(Arc::new(EngineCommandLine)));
    }
}

static CONFIGSTRINGS: LazyLock<ArcSwap<Arc<dyn ConfigstringStore>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineConfigstrings)));

/// The configstrings of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn configstrings() -> Arc<dyn ConfigstringStore> {
    Arc::clone(&**CONFIGSTRINGS.load())
}

/// Puts `store` in place of the configstrings of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_configstrings(store: impl ConfigstringStore + 'static) -> ConfigstringsReset {
    CONFIGSTRINGS.store(Arc::new(Arc::new(store)));
    ConfigstringsReset
}

#[cfg(test)]
pub(crate) struct ConfigstringsReset;

#[cfg(test)]
impl Drop for ConfigstringsReset {
    fn drop(&mut self) {
        CONFIGSTRINGS.store(Arc::new(Arc::new(EngineConfigstrings)));
    }
}

static GAME_EVENTS: LazyLock<ArcSwap<Arc<dyn GameEvents>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(PythonGameEvents)));

/// The events of the game; the Python plugins unless a test replaced them.
pub(crate) fn game_events() -> Arc<dyn GameEvents> {
    Arc::clone(&**GAME_EVENTS.load())
}

/// Puts `events` in place of the Python plugins until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_game_events(events: impl GameEvents + 'static) -> GameEventsReset {
    GAME_EVENTS.store(Arc::new(Arc::new(events)));
    GameEventsReset
}

#[cfg(test)]
pub(crate) struct GameEventsReset;

#[cfg(test)]
impl Drop for GameEventsReset {
    fn drop(&mut self) {
        GAME_EVENTS.store(Arc::new(Arc::new(PythonGameEvents)));
    }
}

static SCRIPTING: LazyLock<ArcSwap<Arc<dyn Scripting>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(PythonScripting)));

/// The scripting layer of the server; the Python interpreter unless a test replaced it.
pub(crate) fn scripting() -> Arc<dyn Scripting> {
    Arc::clone(&**SCRIPTING.load())
}

/// Starts the scripting layer for the engine, which asks for it once its commands are registered.
fn initialize_scripting() -> Result<(), PythonInitializationError> {
    scripting().initialize()
}

/// Puts `scripting` in place of the Python interpreter until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_scripting(scripting: impl Scripting + 'static) -> ScriptingReset {
    SCRIPTING.store(Arc::new(Arc::new(scripting)));
    ScriptingReset
}

#[cfg(test)]
pub(crate) struct ScriptingReset;

#[cfg(test)]
impl Drop for ScriptingReset {
    fn drop(&mut self) {
        SCRIPTING.store(Arc::new(Arc::new(PythonScripting)));
    }
}

static ENTITIES: LazyLock<ArcSwap<Arc<dyn Entities>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineEntities)));

/// The entities of the game; the adapter of the running engine unless a test replaced it.
pub(crate) fn entities() -> Arc<dyn Entities> {
    Arc::clone(&**ENTITIES.load())
}

/// Puts `entities` in place of the entities of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_entities(entities: impl Entities + 'static) -> EntitiesReset {
    ENTITIES.store(Arc::new(Arc::new(entities)));
    EntitiesReset
}

#[cfg(test)]
pub(crate) struct EntitiesReset;

#[cfg(test)]
impl Drop for EntitiesReset {
    fn drop(&mut self) {
        ENTITIES.store(Arc::new(Arc::new(EngineEntities)));
    }
}

static ENTITY_CONTROL: LazyLock<ArcSwap<Arc<dyn EntityControl>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineEntityControl)));

/// Changes the entities of the game; the adapter of the running engine unless a test replaced it.
pub(crate) fn entity_control() -> Arc<dyn EntityControl> {
    Arc::clone(&**ENTITY_CONTROL.load())
}

/// Puts `control` in place of the entity control of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_entity_control(control: impl EntityControl + 'static) -> EntityControlReset {
    ENTITY_CONTROL.store(Arc::new(Arc::new(control)));
    EntityControlReset
}

#[cfg(test)]
pub(crate) struct EntityControlReset;

#[cfg(test)]
impl Drop for EntityControlReset {
    fn drop(&mut self) {
        ENTITY_CONTROL.store(Arc::new(Arc::new(EngineEntityControl)));
    }
}

static LEVEL: LazyLock<ArcSwap<Arc<dyn Level>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineLevel)));

/// The running level; the adapter of the running engine unless a test replaced it.
pub(crate) fn level() -> Arc<dyn Level> {
    Arc::clone(&**LEVEL.load())
}

/// Puts `level` in place of the level of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_level(level: impl Level + 'static) -> LevelReset {
    LEVEL.store(Arc::new(Arc::new(level)));
    LevelReset
}

#[cfg(test)]
pub(crate) struct LevelReset;

#[cfg(test)]
impl Drop for LevelReset {
    fn drop(&mut self) {
        LEVEL.store(Arc::new(Arc::new(EngineLevel)));
    }
}

static CLIENT_COMMANDS: LazyLock<ArcSwap<Arc<dyn ClientCommands>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineClientCommands)));

/// The commands to and from the clients; the adapter of the running engine unless a test replaced it.
pub(crate) fn client_commands() -> Arc<dyn ClientCommands> {
    Arc::clone(&**CLIENT_COMMANDS.load())
}

/// Puts `commands` in place of the client commands of the engine until the returned guard is
/// dropped.
#[cfg(test)]
pub(crate) fn replace_client_commands(
    commands: impl ClientCommands + 'static,
) -> ClientCommandsReset {
    CLIENT_COMMANDS.store(Arc::new(Arc::new(commands)));
    ClientCommandsReset
}

#[cfg(test)]
pub(crate) struct ClientCommandsReset;

#[cfg(test)]
impl Drop for ClientCommandsReset {
    fn drop(&mut self) {
        CLIENT_COMMANDS.store(Arc::new(Arc::new(EngineClientCommands)));
    }
}

static PLAYER_CONTROL: LazyLock<ArcSwap<Arc<dyn PlayerControl>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EnginePlayerControl)));

/// Changes the players of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn player_control() -> Arc<dyn PlayerControl> {
    Arc::clone(&**PLAYER_CONTROL.load())
}

/// Puts `control` in place of the player control of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_player_control(control: impl PlayerControl + 'static) -> PlayerControlReset {
    PLAYER_CONTROL.store(Arc::new(Arc::new(control)));
    PlayerControlReset
}

#[cfg(test)]
pub(crate) struct PlayerControlReset;

#[cfg(test)]
impl Drop for PlayerControlReset {
    fn drop(&mut self) {
        PLAYER_CONTROL.store(Arc::new(Arc::new(EnginePlayerControl)));
    }
}

static PLAYERS: LazyLock<ArcSwap<Arc<dyn Players>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EnginePlayers)));

/// The players of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn players() -> Arc<dyn Players> {
    Arc::clone(&**PLAYERS.load())
}

/// Puts `players` in place of the players of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_players(players: impl Players + 'static) -> PlayersReset {
    PLAYERS.store(Arc::new(Arc::new(players)));
    PlayersReset
}

#[cfg(test)]
pub(crate) struct PlayersReset;

#[cfg(test)]
impl Drop for PlayersReset {
    fn drop(&mut self) {
        PLAYERS.store(Arc::new(Arc::new(EnginePlayers)));
    }
}

static CVARS: LazyLock<ArcSwap<Arc<dyn CvarStore>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Arc::new(EngineCvars)));

/// The cvars of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn cvars() -> Arc<dyn CvarStore> {
    Arc::clone(&**CVARS.load())
}

/// Puts `store` in place of the cvars of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_cvars(store: impl CvarStore + 'static) -> CvarsReset {
    CVARS.store(Arc::new(Arc::new(store)));
    CvarsReset
}

#[cfg(test)]
pub(crate) struct CvarsReset;

#[cfg(test)]
impl Drop for CvarsReset {
    fn drop(&mut self) {
        CVARS.store(Arc::new(Arc::new(EngineCvars)));
    }
}
