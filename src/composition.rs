//! Wires the engine to the code that reacts to it.

use alloc::sync::Arc;
use std::sync::LazyLock;

use arc_swap::ArcSwap;

use crate::commands::{
    cmd_center_print, cmd_plugin_commands, cmd_py_command, cmd_py_rcon, cmd_regular_print,
    cmd_reliable_guard, cmd_restart_python, cmd_scoreboard_trim, cmd_send_server_command, cmd_slap,
    cmd_slay,
};
use crate::domain::client_commands::ClientCommands;
use crate::domain::command_line::CommandLine;
use crate::domain::commands::{CommandRegistry, Commands};
use crate::domain::configstring::ConfigstringStore;
use crate::domain::console::Console;
use crate::domain::console_capture::ConsoleCapture;
use crate::domain::cvar::CvarStore;
use crate::domain::database::Database;
use crate::domain::demo_recorder::DemoRecorder;
use crate::domain::derived_events::GameState;
use crate::domain::entities::Entities;
use crate::domain::entity_control::EntityControl;
use crate::domain::event_hub::{EventHub, SubscriptionId};
use crate::domain::game_events::{GameEvents, Team};
use crate::domain::kept_replies::KeptReplies;
use crate::domain::level::Level;
use crate::domain::permission_levels::PermissionLevels;
use crate::domain::player_control::PlayerControl;
use crate::domain::players::Players;
use crate::domain::plugin_control::PluginControl;
use crate::domain::priority::Priority;
use crate::domain::scripting::{PythonInitializationError, Scripting};
use crate::domain::workshop_mounts::WorkshopMounts;
#[cfg(test)]
use crate::domain::{command_line::memory::MemoryCommandLine, console::memory::MemoryConsole};
use crate::engine::callbacks::{
    ConsoleCallbacks, CvarCallbacks, EngineCallbacks, EntityCallbacks, GameCallbacks,
    ItemCallbacks, LookupCallbacks, ModuleLoaderCallbacks, ServerCallbacks, VmCallbacks,
};
use crate::engine::{
    EngineClientCommands, EngineCommandLine, EngineConfigstrings, EngineConsole, EngineCvars,
    EngineEntities, EngineEntityControl, EngineLevel, EnginePlayerControl, EnginePlayers,
    EngineWorkshopMounts,
};
#[cfg(target_os = "linux")]
use crate::fixes::engine_functions_found;
use crate::fixes::game_module_hooked;
use crate::fixes::scoreboard_trim::Scoreboard;
#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_set_configstring;
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
use crate::hooks::shinqlx_cvar_get;
#[cfg(feature = "last-standing-fix")]
use crate::hooks::shinqlx_ft_last_standing;
#[cfg(feature = "demo-recording")]
use crate::hooks::shinqlx_g_clientthink;
#[cfg(feature = "target-push-fix")]
use crate::hooks::shinqlx_g_sound;
#[cfg(not(test))]
use crate::hooks::shinqlx_set_configstring;
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
use crate::hooks::shinqlx_sv_handlesteampacket;
use crate::hooks::{
    ShiNQlx_Com_Printf, ShiNQlx_SV_SendServerCommand, shinqlx_client_connect, shinqlx_clientspawn,
    shinqlx_cmd_addcommand, shinqlx_cvar_set2, shinqlx_fire_weapon, shinqlx_g_damage,
    shinqlx_g_initgame, shinqlx_g_runframe, shinqlx_g_shutdowngame, shinqlx_g_startkamikaze,
    shinqlx_scoreboard, shinqlx_stats_flag_status, shinqlx_stats_medal,
    shinqlx_sv_cliententerworld, shinqlx_sv_dropclient, shinqlx_sv_executeclientcommand,
    shinqlx_sv_map_f, shinqlx_sv_setconfigstring, shinqlx_sv_spawnserver,
    shinqlx_sys_setmoduleoffset, shinqlx_touch_item,
};
use crate::python::{
    PythonGameEvents, PythonPermissionLevels, PythonPluginControl, PythonScripting,
};
use crate::redis_database::RedisDatabase;
use crate::rust_plugins;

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
        sv_map_f: shinqlx_sv_map_f,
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
        #[cfg(feature = "last-standing-fix")]
        ft_last_standing: shinqlx_ft_last_standing,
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

/// The adapter behind a port: the one of the running engine unless a test replaced it.
struct Port<T: ?Sized> {
    #[cfg(test)]
    engine: Arc<T>,
    // arc_swap cannot hold an unsized value itself, so the adapter sits in a second Arc.
    current: ArcSwap<Arc<T>>,
}

impl<T: ?Sized> Port<T> {
    fn new(engine: Arc<T>) -> Self {
        Self {
            #[cfg(test)]
            engine: Arc::clone(&engine),
            current: ArcSwap::from_pointee(engine),
        }
    }

    fn get(&self) -> Arc<T> {
        Arc::clone(&**self.current.load())
    }

    #[cfg(test)]
    fn replace(&'static self, adapter: Arc<T>) -> Reset<T> {
        self.current.store(Arc::new(adapter));
        Reset(self)
    }
}

/// Puts the adapter of the engine back in its port when it is dropped.
#[cfg(test)]
pub(crate) struct Reset<T: ?Sized + 'static>(&'static Port<T>);

#[cfg(test)]
impl<T: ?Sized> Drop for Reset<T> {
    fn drop(&mut self) {
        self.0.current.store(Arc::new(Arc::clone(&self.0.engine)));
    }
}

static CONSOLE: LazyLock<Port<dyn Console>> = LazyLock::new(|| Port::new(Arc::new(EngineConsole)));

/// The console of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn console() -> Arc<dyn Console> {
    CONSOLE.get()
}

/// Puts `console` in place of the console of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_console(console: MemoryConsole) -> ConsoleReset {
    ConsoleReset {
        _reset: CONSOLE.replace(Arc::new(console.clone())),
        console,
    }
}

/// Resets the console on drop and checks the commands the memory console was told to expect.
#[cfg(test)]
pub(crate) struct ConsoleReset {
    console: MemoryConsole,
    _reset: Reset<dyn Console>,
}

#[cfg(test)]
impl Drop for ConsoleReset {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.console.assert_expected();
        }
    }
}

static COMMAND_LINE: LazyLock<Port<dyn CommandLine>> =
    LazyLock::new(|| Port::new(Arc::new(EngineCommandLine)));

/// The arguments of the running console command; the adapter of the running engine unless a test
/// replaced it.
pub(crate) fn command_line() -> Arc<dyn CommandLine> {
    COMMAND_LINE.get()
}

/// Puts `command_line` in place of the command line of the engine until the returned guard is
/// dropped.
#[cfg(test)]
pub(crate) fn replace_command_line(command_line: MemoryCommandLine) -> CommandLineReset {
    COMMAND_LINE.replace(Arc::new(command_line))
}

#[cfg(test)]
pub(crate) type CommandLineReset = Reset<dyn CommandLine>;

static CONFIGSTRINGS: LazyLock<Port<dyn ConfigstringStore>> =
    LazyLock::new(|| Port::new(Arc::new(EngineConfigstrings)));

/// The configstrings of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn configstrings() -> Arc<dyn ConfigstringStore> {
    CONFIGSTRINGS.get()
}

/// Puts `store` in place of the configstrings of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_configstrings(
    store: impl ConfigstringStore + 'static,
) -> Reset<dyn ConfigstringStore> {
    CONFIGSTRINGS.replace(Arc::new(store))
}

/// What the hub reads from the running game to tell what commands and configstrings mean.
struct RunningGame;

impl GameState for RunningGame {
    fn team(&self, client_id: i32) -> Option<Team> {
        players().entity(client_id).map(|entity| entity.team)
    }

    fn user_info(&self, client_id: i32) -> Option<String> {
        players()
            .client(client_id)
            .filter(|client| !client.is_free())
            .map(|client| client.user_info)
    }

    fn configstring(&self, index: u32) -> Option<String> {
        u16::try_from(index)
            .ok()
            .and_then(|index| configstrings().get(index).ok())
    }

    fn cvar(&self, name: &str) -> Option<String> {
        cvars().get(name).ok().flatten()
    }
}

static KEPT_REPLIES: LazyLock<Arc<KeptReplies>> = LazyLock::new(Arc::default);

/// The channels that commands of the plugins in Rust keep to answer in them later.
pub(crate) fn kept_replies() -> Arc<KeptReplies> {
    Arc::clone(&KEPT_REPLIES)
}

static CONSOLE_CAPTURE: LazyLock<Arc<ConsoleCapture>> = LazyLock::new(Arc::default);

/// What the console prints while a plugin runs a command and reads the answer.
pub(crate) fn console_capture() -> Arc<ConsoleCapture> {
    Arc::clone(&CONSOLE_CAPTURE)
}

static EVENT_HUB: LazyLock<Arc<EventHub>> = LazyLock::new(|| {
    let hub = Arc::new(
        EventHub::with_state(Arc::new(RunningGame))
            .with_console_capture(Arc::clone(&CONSOLE_CAPTURE)),
    );
    hub.subscribe(Priority::Normal, Arc::new(PythonGameEvents));
    hub
});

static GAME_EVENTS: LazyLock<Port<dyn GameEvents>> =
    LazyLock::new(|| Port::new(Arc::clone(&*EVENT_HUB) as Arc<dyn GameEvents>));

/// The events of the game: the hub of the subscribers, the Python plugins among them, unless a
/// test replaced it.
pub(crate) fn game_events() -> Arc<dyn GameEvents> {
    GAME_EVENTS.get()
}

/// Lets `subscriber` see the events of the game after the subscribers with a higher priority, and
/// after the Python plugins when it has the priority `Normal`.
pub(crate) fn subscribe_events(
    priority: Priority,
    subscriber: Arc<dyn GameEvents>,
) -> SubscriptionId {
    EVENT_HUB.subscribe(priority, subscriber)
}

/// Stops the events for the subscription, `false` if there was none with that id.
#[cfg(test)]
pub(crate) fn unsubscribe_events(id: SubscriptionId) -> bool {
    EVENT_HUB.unsubscribe(id)
}

/// Puts `events` in place of the Python plugins until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_game_events(events: impl GameEvents + 'static) -> Reset<dyn GameEvents> {
    GAME_EVENTS.replace(Arc::new(events))
}

static SCRIPTING: LazyLock<Port<dyn Scripting>> =
    LazyLock::new(|| Port::new(Arc::new(PythonScripting)));

/// The scripting layer of the server; the Python interpreter unless a test replaced it.
pub(crate) fn scripting() -> Arc<dyn Scripting> {
    SCRIPTING.get()
}

/// Starts the scripting layer for the engine, which asks for it once its commands are registered.
fn initialize_scripting() -> Result<(), PythonInitializationError> {
    scripting().initialize()?;
    rust_plugins::start();
    Ok(())
}

/// Puts `scripting` in place of the Python interpreter until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_scripting(scripting: impl Scripting + 'static) -> Reset<dyn Scripting> {
    SCRIPTING.replace(Arc::new(scripting))
}

static NATIVE_COMMANDS: LazyLock<Port<dyn Commands>> =
    LazyLock::new(|| Port::new(Arc::new(CommandRegistry::default())));

/// The commands that are registered without Python.
pub(crate) fn commands() -> Arc<dyn Commands> {
    NATIVE_COMMANDS.get()
}

/// Puts `commands` in place of the registry until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_commands(commands: impl Commands + 'static) -> Reset<dyn Commands> {
    NATIVE_COMMANDS.replace(Arc::new(commands))
}

static PERMISSION_LEVELS: LazyLock<Port<dyn PermissionLevels>> =
    LazyLock::new(|| Port::new(Arc::new(PythonPermissionLevels)));

/// The permission levels of the players; the database of the plugins unless a test replaced it.
pub(crate) fn permission_levels() -> Arc<dyn PermissionLevels> {
    PERMISSION_LEVELS.get()
}

/// Puts `levels` in place of the database until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_permission_levels(
    levels: impl PermissionLevels + 'static,
) -> Reset<dyn PermissionLevels> {
    PERMISSION_LEVELS.replace(Arc::new(levels))
}

static DATABASE: LazyLock<Port<dyn Database>> =
    LazyLock::new(|| Port::new(Arc::new(RedisDatabase::configured_by_cvars())));

/// The database of the plugins in Rust; Redis, as the cvars configure it, unless a test replaced it.
pub(crate) fn database() -> Arc<dyn Database> {
    DATABASE.get()
}

/// Puts `database` in place of Redis until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_database(database: impl Database + 'static) -> Reset<dyn Database> {
    DATABASE.replace(Arc::new(database))
}

static ENTITIES: LazyLock<Port<dyn Entities>> =
    LazyLock::new(|| Port::new(Arc::new(EngineEntities)));

/// The entities of the game; the adapter of the running engine unless a test replaced it.
pub(crate) fn entities() -> Arc<dyn Entities> {
    ENTITIES.get()
}

/// Puts `entities` in place of the entities of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_entities(entities: impl Entities + 'static) -> Reset<dyn Entities> {
    ENTITIES.replace(Arc::new(entities))
}

static ENTITY_CONTROL: LazyLock<Port<dyn EntityControl>> =
    LazyLock::new(|| Port::new(Arc::new(EngineEntityControl)));

/// Changes the entities of the game; the adapter of the running engine unless a test replaced it.
pub(crate) fn entity_control() -> Arc<dyn EntityControl> {
    ENTITY_CONTROL.get()
}

/// Puts `control` in place of the entity control of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_entity_control(
    control: impl EntityControl + 'static,
) -> Reset<dyn EntityControl> {
    ENTITY_CONTROL.replace(Arc::new(control))
}

static LEVEL: LazyLock<Port<dyn Level>> = LazyLock::new(|| Port::new(Arc::new(EngineLevel)));

/// The running level; the adapter of the running engine unless a test replaced it.
pub(crate) fn level() -> Arc<dyn Level> {
    LEVEL.get()
}

/// Puts `level` in place of the level of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_level(level: impl Level + 'static) -> Reset<dyn Level> {
    LEVEL.replace(Arc::new(level))
}

static WORKSHOP_MOUNTS: LazyLock<Port<dyn WorkshopMounts>> =
    LazyLock::new(|| Port::new(Arc::new(EngineWorkshopMounts)));

/// The mounted workshop items; the adapter of the running engine unless a test replaced it.
pub(crate) fn workshop_mounts() -> Arc<dyn WorkshopMounts> {
    WORKSHOP_MOUNTS.get()
}

/// Puts `mounts` in place of the workshop items of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_workshop_mounts(
    mounts: impl WorkshopMounts + 'static,
) -> Reset<dyn WorkshopMounts> {
    WORKSHOP_MOUNTS.replace(Arc::new(mounts))
}

static PLUGIN_CONTROL: LazyLock<Port<dyn PluginControl>> =
    LazyLock::new(|| Port::new(Arc::new(PythonPluginControl)));

/// The plugin loader of the server.
pub(crate) fn plugin_control() -> Arc<dyn PluginControl> {
    PLUGIN_CONTROL.get()
}

/// Puts `control` in place of the plugin loader until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_plugin_control(
    control: impl PluginControl + 'static,
) -> Reset<dyn PluginControl> {
    PLUGIN_CONTROL.replace(Arc::new(control))
}

static DEMO_RECORDER: LazyLock<Port<dyn DemoRecorder>> = LazyLock::new(|| {
    #[cfg(feature = "demo-recording")]
    let recorder: Arc<dyn DemoRecorder> = Arc::new(crate::demo_capture::CatalogRecorder);
    #[cfg(not(feature = "demo-recording"))]
    let recorder: Arc<dyn DemoRecorder> =
        Arc::new(crate::domain::demo_recorder::UnavailableRecorder);
    Port::new(recorder)
});

/// The recorder of the matches; the catalog of the server unless a test replaced it, and one that
/// records nothing in a build without the feature `demo-recording`.
pub(crate) fn demo_recorder() -> Arc<dyn DemoRecorder> {
    DEMO_RECORDER.get()
}

/// Puts `recorder` in place of the recorder of the matches until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_demo_recorder(
    recorder: impl DemoRecorder + 'static,
) -> Reset<dyn DemoRecorder> {
    DEMO_RECORDER.replace(Arc::new(recorder))
}

static CLIENT_COMMANDS: LazyLock<Port<dyn ClientCommands>> =
    LazyLock::new(|| Port::new(Arc::new(EngineClientCommands)));

/// The commands to and from the clients; the adapter of the running engine unless a test replaced it.
pub(crate) fn client_commands() -> Arc<dyn ClientCommands> {
    CLIENT_COMMANDS.get()
}

/// Puts `commands` in place of the client commands of the engine until the returned guard is
/// dropped.
#[cfg(test)]
pub(crate) fn replace_client_commands(
    commands: impl ClientCommands + 'static,
) -> ClientCommandsReset {
    CLIENT_COMMANDS.replace(Arc::new(commands))
}

#[cfg(test)]
pub(crate) type ClientCommandsReset = Reset<dyn ClientCommands>;

static PLAYER_CONTROL: LazyLock<Port<dyn PlayerControl>> =
    LazyLock::new(|| Port::new(Arc::new(EnginePlayerControl)));

/// Changes the players of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn player_control() -> Arc<dyn PlayerControl> {
    PLAYER_CONTROL.get()
}

/// Puts `control` in place of the player control of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_player_control(
    control: impl PlayerControl + 'static,
) -> Reset<dyn PlayerControl> {
    PLAYER_CONTROL.replace(Arc::new(control))
}

static PLAYERS: LazyLock<Port<dyn Players>> = LazyLock::new(|| Port::new(Arc::new(EnginePlayers)));

/// The players of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn players() -> Arc<dyn Players> {
    PLAYERS.get()
}

/// Puts `players` in place of the players of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_players(players: impl Players + 'static) -> Reset<dyn Players> {
    PLAYERS.replace(Arc::new(players))
}

static CVARS: LazyLock<Port<dyn CvarStore>> = LazyLock::new(|| Port::new(Arc::new(EngineCvars)));

/// The cvars of the server; the adapter of the running engine unless a test replaced it.
pub(crate) fn cvars() -> Arc<dyn CvarStore> {
    CVARS.get()
}

/// Puts `store` in place of the cvars of the engine until the returned guard is dropped.
#[cfg(test)]
pub(crate) fn replace_cvars(store: impl CvarStore + 'static) -> Reset<dyn CvarStore> {
    CVARS.replace(Arc::new(store))
}

#[cfg(test)]
mod event_subscription_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::{game_events, subscribe_events, unsubscribe_events};
    use crate::domain::game_events::memory::{GameEvent, MemoryGameEvents};
    use crate::domain::priority::Priority;
    use crate::test_prelude::*;

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_subscriber_sees_the_events_until_it_is_cancelled() {
        let events = MemoryGameEvents::default();
        let id = subscribe_events(Priority::Highest, Arc::new(events.clone()));

        game_events().client_loaded(7);
        assert!(unsubscribe_events(id));
        game_events().client_loaded(8);

        assert_eq!(events.events(), [GameEvent::ClientLoaded(7)]);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_subscriber_can_drop_a_client_command_of_the_game() {
        let events = MemoryGameEvents::default().swallowing_client_commands();
        let id = subscribe_events(Priority::Highest, Arc::new(events));

        let result = game_events().client_command(3, "kill");
        unsubscribe_events(id);

        assert_eq!(result, None);
    }
}

#[cfg(test)]
mod running_game_tests {
    use pretty_assertions::assert_eq;

    use crate::domain::derived_events::{CS_ROUND_STATUS, CS_SERVERINFO, CS_VOTE_STRING};
    use crate::engine::types;

    #[test]
    fn the_configstring_indices_of_the_domain_are_those_of_the_engine() {
        assert_eq!(CS_SERVERINFO, types::CS_SERVERINFO);
        assert_eq!(CS_VOTE_STRING, types::CS_VOTE_STRING);
        assert_eq!(CS_ROUND_STATUS, types::CS_ROUND_STATUS);
    }
}
