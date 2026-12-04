use core::hint::cold_path;

use log::info;
use pyo3::{
    exceptions::PyEnvironmentError,
    intern,
    types::{IntoPyDict, PyDict, PyTuple},
};
use tap::TapOptional;

use super::{
    BLUE_TEAM_CHAT_CHANNEL, CHAT_CHANNEL, COMMANDS, CONSOLE_CHANNEL, ConnectionStates,
    DEFAULT_PLUGINS, EVENT_DISPATCHERS, FREE_CHAT_CHANNEL, GameTypes, MODULES, PluginLoadError,
    PluginUnloadError, RED_TEAM_CHAT_CHANNEL, SHINQLX_THREADNAME, SPECTATOR_CHAT_CHANNEL, Teams,
    decorators, delay,
    events::{NO_DEBUG_EVENTS_CVAR, configure_no_debug_events},
    events_enum::register_events_enum,
    handlers, initialize, initialize_cvars, later, load_plugin, load_preset_plugins, next_frame,
    pyshinqlx_configure_logger, pyshinqlx_get_logger, pyshinqlx_handle_exception,
    pyshinqlx_handle_threading_exception, pyshinqlx_log_exception, pyshinqlx_owner,
    pyshinqlx_parse_variables, reload_plugin, set_map_subtitles, set_plugins_version, thread,
    try_get_plugins_path, unload_plugin, uptime,
};
#[cfg(feature = "zmq-stats")]
use crate::python::{StatsListener, stats_listener::socket::StatsListenerMethods};
use crate::{
    MAIN_ENGINE,
    engine::FindCVar,
    python::{
        AbstractChannel, AbstractDatabase, AbstractDummyPlayer, ArenaInfo, ChatChannel,
        ClientCommandChannel, Command, CommandInvoker, ConfigString, ConnectionState,
        ConsoleChannel, CvarFlags, DamageFlags, DemoPlayer, DemoRequest, DemoResult, DemoScore,
        DemoStatus, EntityInfo, ExportedDemo, FactoryInfo, Flight, Game, GameState, Holdable,
        MAX_MSG_LENGTH, MapInfo, MapSource, MeansOfDeath, NonexistentGameError,
        NonexistentPlayerError, Permission, PlayerInfo, PlayerState, PlayerStats, Plugin, Powerups,
        Priority, Privileges, RconDummyPlayer, Recording, Redis, ReturnCode, RoundState, Team,
        TeamChatChannel, TellChannel, Vector3, VoteState, Weapon, Weapons,
        embed::{
            pyshinqlx_add_console_command, pyshinqlx_allow_single_player, pyshinqlx_callvote,
            pyshinqlx_client_command, pyshinqlx_console_command, pyshinqlx_console_print,
            pyshinqlx_destroy_kamikaze_timers, pyshinqlx_dev_print_items, pyshinqlx_drop_holdable,
            pyshinqlx_entities, pyshinqlx_factories, pyshinqlx_factory_info, pyshinqlx_force_vote,
            pyshinqlx_force_weapon_respawn_time, pyshinqlx_get_configstring, pyshinqlx_get_cvar,
            pyshinqlx_get_entity_targets, pyshinqlx_get_userinfo, pyshinqlx_kick,
            pyshinqlx_map_info, pyshinqlx_maps, pyshinqlx_move_entity, pyshinqlx_noclip,
            pyshinqlx_player_info, pyshinqlx_player_spawn, pyshinqlx_player_state,
            pyshinqlx_player_stats, pyshinqlx_players_info, pyshinqlx_register_handler,
            pyshinqlx_reload_maps, pyshinqlx_remove_dropped_items, pyshinqlx_remove_entity,
            pyshinqlx_replace_items, pyshinqlx_send_server_command, pyshinqlx_set_ammo,
            pyshinqlx_set_armor, pyshinqlx_set_configstring, pyshinqlx_set_cvar,
            pyshinqlx_set_cvar_limit, pyshinqlx_set_cvar_limit_once, pyshinqlx_set_cvar_once,
            pyshinqlx_set_flight, pyshinqlx_set_health, pyshinqlx_set_holdable,
            pyshinqlx_set_invulnerability, pyshinqlx_set_position, pyshinqlx_set_powerups,
            pyshinqlx_set_privileges, pyshinqlx_set_score, pyshinqlx_set_velocity,
            pyshinqlx_set_weapon, pyshinqlx_set_weapons, pyshinqlx_slay_with_mod,
            pyshinqlx_spawn_entity, pyshinqlx_spawn_item,
        },
        events::{
            ChatEventDispatcher, ClientCommandDispatcher, CommandDispatcher,
            ConsolePrintDispatcher, CvarChangedDispatcher, DamageDispatcher, DeathDispatcher,
            DemoFinishedDispatcher, EventDispatcher, EventDispatcherManager,
            EventDispatcherManagerMethods, FlagStatusDispatcher, FrameEventDispatcher,
            GameCountdownDispatcher, GameEndDispatcher, GameStartDispatcher, ItemPickupDispatcher,
            ItemTouchDispatcher, KamikazeExplodeDispatcher, KamikazeUseDispatcher, KillDispatcher,
            MapDispatcher, MedalDispatcher, NewGameDispatcher, ObjectiveDispatcher,
            PlayerConnectDispatcher, PlayerDisconnectDispatcher, PlayerLoadedDispatcher,
            PlayerSpawnDispatcher, RoundCountdownDispatcher, RoundEndDispatcher,
            RoundStartDispatcher, ServerCommandDispatcher, SetConfigstringDispatcher,
            StatsDispatcher, TeamSwitchAttemptDispatcher, TeamSwitchDispatcher, UnloadDispatcher,
            UserinfoDispatcher, VoteCalledDispatcher, VoteDispatcher, VoteEndedDispatcher,
            VoteStartedDispatcher, WeaponFiredDispatcher,
        },
        prelude::*,
        pyshinqlx_demo_status, pyshinqlx_export_demo, pyshinqlx_recording, pyshinqlx_recordings,
        pyshinqlx_request_demo,
    },
};

fn register_handlers_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let sched_module = m.py().import(intern!(m.py(), "sched"))?;
    m.add(
        intern!(m.py(), "frame_tasks"),
        sched_module.call_method0(intern!(m.py(), "scheduler"))?,
    )?;
    let queue_module = m.py().import(intern!(m.py(), "queue"))?;
    m.add(
        intern!(m.py(), "next_frame_tasks"),
        queue_module.call_method0(intern!(m.py(), "SimpleQueue"))?,
    )?;

    m.add_function(wrap_pyfunction!(handlers::handle_rcon, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_client_command, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_server_command, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_frame, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_new_game, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_set_configstring, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_player_connect, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_player_loaded, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_player_disconnect, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_player_spawn, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_cvar_changed, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_item_pickup, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_item_touch, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_weapon_fired, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_objective, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_medal, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_flag_status, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_kamikaze_use, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_kamikaze_explode, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_damage, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::handle_console_print, m)?)?;
    m.add_function(wrap_pyfunction!(handlers::redirect_print, m)?)?;
    m.add_class::<handlers::PrintRedirector>()?;
    m.add_function(wrap_pyfunction!(handlers::register_handlers, m)?)?;

    Ok(())
}

/// Called internally when everything else has been set up.
#[pyfunction(name = "late_init", pass_module)]
pub(super) fn late_init(module: &Bound<'_, PyModule>) -> PyResult<()> {
    initialize_cvars(module.py())?;

    MAIN_ENGINE.load().as_ref().map_or_else(
        || {
            cold_path();
            Err(PyEnvironmentError::new_err("no main engine found"))
        },
        |main_engine| {
            let database_cvar = main_engine.find_cvar("qlx_database");
            if database_cvar.is_some_and(|value| value.get_string().to_lowercase() == "redis") {
                let redis_database_class = module.py().get_type::<Redis>();
                module
                    .py()
                    .get_type::<Plugin>()
                    .setattr(intern!(module.py(), "database"), &redis_database_class)?;
            }

            let sys_module = module.py().import(intern!(module.py(), "sys"))?;

            if let Ok(real_plugins_path) = try_get_plugins_path() {
                set_plugins_version(module, &real_plugins_path.to_string_lossy());

                real_plugins_path
                    .parent()
                    .map(|value| value.to_string_lossy())
                    .map_or_else(
                        || {
                            cold_path();
                            Err(PyEnvironmentError::new_err(
                                "could not determine directory name of qlx_pluginsPath",
                            ))
                        },
                        |plugins_path_dirname| {
                            let sys_path_module =
                                sys_module.getattr(intern!(module.py(), "path"))?;
                            sys_path_module.call_method1(
                                intern!(module.py(), "append"),
                                (plugins_path_dirname,),
                            )
                        },
                    )?;
            }

            main_engine
                .find_cvar(NO_DEBUG_EVENTS_CVAR)
                .tap_some(|cvar| configure_no_debug_events(&cvar.get_string()));

            pyshinqlx_configure_logger(module.py())?;

            #[cfg(all(target_os = "linux", not(test)))]
            {
                let homepath = main_engine
                    .find_cvar("fs_homepath")
                    .map(|cvar| cvar.get_string().to_string())
                    .unwrap_or_default();
                let scan_setting = main_engine
                    .find_cvar(crate::maps::store::SCAN_CVAR)
                    .map_or_else(|| "1".to_owned(), |cvar| cvar.get_string().to_string());
                // SAFETY: late_init runs on the main thread after the engine has started its file system.
                unsafe { crate::engine::qzeroded::fs::start_map_scan(&homepath, &scan_setting) };
            }

            let handle_exception = module.getattr(intern!(module.py(), "handle_exception"))?;
            sys_module.setattr(intern!(module.py(), "excepthook"), handle_exception)?;

            let threading_module = module.py().import(intern!(module.py(), "threading"))?;
            let threading_except_hook =
                module.getattr(intern!(module.py(), "threading_excepthook"))?;
            threading_module.setattr(intern!(module.py(), "excepthook"), threading_except_hook)?;

            info!(target: "shinqlx", func = "late_init"; "Loading preset plugins...");

            load_preset_plugins(module.py())?;

            #[cfg(feature = "zmq-stats")]
            let stats_enable_cvar = main_engine.find_cvar("zmq_stats_enable");
            #[cfg(feature = "zmq-stats")]
            if stats_enable_cvar.is_some_and(|value| value.get_string() != "0") {
                let stats_value = Bound::new(module.py(), StatsListener::py_new()?)?;
                module.setattr(intern!(module.py(), "_stats"), &stats_value)?;

                info!(
                    target: "shinqlx",
                    func = "late_init";
                    "Stats listener started on {}.",
                    stats_value.get().address
                );

                stats_value.keep_receiving()?;
            }

            info!(target: "shinqlx", func = "late_init"; "We're good to go!");
            Ok(())
        },
    )
}

#[pymodule()]
#[pyo3(name = "shinqlx", gil_used = true)]
pub(super) fn pyshinqlx_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let shinqlx_version = env!("SHINQLX_VERSION");
    m.add("__version__", shinqlx_version)?;

    let version_info = match semver::Version::parse(shinqlx_version) {
        Err(_) => {
            cold_path();
            (999, 999, 999)
        }
        Ok(version) => (version.major, version.minor, version.patch),
    };
    m.add("__version_info__", version_info)?;
    m.add("__plugins_version__", "NOT_SET")?;

    m.add("_map_title", "")?;
    m.add("_map_subtitle1", "")?;
    m.add("_map_subtitle2", "")?;
    m.add("DEBUG", cfg!(debug_assertions))?;

    register_shinqlx_module(m)?;
    register_core_module(m)?;
    register_game_module(m)?;
    register_player_module(m)?;
    register_commands_module(m)?;
    register_handlers_module(m)?;
    register_events_module(m)?;
    #[cfg(feature = "zmq-stats")]
    register_zmq_module(m)?;
    register_plugin_module(m)?;
    register_database_submodule(m)?;

    Ok(())
}

fn register_shinqlx_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // The constants are exported first because Python functions may use them as keyword defaults.
    m.add("RET_NONE", ReturnCode::NONE as i32)?;
    m.add("RET_STOP", ReturnCode::STOP as i32)?;
    m.add("RET_STOP_EVENT", ReturnCode::STOP_EVENT as i32)?;
    m.add("RET_STOP_ALL", ReturnCode::STOP_ALL as i32)?;
    m.add("RET_USAGE", ReturnCode::USAGE as i32)?;
    m.add("PRI_HIGHEST", Priority::HIGHEST as i32)?;
    m.add("PRI_HIGH", Priority::HIGH as i32)?;
    m.add("PRI_NORMAL", Priority::NORMAL as i32)?;
    m.add("PRI_LOW", Priority::LOW as i32)?;
    m.add("PRI_LOWEST", Priority::LOWEST as i32)?;

    m.add("CVAR_ARCHIVE", CvarFlags::ARCHIVE.__index__())?;
    m.add("CVAR_USERINFO", CvarFlags::USERINFO.__index__())?;
    m.add("CVAR_SERVERINFO", CvarFlags::SERVERINFO.__index__())?;
    m.add("CVAR_SYSTEMINFO", CvarFlags::SYSTEMINFO.__index__())?;
    m.add("CVAR_INIT", CvarFlags::INIT.__index__())?;
    m.add("CVAR_LATCH", CvarFlags::LATCH.__index__())?;
    m.add("CVAR_ROM", CvarFlags::ROM.__index__())?;
    m.add("CVAR_USER_CREATED", CvarFlags::USER_CREATED.__index__())?;
    m.add("CVAR_TEMP", CvarFlags::TEMP.__index__())?;
    m.add("CVAR_CHEAT", CvarFlags::CHEAT.__index__())?;
    m.add("CVAR_NORESTART", CvarFlags::NORESTART.__index__())?;

    m.add("PRIV_NONE", Privileges::NONE as i32)?;
    m.add("PRIV_MOD", Privileges::MOD as i32)?;
    m.add("PRIV_ADMIN", Privileges::ADMIN as i32)?;
    m.add("PRIV_ROOT", Privileges::ROOT as i32)?;
    m.add("PRIV_BANNED", Privileges::BANNED as i32)?;

    m.add("CS_FREE", ConnectionState::FREE as i32)?;
    m.add("CS_ZOMBIE", ConnectionState::ZOMBIE as i32)?;
    m.add("CS_CONNECTED", ConnectionState::CONNECTED as i32)?;
    m.add("CS_PRIMED", ConnectionState::PRIMED as i32)?;
    m.add("CS_ACTIVE", ConnectionState::ACTIVE as i32)?;

    m.add("TEAM_FREE", Team::FREE as i32)?;
    m.add("TEAM_RED", Team::RED as i32)?;
    m.add("TEAM_BLUE", Team::BLUE as i32)?;
    m.add("TEAM_SPECTATOR", Team::SPECTATOR as i32)?;

    m.add("MOD_UNKNOWN", MeansOfDeath::UNKNOWN as i32)?;
    m.add("MOD_SHOTGUN", MeansOfDeath::SHOTGUN as i32)?;
    m.add("MOD_GAUNTLET", MeansOfDeath::GAUNTLET as i32)?;
    m.add("MOD_MACHINEGUN", MeansOfDeath::MACHINEGUN as i32)?;
    m.add("MOD_GRENADE", MeansOfDeath::GRENADE as i32)?;
    m.add("MOD_GRENADE_SPLASH", MeansOfDeath::GRENADE_SPLASH as i32)?;
    m.add("MOD_ROCKET", MeansOfDeath::ROCKET as i32)?;
    m.add("MOD_ROCKET_SPLASH", MeansOfDeath::ROCKET_SPLASH as i32)?;
    m.add("MOD_PLASMA", MeansOfDeath::PLASMA as i32)?;
    m.add("MOD_PLASMA_SPLASH", MeansOfDeath::PLASMA_SPLASH as i32)?;
    m.add("MOD_RAILGUN", MeansOfDeath::RAILGUN as i32)?;
    m.add("MOD_LIGHTNING", MeansOfDeath::LIGHTNING as i32)?;
    m.add("MOD_BFG", MeansOfDeath::BFG as i32)?;
    m.add("MOD_BFG_SPLASH", MeansOfDeath::BFG_SPLASH as i32)?;
    m.add("MOD_WATER", MeansOfDeath::WATER as i32)?;
    m.add("MOD_SLIME", MeansOfDeath::SLIME as i32)?;
    m.add("MOD_LAVA", MeansOfDeath::LAVA as i32)?;
    m.add("MOD_CRUSH", MeansOfDeath::CRUSH as i32)?;
    m.add("MOD_TELEFRAG", MeansOfDeath::TELEFRAG as i32)?;
    m.add("MOD_FALLING", MeansOfDeath::FALLING as i32)?;
    m.add("MOD_SUICIDE", MeansOfDeath::SUICIDE as i32)?;
    m.add("MOD_TARGET_LASER", MeansOfDeath::TARGET_LASER as i32)?;
    m.add("MOD_TRIGGER_HURT", MeansOfDeath::TRIGGER_HURT as i32)?;
    m.add("MOD_NAIL", MeansOfDeath::NAIL as i32)?;
    m.add("MOD_CHAINGUN", MeansOfDeath::CHAINGUN as i32)?;
    m.add("MOD_PROXIMITY_MINE", MeansOfDeath::PROXIMITY_MINE as i32)?;
    m.add("MOD_KAMIKAZE", MeansOfDeath::KAMIKAZE as i32)?;
    m.add("MOD_JUICED", MeansOfDeath::JUICED as i32)?;
    m.add("MOD_GRAPPLE", MeansOfDeath::GRAPPLE as i32)?;
    m.add("MOD_SWITCH_TEAMS", MeansOfDeath::SWITCH_TEAMS as i32)?;
    m.add("MOD_THAW", MeansOfDeath::THAW as i32)?;
    m.add(
        "MOD_LIGHTNING_DISCHARGE",
        MeansOfDeath::LIGHTNING_DISCHARGE as i32,
    )?;
    m.add("MOD_HMG", MeansOfDeath::HMG as i32)?;
    m.add(
        "MOD_RAILGUN_HEADSHOT",
        MeansOfDeath::RAILGUN_HEADSHOT as i32,
    )?;

    m.add("DAMAGE_RADIUS", DamageFlags::RADIUS.__index__())?;
    m.add("DAMAGE_NO_ARMOR", DamageFlags::NO_ARMOR.__index__())?;
    m.add("DAMAGE_NO_KNOCKBACK", DamageFlags::NO_KNOCKBACK.__index__())?;
    m.add(
        "DAMAGE_NO_PROTECTION",
        DamageFlags::NO_PROTECTION.__index__(),
    )?;
    m.add(
        "DAMAGE_NO_TEAM_PROTECTION",
        DamageFlags::NO_TEAM_PROTECTION.__index__(),
    )?;

    m.add_class::<Vector3>()?;
    m.add_class::<Flight>()?;
    m.add_class::<ConfigString>()?;
    m.add_class::<Team>()?;
    m.add_class::<Privileges>()?;
    m.add_class::<ConnectionState>()?;
    m.add_class::<Priority>()?;
    m.add_class::<ReturnCode>()?;
    m.add_class::<VoteState>()?;
    m.add_class::<Weapon>()?;
    m.add_class::<Permission>()?;
    register_events_enum(m)?;
    m.add_class::<GameState>()?;
    m.add_class::<RoundState>()?;
    m.add_class::<Holdable>()?;
    m.add_class::<CvarFlags>()?;
    m.add_class::<DamageFlags>()?;
    m.add_class::<MeansOfDeath>()?;
    m.add_class::<Powerups>()?;
    m.add_class::<Weapons>()?;
    m.add_class::<PlayerInfo>()?;
    m.add_class::<EntityInfo>()?;
    m.add_class::<MapSource>()?;
    m.add_class::<DemoPlayer>()?;
    m.add_class::<DemoRequest>()?;
    m.add_class::<DemoResult>()?;
    m.add_class::<DemoScore>()?;
    m.add_class::<Recording>()?;
    m.add_class::<DemoStatus>()?;
    m.add_class::<ExportedDemo>()?;
    m.add_class::<ArenaInfo>()?;
    m.add_class::<MapInfo>()?;
    m.add_class::<FactoryInfo>()?;
    m.add_class::<PlayerState>()?;
    m.add_class::<PlayerStats>()?;

    m.add_function(wrap_pyfunction!(pyshinqlx_player_info, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_players_info, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_get_userinfo, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_send_server_command, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_client_command, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_console_command, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_get_cvar, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_cvar, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_cvar_limit, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_kick, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_console_print, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_get_configstring, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_configstring, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_force_vote, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_add_console_command, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_register_handler, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_player_state, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_player_stats, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_position, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_velocity, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_noclip, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_health, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_armor, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_weapons, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_weapon, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_ammo, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_powerups, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_holdable, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_drop_holdable, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_flight, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_invulnerability, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_score, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_callvote, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_allow_single_player, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_player_spawn, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_privileges, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_destroy_kamikaze_timers, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_spawn_item, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_remove_dropped_items, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_slay_with_mod, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_replace_items, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_dev_print_items, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_force_weapon_respawn_time, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_get_entity_targets, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_entities, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_remove_entity, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_maps, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_map_info, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_demo_status, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_recordings, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_recording, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_request_demo, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_export_demo, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_factories, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_factory_info, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_reload_maps, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_move_entity, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_spawn_entity, m)?)?;

    Ok(())
}

fn register_core_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("PluginLoadError", m.py().get_type::<PluginLoadError>())?;
    m.add("PluginUnloadError", m.py().get_type::<PluginUnloadError>())?;

    m.add(
        "TEAMS",
        [&Teams::Free, &Teams::Red, &Teams::Blue, &Teams::Spectator]
            .map(|team| (*team as i32, team.to_string()))
            .into_py_dict(m.py())?,
    )?;
    m.add(
        "GAMETYPES",
        GameTypes::ALL
            .map(|gametype| (gametype.id(), gametype.type_long()))
            .into_py_dict(m.py())?,
    )?;
    m.add(
        "GAMETYPES_SHORT",
        GameTypes::ALL
            .map(|gametype| (gametype.id(), gametype.type_short()))
            .into_py_dict(m.py())?,
    )?;
    m.add(
        "CONNECTION_STATES",
        [
            &ConnectionStates::Free,
            &ConnectionStates::Zombie,
            &ConnectionStates::Connected,
            &ConnectionStates::Primed,
            &ConnectionStates::Active,
        ]
        .map(|connection_state| (*connection_state as i32, connection_state.to_string()))
        .into_py_dict(m.py())?,
    )?;
    m.add(
        "WEAPONS",
        [
            &Weapon::GAUNTLET,
            &Weapon::MACHINEGUN,
            &Weapon::SHOTGUN,
            &Weapon::GRENADE_LAUNCHER,
            &Weapon::ROCKET_LAUNCHER,
            &Weapon::LIGHTNING,
            &Weapon::RAILGUN,
            &Weapon::PLASMAGUN,
            &Weapon::BFG,
            &Weapon::GRAPPLING_HOOK,
            &Weapon::NAILGUN,
            &Weapon::PROX_LAUNCHER,
            &Weapon::CHAINGUN,
            &Weapon::HMG,
            &Weapon::HANDS,
        ]
        .map(|weapon| (*weapon as i32, weapon.to_string()))
        .into_py_dict(m.py())?,
    )?;
    m.add("DEFAULT_PLUGINS", PyTuple::new(m.py(), DEFAULT_PLUGINS)?)?;

    m.add("_thread_count", 0)?;
    m.add("_thread_name", SHINQLX_THREADNAME)?;

    #[cfg(feature = "zmq-stats")]
    m.add("_stats", m.py().None())?;
    MODULES.store(Some(PyDict::new(m.py()).unbind().into()));
    m.add(
        "_modules",
        MODULES
            .load()
            .as_ref()
            .map(|modules| modules.as_ref().bind(m.py())),
    )?;

    m.add_function(wrap_pyfunction!(pyshinqlx_parse_variables, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_get_logger, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_configure_logger, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_log_exception, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_handle_exception, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_handle_threading_exception, m)?)?;
    m.add_function(wrap_pyfunction!(uptime, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_owner, m)?)?;
    #[cfg(feature = "zmq-stats")]
    m.add_function(wrap_pyfunction!(super::get_stats_listener, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_cvar_once, m)?)?;
    m.add_function(wrap_pyfunction!(pyshinqlx_set_cvar_limit_once, m)?)?;
    m.add_function(wrap_pyfunction!(set_plugins_version, m)?)?;
    m.add_function(wrap_pyfunction!(set_map_subtitles, m)?)?;
    m.add_function(wrap_pyfunction!(next_frame, m)?)?;
    m.add_function(wrap_pyfunction!(delay, m)?)?;
    m.add_function(wrap_pyfunction!(later, m)?)?;
    m.add_function(wrap_pyfunction!(thread, m)?)?;
    m.add_function(wrap_pyfunction!(load_preset_plugins, m)?)?;
    m.add_function(wrap_pyfunction!(load_plugin, m)?)?;
    m.add_function(wrap_pyfunction!(unload_plugin, m)?)?;
    m.add_function(wrap_pyfunction!(reload_plugin, m)?)?;
    m.add_function(wrap_pyfunction!(initialize_cvars, m)?)?;
    m.add_function(wrap_pyfunction!(initialize, m)?)?;
    m.add_function(wrap_pyfunction!(late_init, m)?)?;

    Ok(())
}

fn register_game_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Game>()?;
    m.add(
        "NonexistentGameError",
        m.py().get_type::<NonexistentGameError>(),
    )?;

    Ok(())
}

fn register_player_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Player>()?;
    m.add(
        "NonexistentPlayerError",
        m.py().get_type::<NonexistentPlayerError>(),
    )?;
    m.add_class::<AbstractDummyPlayer>()?;
    m.add_class::<RconDummyPlayer>()?;

    Ok(())
}

fn register_commands_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("MAX_MSG_LENGTH", MAX_MSG_LENGTH)?;
    let regex_module = m.py().import(intern!(m.py(), "re"))?;
    m.add(
        intern!(m.py(), "re_color_tag"),
        regex_module.call_method1(intern!(m.py(), "compile"), (r"\^[0-7]",))?,
    )?;
    m.add_class::<AbstractChannel>()?;
    m.add_class::<ChatChannel>()?;
    m.add_class::<TeamChatChannel>()?;
    m.add_class::<TellChannel>()?;
    m.add_class::<ConsoleChannel>()?;
    m.add_class::<ClientCommandChannel>()?;

    let all_chat_channel = Bound::new(
        m.py(),
        TeamChatChannel::py_new(
            m.py(),
            "all",
            "chat",
            "print \"{}\n\"\n",
            m.py().None().bind(m.py()),
            None,
        ),
    )?;
    CHAT_CHANNEL.store(Some(all_chat_channel.unbind().into()));
    m.add(
        "CHAT_CHANNEL",
        CHAT_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    let red_team_chat_channel = Bound::new(
        m.py(),
        TeamChatChannel::py_new(
            m.py(),
            "red",
            "red_team_chat",
            "print \"{}\n\"\n",
            m.py().None().bind(m.py()),
            None,
        ),
    )?;
    RED_TEAM_CHAT_CHANNEL.store(Some(red_team_chat_channel.unbind().into()));
    m.add(
        "RED_TEAM_CHAT_CHANNEL",
        RED_TEAM_CHAT_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    let blue_team_chat_channel = Bound::new(
        m.py(),
        TeamChatChannel::py_new(
            m.py(),
            "blue",
            "blue_team_chat",
            "print \"{}\n\"\n",
            m.py().None().bind(m.py()),
            None,
        ),
    )?;
    BLUE_TEAM_CHAT_CHANNEL.store(Some(blue_team_chat_channel.unbind().into()));
    m.add(
        "BLUE_TEAM_CHAT_CHANNEL",
        BLUE_TEAM_CHAT_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    let free_chat_channel = Bound::new(
        m.py(),
        TeamChatChannel::py_new(
            m.py(),
            "free",
            "free_chat",
            "print \"{}\n\"\n",
            m.py().None().bind(m.py()),
            None,
        ),
    )?;
    FREE_CHAT_CHANNEL.store(Some(free_chat_channel.unbind().into()));
    m.add(
        "FREE_CHAT_CHANNEL",
        FREE_CHAT_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    let spec_chat_channel = Bound::new(
        m.py(),
        TeamChatChannel::py_new(
            m.py(),
            "spectator",
            "spectator_chat",
            "print \"{}\n\"\n",
            m.py().None().bind(m.py()),
            None,
        ),
    )?;
    SPECTATOR_CHAT_CHANNEL.store(Some(spec_chat_channel.unbind().into()));
    m.add(
        "SPECTATOR_CHAT_CHANNEL",
        SPECTATOR_CHAT_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    CONSOLE_CHANNEL.store(Some(
        Py::new(
            m.py(),
            ConsoleChannel::py_new(m.py(), m.py().None().bind(m.py()), None),
        )?
        .into(),
    ));
    m.add(
        "CONSOLE_CHANNEL",
        CONSOLE_CHANNEL
            .load()
            .as_ref()
            .map(|channel| channel.as_ref().bind(m.py())),
    )?;
    m.add_class::<Command>()?;
    decorators::register_decorators(m)?;
    m.add_class::<CommandInvoker>()?;
    COMMANDS.store(Some(Py::new(m.py(), CommandInvoker::py_new())?.into()));
    m.add(
        "COMMANDS",
        COMMANDS
            .load()
            .as_ref()
            .map(|commands| commands.as_ref().bind(m.py())),
    )?;

    Ok(())
}

fn register_events_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let regex_module = m.py().import(intern!(m.py(), "re"))?;
    m.add(
        intern!(m.py(), "_re_vote"),
        regex_module.call_method1(
            intern!(m.py(), "compile"),
            (r#"^(?P<cmd>[^ ]+)(?: "?(?P<args>.*?)"?)?$"#,),
        )?,
    )?;
    m.add_class::<EventDispatcher>()?;
    m.add_class::<ConsolePrintDispatcher>()?;
    m.add_class::<CommandDispatcher>()?;
    m.add_class::<ClientCommandDispatcher>()?;
    m.add_class::<ServerCommandDispatcher>()?;
    m.add_class::<FrameEventDispatcher>()?;
    m.add_class::<SetConfigstringDispatcher>()?;
    m.add_class::<ChatEventDispatcher>()?;
    m.add_class::<UnloadDispatcher>()?;
    m.add_class::<PlayerConnectDispatcher>()?;
    m.add_class::<PlayerLoadedDispatcher>()?;
    m.add_class::<PlayerDisconnectDispatcher>()?;
    m.add_class::<PlayerSpawnDispatcher>()?;
    m.add_class::<StatsDispatcher>()?;
    m.add_class::<VoteCalledDispatcher>()?;
    m.add_class::<VoteStartedDispatcher>()?;
    m.add_class::<VoteEndedDispatcher>()?;
    m.add_class::<VoteDispatcher>()?;
    m.add_class::<GameCountdownDispatcher>()?;
    m.add_class::<GameStartDispatcher>()?;
    m.add_class::<GameEndDispatcher>()?;
    m.add_class::<RoundCountdownDispatcher>()?;
    m.add_class::<DemoFinishedDispatcher>()?;
    m.add_class::<RoundStartDispatcher>()?;
    m.add_class::<RoundEndDispatcher>()?;
    m.add_class::<TeamSwitchDispatcher>()?;
    m.add_class::<TeamSwitchAttemptDispatcher>()?;
    m.add_class::<MapDispatcher>()?;
    m.add_class::<NewGameDispatcher>()?;
    m.add_class::<KillDispatcher>()?;
    m.add_class::<DeathDispatcher>()?;
    m.add_class::<UserinfoDispatcher>()?;
    m.add_class::<KamikazeUseDispatcher>()?;
    m.add_class::<KamikazeExplodeDispatcher>()?;
    m.add_class::<CvarChangedDispatcher>()?;
    m.add_class::<WeaponFiredDispatcher>()?;
    m.add_class::<ObjectiveDispatcher>()?;
    m.add_class::<MedalDispatcher>()?;
    m.add_class::<FlagStatusDispatcher>()?;
    m.add_class::<ItemPickupDispatcher>()?;
    m.add_class::<ItemTouchDispatcher>()?;
    m.add_class::<DamageDispatcher>()?;
    m.add_class::<EventDispatcherManager>()?;

    let event_dispatchers = Bound::new(m.py(), EventDispatcherManager::default())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ConsolePrintDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<CommandDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ClientCommandDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ServerCommandDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<FrameEventDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<SetConfigstringDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ChatEventDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<UnloadDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<PlayerConnectDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<PlayerLoadedDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<PlayerDisconnectDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<PlayerSpawnDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<KamikazeUseDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<KamikazeExplodeDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<StatsDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<VoteCalledDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<VoteStartedDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<VoteEndedDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<VoteDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<GameCountdownDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<GameStartDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<GameEndDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<RoundCountdownDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<DemoFinishedDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<RoundStartDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<RoundEndDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<TeamSwitchDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<TeamSwitchAttemptDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<MapDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<NewGameDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<KillDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<DeathDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<UserinfoDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<DamageDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ItemPickupDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ItemTouchDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<CvarChangedDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<WeaponFiredDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<ObjectiveDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<MedalDispatcher>())?;
    event_dispatchers.add_dispatcher(&m.py().get_type::<FlagStatusDispatcher>())?;
    EVENT_DISPATCHERS.store(Some(event_dispatchers.unbind().into()));
    m.add(
        "EVENT_DISPATCHERS",
        EVENT_DISPATCHERS
            .load()
            .as_ref()
            .map(|event_dispatchers| event_dispatchers.as_ref().bind(m.py())),
    )?;

    Ok(())
}

#[cfg(feature = "zmq-stats")]
fn register_zmq_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<StatsListener>()?;

    Ok(())
}

fn register_plugin_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.py()
        .get_type::<Plugin>()
        .setattr(intern!(m.py(), "database"), m.py().None())?;
    m.py()
        .get_type::<Plugin>()
        .setattr(intern!(m.py(), "_loaded_plugins"), PyDict::new(m.py()))?;
    m.add_class::<Plugin>()?;

    Ok(())
}

fn register_database_submodule(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let database_module = PyModule::new(m.py(), "database")?;

    database_module.add_class::<AbstractDatabase>()?;
    database_module.add_class::<Redis>()?;
    m.add_submodule(&database_module)?;

    m.py()
        .import(intern!(m.py(), "sys"))?
        .getattr(intern!(m.py(), "modules"))?
        .set_item(intern!(m.py(), "shinqlx.database"), database_module)?;

    Ok(())
}
