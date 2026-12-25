use alloc::borrow::Cow;
use core::borrow::BorrowMut;
use core::ffi::{CStr, VaList, c_char, c_int};
use core::hint::cold_path;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use log::{error, warn};
use tap::{Conv, TapFallible, TapOptional, TryConv};

#[cfg(feature = "demo-recording")]
use crate::engine::ClientThinkOriginal;
#[cfg(feature = "last-standing-fix")]
use crate::engine::LastStandingOriginal;
#[cfg(feature = "target-push-fix")]
use crate::engine::SoundOriginal;
use crate::engine::types::{
    MAX_CLIENTS, MAX_MSGLEN, MAX_STRING_CHARS, client_t, clientConnected_t, clientState_t, cvar_t,
    gentity_t, qboolean, trace_t, usercmd_t, vec3_t,
};
use crate::engine::{
    AddCommand, BuildScoreboard, CVar, ClientConnect, ClientEnterWorld, ClientSpawn, CmdArgc,
    CmdArgv, CmdTokenizeString, ExecuteClientCommand, FindCVar, FireWeaponOriginal, InitGame,
    MapCommand, RegisterDamage, RunFrame, SendServerCommand, SetCvarUndetected, SetModuleOffset,
    ShutdownGame, SpawnServer, StatsFlagStatusOriginal, StatsMedalOriginal, TouchItem,
};
use crate::fixes::reliable_guard::{RELIABLE_GUARD, Verdict};
use crate::fixes::scoreboard_trim::Scoreboard;
#[cfg(feature = "zmq-rcon-fix")]
use crate::fixes::zmq_rcon;
use crate::fixes::{reliable_guard, scoreboard_trim};
use crate::prelude::*;
use crate::python::events;
use crate::python::prelude::*;
use crate::{MAIN_ENGINE, composition};
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
use crate::{engine::GetCvarUndetected, fixes::sv_fps_patch};
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
use crate::{
    engine::{
        HandleSteamPacket,
        types::{msg_t, netadr_t},
    },
    fixes::query_rate_limiter,
};

fn message_from_buffer(buffer: &[u8]) -> Cow<'_, str> {
    CStr::from_bytes_until_nul(buffer)
        .map_or_else(|_| String::from_utf8_lossy(buffer), CStr::to_string_lossy)
}

/// The engine sets its crash handler while it starts, so the guard is put in front of it once the hooks run after that.
#[cfg(all(unix, not(test)))]
fn guard_against_hanging_crash(func: &str) {
    if let Err(err) = crate::fixes::crash_guard::install() {
        error!(target: "shinqlx", func = func; "Could not guard against a hanging crash: {err:?}");
    }
}

#[cfg(any(not(unix), test))]
fn guard_against_hanging_crash(_func: &str) {}

/// With the ZMQ rcon enabled the engine does not end on `SIGTERM` or `SIGINT`, so the frame asks it to quit.
#[cfg(all(unix, not(test)))]
fn terminate_requested() -> bool {
    crate::fixes::crash_guard::take_terminate_request()
}

#[cfg(any(not(unix), test))]
fn terminate_requested() -> bool {
    false
}

pub(crate) extern "C" fn shinqlx_cmd_addcommand(cmd: *const c_char, func: unsafe extern "C" fn()) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        if !main_engine.is_common_initialized() {
            initialize_static_or_exit(main_engine);
        }

        // SAFETY: the engine passes a valid, NUL-terminated C string.
        let command = unsafe { CStr::from_ptr(cmd) }.to_string_lossy();
        if !command.is_empty() {
            main_engine.add_command(&command, func);
        }
    });
}

pub(crate) extern "C" fn shinqlx_sys_setmoduleoffset(
    module_name: *mut c_char,
    offset: unsafe extern "C" fn(),
) {
    guard_against_hanging_crash("shinqlx_sys_setmoduleoffset");

    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        // SAFETY: the engine passes a valid, NUL-terminated C string.
        let converted_module_name = unsafe { CStr::from_ptr(module_name) }.to_string_lossy();

        // We should be getting qagame, but check just in case.
        if converted_module_name.as_ref() != "qagame" {
            cold_path();
            error!(target: "shinqlx", func = "shinqlx_sys_setmoduleoffset"; "Unknown module: {converted_module_name}");
        }

        main_engine.set_module_offset(&converted_module_name, offset);

        initialize_vm_or_exit(main_engine, offset as usize);
    });
}

/// Panics when the engine functions cannot be hooked, because the server must not run without them.
fn initialize_static_or_exit(main_engine: &QuakeLiveEngine) {
    if let Err(err) = main_engine.initialize_static() {
        cold_path();
        error!(target: "shinqlx", func = "shinqlx_cmd_addcommand"; "{err:?}");
        error!(target: "shinqlx", func = "shinqlx_cmd_addcommand"; "Static initialization failed. Exiting.");
        panic!("Static initialization failed. Exiting.");
    }
}

/// Panics when the game module cannot be hooked, because the server must not run without it.
fn initialize_vm_or_exit(main_engine: &QuakeLiveEngine, module_offset: usize) {
    if let Err(err) = main_engine.initialize_vm(module_offset) {
        cold_path();
        error!(target: "shinqlx", func = "shinqlx_sys_setmoduleoffset"; "{err:?}");
        error!(target: "shinqlx", func = "shinqlx_sys_setmoduleoffset"; "VM could not be initializied. Exiting.");
        panic!("VM could not be initializied. Exiting.");
    }
}

pub(crate) extern "C" fn shinqlx_g_initgame(level_time: c_int, random_seed: c_int, restart: c_int) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        guard_against_hanging_crash("shinqlx_g_initgame");

        #[cfg(all(target_os = "linux", not(test)))]
        main_engine.hook_stats_feed();

        main_engine.init_game(level_time, random_seed, restart);

        main_engine.set_tag();
        main_engine.initialize_cvars();
        crate::rust_plugins::load_libraries();

        #[cfg(all(target_os = "linux", feature = "race-hooks", not(test)))]
        crate::fixes::race_touch::replace_race_touches();

        if restart != 0 {
            #[cfg(all(feature = "demo-recording", not(test)))]
            crate::demo_capture::map_restarted();

            composition::game_events().new_game(true);
        }
    });
}

pub(crate) extern "C" fn shinqlx_g_shutdowngame(restart: c_int) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        main_engine.unhook_vm(restart != 0);
        main_engine.shutdown_game(restart);
    });

    #[cfg(all(feature = "demo-recording", not(test)))]
    if restart == 0 {
        crate::demo_capture::map_ended();
    }
}

pub(crate) extern "C" fn shinqlx_sv_executeclientcommand(
    client: *mut client_t,
    cmd: *const c_char,
    client_ok: qboolean,
) {
    // SAFETY: the engine passes a valid, NUL-terminated C string.
    let rust_cmd = unsafe { CStr::from_ptr(cmd) }.to_string_lossy();
    shinqlx_execute_client_command(Client::try_from(client).ok(), rust_cmd, client_ok);
}

pub(crate) fn shinqlx_execute_client_command<T, U>(client: Option<Client>, cmd: T, client_ok: U)
where
    T: AsRef<str>,
    U: Into<qboolean> + Into<bool> + Copy,
{
    if MAIN_ENGINE.load().is_none() {
        cold_path();
        return;
    }
    if cmd.as_ref().is_empty() {
        return;
    }
    let client_ok_flag: bool = client_ok.into();
    let dispatching_client_id = client
        .as_ref()
        .filter(|safe_client| client_ok_flag && safe_client.has_gentity())
        .map(|safe_client| safe_client.get_client_id());
    let passed_on_cmd_str: Cow<'_, str> = match dispatching_client_id {
        Some(client_id) => {
            let Some(dispatcher_result) =
                composition::game_events().client_command(client_id, cmd.as_ref())
            else {
                return;
            };
            dispatcher_result
        }
        None => Cow::Borrowed(cmd.as_ref()),
    };

    if !passed_on_cmd_str.is_empty() {
        MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
            main_engine.execute_client_command(
                client,
                passed_on_cmd_str.as_ref(),
                client_ok.conv::<qboolean>(),
            )
        });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ShiNQlx_SV_SendServerCommand(
    client: *mut client_t,
    fmt: *const c_char,
    fmt_args: ...
) {
    unsafe extern "C" {
        fn vsnprintf(s: *mut c_char, n: usize, format: *const c_char, arg: VaList) -> c_int;
    }

    let mut buffer: [u8; MAX_MSGLEN as usize] = [0; MAX_MSGLEN as usize];
    // SAFETY: the buffer is writable for its length, the format and arguments come from the engine's variadic call.
    let result = unsafe {
        vsnprintf(
            buffer.as_mut_ptr() as *mut c_char,
            buffer.len(),
            fmt,
            fmt_args,
        )
    };
    if result < 0 {
        cold_path();
        warn!(target: "shinqlx", func = "vsnprintf"; "some formatting problem occurred");
    }

    let cmd = message_from_buffer(&buffer);
    if client.is_null() {
        shinqlx_send_server_command(None, cmd);
    } else {
        if let Ok(safe_client) = client.try_conv::<Client>() {
            shinqlx_send_server_command(Some(safe_client), cmd);
        }
    }
}

pub(crate) fn shinqlx_send_server_command<T>(client: Option<Client>, cmd: T)
where
    T: AsRef<str>,
{
    if MAIN_ENGINE.load().is_none() {
        cold_path();
        return;
    }

    if cmd.as_ref().is_empty() {
        return;
    }
    let mut passed_on_cmd_str = Cow::Borrowed(cmd.as_ref());

    match client.as_ref() {
        Some(safe_client) if safe_client.has_gentity() => {
            let client_id = safe_client.get_client_id();
            let Some(res) =
                composition::game_events().server_command(Some(client_id), cmd.as_ref())
            else {
                return;
            };
            passed_on_cmd_str = res;

            #[cfg(feature = "demo-recording")]
            crate::demo_capture::server_command(Some(client_id), &passed_on_cmd_str);

            if !passed_on_cmd_str.is_empty()
                && RELIABLE_GUARD.submit(
                    client_id,
                    &passed_on_cmd_str,
                    safe_client.get_reliable_backlog(),
                    reliable_guard::current_settings(),
                ) == Verdict::Held
            {
                return;
            }
        }
        None => {
            let Some(res) = composition::game_events().server_command(None, cmd.as_ref()) else {
                return;
            };
            passed_on_cmd_str = res;

            #[cfg(feature = "demo-recording")]
            crate::demo_capture::server_command(None, &passed_on_cmd_str);
        }
        // While the map restarts, the clients are sent commands before they have an entity again.
        #[cfg(feature = "demo-recording")]
        Some(safe_client) => crate::demo_capture::server_command(
            Some(safe_client.get_client_id()),
            &passed_on_cmd_str,
        ),
        #[cfg(not(feature = "demo-recording"))]
        Some(_) => (),
    }

    if !passed_on_cmd_str.is_empty() {
        MAIN_ENGINE
            .load()
            .as_ref()
            .tap_some(|main_engine| main_engine.send_server_command(client, &passed_on_cmd_str));
    }
}

pub(crate) extern "C" fn shinqlx_sv_cliententerworld(client: *mut client_t, cmd: *mut usercmd_t) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        client
            .try_conv::<Client>()
            .ok()
            .tap_some_mut(|safe_client| {
                let state = safe_client.get_state();

                main_engine.client_enter_world(safe_client.borrow_mut(), cmd);

                // gentity is NULL if map changed.
                // state is CS_PRIMED only if it's the first time they connect to the server,
                // otherwise the dispatcher would also go off when a game starts and such.
                if safe_client.has_gentity() && state == clientState_t::CS_PRIMED {
                    composition::game_events().client_loaded(safe_client.get_client_id());
                }
            });
    });
}

pub(crate) extern "C" fn shinqlx_sv_setconfigstring(index: c_int, value: *const c_char) {
    let safe_value = if !value.is_null() {
        // SAFETY: the engine passes a valid, NUL-terminated C string.
        unsafe { CStr::from_ptr(value) }.to_string_lossy()
    } else {
        "".into()
    };

    let Ok(ql_index) = u32::try_from(index) else {
        cold_path();
        return;
    };

    shinqlx_set_configstring(ql_index, &safe_value);
}

pub(crate) fn shinqlx_set_configstring<T>(index: T, value: &str)
where
    T: TryInto<c_int> + Into<u32> + Copy,
{
    match index.try_conv::<c_int>() {
        // Indices 16 and 66X are spammed a ton every frame for some reason,
        // so we add some exceptions for those. I don't think we should have any
        // use for those particular ones anyway. If we don't do this, we get
        // like a 25% increase in CPU usage on an empty server.
        Ok(c_index) if c_index == 16 || (662..670).contains(&c_index) => {
            store_configstring(c_index, value);
        }
        Ok(c_index) => {
            composition::game_events()
                .set_configstring(index.conv::<u32>(), value)
                .tap_some(|res| store_configstring(c_index, res));
        }
        _ => (),
    }
}

fn store_configstring(index: c_int, value: &str) {
    let Ok(configstring_index) = u16::try_from(index) else {
        cold_path();
        return;
    };

    let _ = composition::configstrings().set(configstring_index, value);

    #[cfg(all(feature = "demo-recording", not(test)))]
    crate::demo_capture::configstring(index, value);
}

#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
/// Hook of the engine function that hands connectionless packets to the Steam game server API.
///
/// Steam answers server queries with packets larger than the request, which makes the server a
/// reflector for spoofed sources. Requests above the rate limit are reported as handled without
/// ever reaching Steam. Rules queries, which have the largest answers, additionally have limits of
/// their own and are dropped altogether while `qlx_steamQueryDropRules` is set.
pub(crate) extern "C" fn shinqlx_sv_handlesteampacket(
    from: *const netadr_t,
    msg: *const msg_t,
) -> c_int {
    MAIN_ENGINE.load().as_ref().map_or(0, |main_engine| {
        // SAFETY: a non-null pointer from the engine points to a valid structure, null yields None.
        if query_rate_limiter::rejects_steam_packet(&**main_engine, unsafe { from.as_ref() }, msg) {
            1
        } else {
            c_int::from(main_engine.handle_steam_packet(from, msg))
        }
    })
}

pub(crate) extern "C" fn shinqlx_sv_dropclient(client: *mut client_t, reason: *const c_char) {
    if let Ok(mut safe_client) = Client::try_from(client) {
        shinqlx_drop_client(
            &mut safe_client,
            // SAFETY: the engine passes a valid, NUL-terminated C string.
            unsafe { CStr::from_ptr(reason) }.to_string_lossy(),
        );
    }
}

pub(crate) fn shinqlx_drop_client<T>(client: &mut Client, reason: T)
where
    T: AsRef<str>,
{
    composition::game_events().client_disconnect(client.get_client_id(), reason.as_ref());

    #[cfg(all(feature = "demo-recording", not(test)))]
    crate::demo_capture::client_dropped(client.get_client_id());

    client.disconnect(reason.as_ref());
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ShiNQlx_Com_Printf(fmt: *const c_char, fmt_args: ...) {
    unsafe extern "C" {
        fn vsnprintf(s: *mut c_char, n: usize, format: *const c_char, arg: VaList) -> c_int;
    }

    let mut buffer: [u8; MAX_MSGLEN as usize] = [0; MAX_MSGLEN as usize];
    // SAFETY: the buffer is writable for its length, the format and arguments come from the engine's variadic call.
    let result = unsafe {
        vsnprintf(
            buffer.as_mut_ptr() as *mut c_char,
            buffer.len(),
            fmt,
            fmt_args,
        )
    };
    if result < 0 {
        cold_path();
        warn!(target: "shinqlx", func = "vsnprintf"; "some formatting problem occurred");
    }

    let rust_msg = message_from_buffer(&buffer);
    if !rust_msg.is_empty() {
        shinqlx_com_printf(rust_msg);
    }
}

pub(crate) fn shinqlx_com_printf<T>(msg: T)
where
    T: AsRef<str>,
{
    #[cfg(feature = "zmq-rcon-fix")]
    if zmq_rcon::is_disconnect_notice(msg.as_ref()) {
        return;
    }

    if composition::game_events()
        .console_print(msg.as_ref())
        .is_some()
    {
        let _ = composition::console().print(msg.as_ref());
    }
}

pub(crate) extern "C" fn shinqlx_sv_spawnserver(server: *mut c_char, kill_bots: qboolean) {
    // SAFETY: the engine passes a valid, NUL-terminated C string.
    let server_str = unsafe { CStr::from_ptr(server) }.to_string_lossy();
    if server_str.is_empty() {
        return;
    }

    guard_against_hanging_crash("shinqlx_sv_spawnserver");

    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        main_engine.spawn_server(server_str.as_ref(), kill_bots.conv::<bool>());

        #[cfg(all(feature = "demo-recording", not(test)))]
        crate::demo_capture::map_loaded();

        #[cfg(feature = "zmq-rcon-fix")]
        zmq_rcon::apply_send_timeout(&**main_engine);

        composition::game_events().new_game(false);
    });
}

fn command_line(arguments: &[String]) -> String {
    arguments
        .iter()
        .map(|argument| {
            // Unquoted, the engine takes `//` and `/*` for the start of a comment.
            if argument.is_empty()
                || argument.contains(char::is_whitespace)
                || argument.contains("//")
                || argument.contains("/*")
            {
                format!("\"{argument}\"")
            } else {
                argument.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lets the plugins veto `map` and `devmap` before the engine looks for the map, so they can mount
/// the workshop item of the map first.
pub(crate) extern "C" fn shinqlx_sv_map_f() {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        let arguments = (0..main_engine.cmd_argc())
            .map(|index| main_engine.cmd_argv(index).unwrap_or_default())
            .collect::<Vec<_>>();
        let argument = |index: usize| arguments.get(index).filter(|argument| !argument.is_empty());

        let Some(mapname) = argument(1) else {
            main_engine.map_command();
            return;
        };

        if !composition::game_events().map_change_attempt(mapname, argument(2).map(String::as_str))
        {
            return;
        }

        if let Some(items) = items_missing_for(mapname) {
            refuse_map_without_items(mapname, &items);
            return;
        }

        // The handlers may run commands of their own, which replace the tokens of this one.
        main_engine.cmd_tokenizestring(command_line(&arguments).as_str());
        main_engine.map_command();
    });
}

/// The workshop items that are not mounted but that the engine needs to find the map, which would end the server
/// otherwise. `None` if the engine finds the map, or if the catalog or the table of mounted items is not there to judge.
fn items_missing_for(mapname: &str) -> Option<Vec<u64>> {
    let mounts = composition::workshop_mounts();
    if !mounts.available() {
        return None;
    }
    crate::maps::store::current()?.items_missing_for(mapname, &mounts.mounted())
}

fn refuse_map_without_items(mapname: &str, items: &[u64]) {
    let items = items
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let message = format!(
        "The map {mapname} is not available, its workshop item {items} is not mounted. The map is not changed."
    );
    log::warn!(target: "shinqlx", "{message}");
    let _ = composition::console().print(&format!("{message}\n"));
}

pub(crate) extern "C" fn shinqlx_g_runframe(time: c_int) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        if terminate_requested() {
            log::info!(target: "shinqlx", "Received a termination signal, quitting the server.");
            let _ = composition::console().execute("quit");
        }

        #[cfg(all(target_os = "linux", not(test)))]
        // SAFETY: the frame hook runs on the main thread, where the engine file system is set up.
        unsafe {
            crate::engine::qzeroded::fs::refresh_if_requested();
        }

        report_objectives(main_engine);
        refresh_guard_settings();
        reliable_guard::release_held_commands(main_engine);
        report_deaths();
        composition::game_events().stats_feed();

        if crate::maps::store::take_publication() {
            composition::game_events().catalog_ready();
        }

        composition::game_events().frame();

        main_engine.run_frame(time);

        #[cfg(all(feature = "demo-recording", not(test)))]
        crate::demo_capture::frame(main_engine, time);
    });
}

/// The frames between two reads of the cvars of the reliable guard and the scoreboard trim.
const GUARD_REFRESH_FRAMES: u32 = 40;
static GUARD_FRAMES: AtomicU32 = AtomicU32::new(1);

fn refresh_guard_settings() {
    if !GUARD_FRAMES
        .fetch_add(1, Ordering::Relaxed)
        .is_multiple_of(GUARD_REFRESH_FRAMES)
    {
        return;
    }

    scoreboard_trim::refresh_settings();
    reliable_guard::refresh_settings();
}

const OBJECTIVE_KINDS: [&str; 6] = [
    "capture",
    "return",
    "assist",
    "base_defense",
    "carrier_defense",
    "frag_carrier",
];

static OBJECTIVE_COUNTERS: [[AtomicI32; 6]; MAX_CLIENTS as usize] =
    [const { [const { AtomicI32::new(0) }; 6] }; MAX_CLIENTS as usize];
static OBJECTIVES_TRACKED: AtomicBool = AtomicBool::new(false);

/// The kinds whose counter grew, with the new value of the counter.
fn grown_objectives(before: [i32; 6], now: [i32; 6]) -> impl Iterator<Item = (&'static str, i32)> {
    OBJECTIVE_KINDS
        .into_iter()
        .zip(before.into_iter().zip(now))
        .filter(|(_, (before, now))| now > before)
        .map(|(kind, (_, now))| (kind, now))
}

#[cfg(test)]
fn reset_objective_tracking() {
    OBJECTIVES_TRACKED.store(false, Ordering::Release);
    OBJECTIVE_COUNTERS
        .iter()
        .flatten()
        .for_each(|slot| slot.store(0, Ordering::Relaxed));
}

/// Tells the subscribers about the deaths that the game module queued in its stats, before the
/// stats go to the Python plugins and leave the queue.
fn report_deaths() {
    let game_events = composition::game_events();
    crate::engine::qagame::stats_feed::pending_deaths()
        .iter()
        .filter_map(|message| crate::domain::player_death::PlayerDeath::from_message(message))
        .for_each(|death| game_events.player_death(&death));
}

/// Compares the objective counters of the players with those of the last frame, as long as
/// somebody listens to the event `objective`.
#[cfg_attr(
    test,
    allow(
        clippy::unnecessary_fallible_conversions,
        reason = "the mocked entity converts infallibly"
    )
)]
fn report_objectives(main_engine: &QuakeLiveEngine) {
    if !events::event_listened_to(EventName::Objective) {
        OBJECTIVES_TRACKED.store(false, Ordering::Release);
        return;
    }

    let was_tracked = OBJECTIVES_TRACKED.swap(true, Ordering::AcqRel);
    for client_id in 0..main_engine.get_max_clients().min(MAX_CLIENTS as i32) {
        let now = GameEntity::try_from(client_id)
            .ok()
            .and_then(|game_entity| game_entity.get_game_client().ok())
            .filter(|game_client| {
                game_client.get_connection_state() == clientConnected_t::CON_CONNECTED
            })
            .map(|game_client| game_client.get_objective_counters())
            .unwrap_or_default();
        let known = &OBJECTIVE_COUNTERS[client_id as usize];
        let before: [i32; 6] = core::array::from_fn(|i| known[i].load(Ordering::Relaxed));
        known
            .iter()
            .zip(now)
            .for_each(|(slot, value)| slot.store(value, Ordering::Relaxed));

        if was_tracked {
            grown_objectives(before, now).for_each(|(kind, count)| {
                composition::game_events().objective(client_id, kind, count)
            });
        }
    }
}

static CLIENT_CONNECT_BUFFER: [parking_lot::RwLock<
    arrayvec::ArrayVec<c_char, { MAX_STRING_CHARS as usize }>,
>; MAX_CLIENTS as usize] =
    [const { parking_lot::RwLock::new(arrayvec::ArrayVec::new_const()) }; MAX_CLIENTS as usize];

fn to_return_string(client_id: i32, input: &str) -> *const c_char {
    CLIENT_CONNECT_BUFFER[client_id as usize]
        .try_write()
        .tap_some_mut(|buffer_write_guard| {
            **buffer_write_guard = input
                .as_bytes()
                .iter()
                .map(|&char| char as c_char)
                .collect();
            buffer_write_guard.push(0);
        });
    CLIENT_CONNECT_BUFFER[client_id as usize].read().as_ptr()
}

pub(crate) extern "C" fn shinqlx_client_connect(
    client_num: c_int,
    first_time: qboolean,
    is_bot: qboolean,
) -> *const c_char {
    if first_time.conv::<bool>()
        && let Some(res) =
            composition::game_events().client_connect(client_num, is_bot.conv::<bool>())
        && !is_bot.conv::<bool>()
    {
        return to_return_string(client_num, &res);
    }

    MAIN_ENGINE
        .load()
        .as_ref()
        .map_or(ptr::null_mut(), |main_engine| {
            main_engine.client_connect(client_num, first_time.conv::<bool>(), is_bot.conv::<bool>())
        })
}

pub(crate) extern "C" fn shinqlx_clientspawn(ent: *mut gentity_t) {
    let _ = GameEntity::try_from(ent).tap_ok_mut(|game_entity| {
        shinqlx_client_spawn(game_entity);
    });
}

/// The cvar that switches the unlink before a spawn off with `0`.
const SPAWN_UNLINK_CVAR: &str = "qlx_spawnUnlink";

/// Takes a player out of the world before the game module spawns them again, as Quake 3 did.
///
/// `ClientSpawn` of Quake Live moves the player to the spawn point and calls `G_KillBox`, which does not skip
/// the player, before it links them again. A player who is respawned while still in the world can telefrag
/// themselves, and in Freeze Tag that thaws them at once and spawns them again within the same spawn. When the
/// spawn point picker keeps returning the same point, this repeats until `G_Spawn` runs out of entities and the
/// server shuts down.
fn unlink_before_spawn(player: &mut GameEntity) {
    let enabled = composition::cvars()
        .get_integer(SPAWN_UNLINK_CVAR)
        .ok()
        .flatten()
        .is_none_or(|value| value != 0);
    if enabled && player.is_linked() {
        player.unlink();
    }
}

pub(crate) fn shinqlx_client_spawn(game_entity: &mut GameEntity) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        unlink_before_spawn(game_entity);
        main_engine.client_spawn(game_entity.borrow_mut());

        // Since we won't ever stop the real function from being called,
        // we trigger the event after calling the real one. This will allow
        // us to set weapons and such without it getting overriden later.
        composition::game_events().client_spawn(game_entity.get_entity_id());
    });
}

/// Runs the scoreboard function `Scoreboard::ALL[SCOREBOARD]` of the game, again with fewer players if the result is
/// too long. `NULL` lets the game send its short scoreboard instead.
pub(crate) extern "C" fn shinqlx_scoreboard<const SCOREBOARD: usize>(
    ent: *mut gentity_t,
) -> *const c_char {
    MAIN_ENGINE
        .load()
        .as_ref()
        .map_or(ptr::null(), |main_engine| {
            let build = || main_engine.build_scoreboard(Scoreboard::ALL[SCOREBOARD], ent);
            let Ok(mut level) = CurrentLevel::try_get() else {
                cold_path();
                return build();
            };
            let Ok(own) = GameEntity::try_from(ent).map(|player| player.get_entity_id()) else {
                cold_path();
                return build();
            };
            scoreboard_trim::fitted(
                &mut level,
                own,
                scoreboard_trim::current_settings(),
                build,
                |&scoreboard| fits_into_a_command(scoreboard),
            )
            .unwrap_or(ptr::null())
        })
}

fn fits_into_a_command(scoreboard: *const c_char) -> bool {
    !scoreboard.is_null()
        // SAFETY: the game returns a NUL-terminated string.
        && unsafe { CStr::from_ptr(scoreboard) }.count_bytes() <= scoreboard_trim::LONGEST_COMMAND
}

pub(crate) extern "C" fn shinqlx_g_startkamikaze(ent: *mut gentity_t) {
    let Some(mut game_entity): Option<GameEntity> = GameEntity::try_from(ent).ok() else {
        cold_path();
        return;
    };

    let client_id = match game_entity.get_game_client() {
        Ok(game_client) => game_client.get_client_num(),
        _ => match game_entity.get_activator() {
            Ok(activator) => activator.get_owner_num(),
            _ => -1,
        },
    };

    let _ = game_entity.get_game_client().tap_ok_mut(|game_client| {
        game_client.remove_kamikaze_flag();
        composition::game_events().kamikaze_use(client_id);
    });
    game_entity.start_kamikaze();

    if client_id == -1 {
        return;
    }

    composition::game_events().kamikaze_explode(client_id, game_entity.get_game_client().is_ok())
}

/// Whether the player hit by the `G_Damage` that is running had no health left before the hit.
#[cfg(feature = "last-standing-fix")]
static TARGET_WAS_DEAD: AtomicBool = AtomicBool::new(false);

/// A frozen player in Freeze Tag has no health, but takes damage while they have armor left.
#[cfg(feature = "last-standing-fix")]
fn was_dead_before_the_hit(target: *mut gentity_t) -> bool {
    // SAFETY: the game module hands `G_Damage` a pointer to an entity of its table, or null.
    unsafe { target.as_ref() }.is_some_and(|entity| !entity.client.is_null() && entity.health <= 0)
}

pub(crate) extern "C" fn shinqlx_g_damage(
    target: *mut gentity_t,
    inflictor: *mut gentity_t,
    attacker: *mut gentity_t, // entity that caused the inflictor to damage target
    dir: *mut vec3_t,         // direction of the attack for knockback
    pos: *mut vec3_t,         // point at which the damage is inflicted, used for headshots
    damage: c_int,
    dflags: c_int, // DAMAGE_* flags controlling how T_Damage works
    means_of_death: c_int,
) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        #[cfg(all(feature = "demo-recording", not(test)))]
        let recorded = crate::demo_capture::damage_begins(target);

        // A hit can cause another one, for example a telefrag, so the outer hit's state is put back.
        #[cfg(feature = "last-standing-fix")]
        let outer = TARGET_WAS_DEAD.swap(was_dead_before_the_hit(target), Ordering::Relaxed);
        main_engine.register_damage(
            target,
            inflictor,
            attacker,
            dir,
            pos,
            damage,
            dflags,
            means_of_death,
        );
        #[cfg(feature = "last-standing-fix")]
        TARGET_WAS_DEAD.store(outer, Ordering::Relaxed);

        #[cfg(all(feature = "demo-recording", not(test)))]
        if let Some(pending) = recorded {
            crate::demo_capture::damage_done(pending, attacker, damage, dflags, means_of_death);
        }

        let _ = GameEntity::try_from(target).tap_ok(|target_entity| match attacker.is_null() {
            true => {
                composition::game_events().damage(
                    target_entity.get_entity_id(),
                    None,
                    damage,
                    dflags,
                    means_of_death,
                );
            }
            false => match GameEntity::try_from(attacker) {
                Err(_) => {
                    composition::game_events().damage(
                        target_entity.get_entity_id(),
                        None,
                        damage,
                        dflags,
                        means_of_death,
                    );
                }
                Ok(attacker_entity) => {
                    composition::game_events().damage(
                        target_entity.get_entity_id(),
                        Some(attacker_entity.get_entity_id()),
                        damage,
                        dflags,
                        means_of_death,
                    );
                }
            },
        });
    });
}

/// Keeps the "last standing" check of Freeze Tag from running for a hit on a player who was dead already.
///
/// `G_Damage` runs the check after every hit on a player without health, not only after the hit that froze them.
/// A frozen player with armor left keeps taking hits, and every one of them played the sound for the whole team
/// again. Only the hit that takes the health runs the check now.
#[cfg(feature = "last-standing-fix")]
pub(crate) extern "C" fn shinqlx_ft_last_standing(team: c_int) {
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        if TARGET_WAS_DEAD.load(Ordering::Relaxed) {
            log::debug!(target: "shinqlx", func = "ft_last_standing"; "skipped the last standing check for team {team}: the hit was on a player without health");
            return;
        }

        main_engine.ft_last_standing(team);
    });
}

/// Reports every shot of a player to the `weapon_fired` event before the game fires the weapon.
pub(crate) extern "C" fn shinqlx_fire_weapon(ent: *mut gentity_t) {
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        let _ = GameEntity::try_from(ent)
            .and_then(|game_entity| game_entity.get_game_client())
            .tap_ok(|game_client| {
                composition::game_events().weapon_fired(
                    game_client.get_client_num(),
                    game_client.get_weapon() as i32,
                );
            });

        #[cfg(all(feature = "demo-recording", not(test)))]
        crate::demo_capture::weapon_fired(ent);

        main_engine.fire_weapon(ent);
    });
}

/// Records the command of a client once the game has run it.
#[cfg(feature = "demo-recording")]
pub(crate) extern "C" fn shinqlx_g_clientthink(client_num: c_int) {
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        main_engine.client_think(client_num);

        #[cfg(not(test))]
        crate::demo_capture::client_thought(client_num);
    });
}

#[cfg(all(test, feature = "demo-recording"))]
mod client_think_hook_tests {
    use mockall::predicate;

    use super::shinqlx_g_clientthink;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn client_think_with_no_main_engine() {
        shinqlx_g_clientthink(3);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn client_think_is_forwarded() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_client_think()
                    .with(predicate::eq(3))
                    .times(1);
            })
            .run(|| shinqlx_g_clientthink(3));
    }
}

/// Reports every medal the game module awards to the `medal` event, before the game module builds its stats event.
pub(crate) extern "C" fn shinqlx_stats_medal(
    ent: *mut gentity_t,
    medal: *const c_char,
    total: c_int,
) {
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        if !medal.is_null() {
            let _ = GameEntity::try_from(ent)
                .and_then(|game_entity| game_entity.get_game_client())
                .tap_ok(|game_client| {
                    // SAFETY: the game module passes a valid, NUL-terminated C string.
                    let medal_name = unsafe { CStr::from_ptr(medal) }.to_string_lossy();
                    composition::game_events().medal(
                        game_client.get_client_num(),
                        &medal_name,
                        total,
                    );
                });
        }

        main_engine.stats_medal(ent, medal, total);
    });
}

/// Reports every change of a flag to the `flag_status` event, before the game module builds its stats event.
pub(crate) extern "C" fn shinqlx_stats_flag_status(
    team: c_int,
    status: c_int,
    carrier: *mut gentity_t,
) {
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        let carrier_id = GameEntity::try_from(carrier)
            .and_then(|game_entity| game_entity.get_game_client())
            .map(|game_client| game_client.get_client_num())
            .ok();
        composition::game_events().flag_status(team, status, carrier_id);

        main_engine.stats_flag_status(team, status, carrier);
    });
}

/// Drops sounds without a sound index, on which clients try to load a sound with an empty name.
///
/// The game module sends one for every `target_push` without the `BOUNCEPAD` spawnflag.
#[cfg(feature = "target-push-fix")]
pub(crate) extern "C" fn shinqlx_g_sound(ent: *mut gentity_t, channel: c_int, sound_index: c_int) {
    if sound_index == 0 {
        cold_path();
        return;
    }
    MAIN_ENGINE.load().as_ref().tap_some(|main_engine| {
        main_engine.g_sound(ent, channel, sound_index);
    });
}

thread_local! {
    static REPORTING_CVAR_CHANGE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Passes every `Cvar_Set2` on to the engine and reports the cvars whose value changed to the `cvar_changed` event.
///
/// Changes that handlers of the event cause themselves are not reported again.
pub(crate) extern "C" fn shinqlx_cvar_set2(
    name: *const c_char,
    value: *const c_char,
    force: qboolean,
) -> *mut cvar_t {
    MAIN_ENGINE
        .load()
        .as_ref()
        .map_or(ptr::null_mut(), |main_engine| {
            #[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
            let value = match allowed_value(main_engine, name, value) {
                Ok(allowed) => allowed,
                Err(unchanged) => return unchanged,
            };

            let old = (!name.is_null())
                .then(|| {
                    // SAFETY: the engine passes a valid, NUL-terminated C string.
                    unsafe { CStr::from_ptr(name) }
                        .to_string_lossy()
                        .into_owned()
                })
                .and_then(|cvar_name| {
                    main_engine
                        .find_cvar(&cvar_name)
                        .map(|cvar| (cvar_name, cvar.get_string()))
                });

            let result = main_engine.set_cvar_undetected(name, value, force);

            old.zip(CVar::try_from(result).ok())
                .filter(|((_, old_value), cvar)| *old_value != cvar.get_string())
                .filter(|_| !REPORTING_CVAR_CHANGE.replace(true))
                .tap_some(|((cvar_name, old_value), cvar)| {
                    composition::game_events().cvar_changed(
                        cvar_name,
                        old_value,
                        &cvar.get_string(),
                    );
                    REPORTING_CVAR_CHANGE.set(false);
                });

            result
        })
}

/// The value `Cvar_Set2` may pass on. A rejected value leaves an existing cvar as it is, which is
/// returned as the error; a cvar that does not exist yet starts with the default instead.
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
fn allowed_value(
    main_engine: &QuakeLiveEngine,
    name: *const c_char,
    value: *const c_char,
) -> Result<*const c_char, *mut cvar_t> {
    let rejection = (!name.is_null() && !value.is_null())
        .then(|| {
            // SAFETY: the engine passes valid, NUL-terminated C strings.
            unsafe { (CStr::from_ptr(name), CStr::from_ptr(value)) }
        })
        .and_then(|(name, value)| sv_fps_patch::rejection(name, value));
    let Some(message) = rejection else {
        return Ok(value);
    };

    let _ = composition::console().print(&message);
    main_engine
        .find_cvar("sv_fps")
        .map_or(Ok(sv_fps_patch::DEFAULT_SV_FPS.as_ptr()), |cvar| {
            Err(cvar.as_ptr())
        })
}

/// Passes every `Cvar_Get` on to the engine, with `sv_fps` latched and 125 as its default instead
/// of read-only and 40.
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
pub(crate) extern "C" fn shinqlx_cvar_get(
    name: *const c_char,
    value: *const c_char,
    flags: c_int,
) -> *mut cvar_t {
    let replacement = (!name.is_null() && !value.is_null())
        .then(|| {
            // SAFETY: the engine passes valid, NUL-terminated C strings.
            unsafe { (CStr::from_ptr(name), CStr::from_ptr(value)) }
        })
        .and_then(|(name, value)| sv_fps_patch::replaced_registration(name, value, flags));

    MAIN_ENGINE
        .load()
        .as_ref()
        .map_or(ptr::null_mut(), |main_engine| {
            let Some((default, flags)) = replacement else {
                return main_engine.get_cvar_undetected(name, value, flags);
            };
            let result = main_engine.get_cvar_undetected(name, default.as_ptr(), flags);
            if let Some(rate) = CVar::try_from(result)
                .ok()
                .and_then(|cvar| sv_fps_patch::effective_rate(&cvar.get_string()))
            {
                log::info!(target: "shinqlx", "{rate}");
            }
            result
        })
}

/// The game calls this for every frame in which a player overlaps an item, also when the player
/// cannot pick the item up. A handler of `item_touch` that stops the event keeps the touch from
/// reaching the game module. When the touch takes the item away, `item_pickup` goes off afterwards.
pub(crate) extern "C" fn shinqlx_touch_item(
    item: *mut gentity_t,
    toucher: *mut gentity_t,
    trace: *mut trace_t,
) {
    MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
        let player_and_item = GameEntity::try_from(toucher)
            .ok()
            .filter(|toucher_entity| toucher_entity.get_game_client().is_ok())
            .zip(GameEntity::try_from(item).ok());

        let touch_allowed = player_and_item
            .as_ref()
            .is_none_or(|(toucher_entity, item_entity)| {
                composition::game_events().item_touch(
                    toucher_entity.get_entity_id(),
                    item_entity.get_entity_id(),
                    &item_entity.get_classname(),
                )
            });
        if !touch_allowed {
            return;
        }

        let could_be_picked_up = player_and_item
            .as_ref()
            .is_some_and(|(_, item_entity)| item_entity.is_available_item());

        main_engine.touch_item(item, toucher, trace);

        if could_be_picked_up {
            player_and_item
                .filter(|(_, item_entity)| !item_entity.is_available_item())
                .tap_some(|(toucher_entity, item_entity)| {
                    composition::game_events().item_pickup(
                        toucher_entity.get_entity_id(),
                        item_entity.get_entity_id(),
                        &item_entity.get_classname(),
                    );
                });
        }
    });
}

#[cfg(test)]
mod fire_weapon_hook_tests {
    use core::borrow::BorrowMut;
    use core::ptr;

    use rstest::rstest;

    use super::shinqlx_fire_weapon;
    use crate::engine::types::{GEntityBuilder, gentity_t, weapon_t};
    use crate::prelude::*;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn fire_weapon_with_no_main_engine() {
        shinqlx_fire_weapon(ptr::null_mut());
    }

    #[rstest]
    #[serial]
    fn fire_weapon_of_a_player_is_reported_and_forwarded() {
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity.expect_get_game_client().returning(|| {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client.expect_get_client_num().return_const(7);
                mock_game_client
                    .expect_get_weapon()
                    .return_const(weapon_t::WP_ROCKET_LAUNCHER);
                Ok(mock_game_client)
            });
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let ent_ptr = ent.borrow_mut() as *mut gentity_t;
        let ent_address = ent_ptr as usize;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_fire_weapon()
                    .withf(move |&fired| fired as usize == ent_address)
                    .times(1);
            })
            .run(|| shinqlx_fire_weapon(ent_ptr));

        assert_eq!(
            events.events(),
            [GameEvent::WeaponFired {
                client_id: 7,
                weapon: 5
            }]
        );
    }

    #[rstest]
    #[serial]
    fn fire_weapon_of_something_that_is_no_player_is_only_forwarded() {
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let ent_ptr = ent.borrow_mut() as *mut gentity_t;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_fire_weapon().times(1);
            })
            .run(|| shinqlx_fire_weapon(ent_ptr));

        assert_eq!(events.events(), []);
    }
}

#[cfg(all(test, feature = "last-standing-fix"))]
mod last_standing_hook_tests {
    use core::borrow::BorrowMut;
    use core::ptr;
    use core::sync::atomic::Ordering;

    use rstest::rstest;

    use super::{TARGET_WAS_DEAD, shinqlx_ft_last_standing, was_dead_before_the_hit};
    use crate::engine::types::{GClientBuilder, GEntityBuilder, gentity_t};
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn last_standing_with_no_main_engine() {
        shinqlx_ft_last_standing(1);
    }

    #[rstest]
    #[case::hit_that_takes_the_health(false, 1)]
    #[case::hit_on_a_body(true, 0)]
    #[serial]
    fn last_standing_check_of_the_game_runs_only_for_the_hit_that_takes_the_health(
        #[case] target_was_dead: bool,
        #[case] checks: usize,
    ) {
        TARGET_WAS_DEAD.store(target_was_dead, Ordering::Relaxed);

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_ft_last_standing()
                    .withf(|&team| team == 2)
                    .times(checks);
            })
            .run(|| shinqlx_ft_last_standing(2));

        TARGET_WAS_DEAD.store(false, Ordering::Relaxed);
    }

    #[rstest]
    #[case::frozen_player(true, 0, true)]
    #[case::player_below_zero(true, -40, true)]
    #[case::player_with_health(true, 25, false)]
    #[case::dead_entity_that_is_no_player(false, 0, false)]
    fn only_a_player_without_health_was_dead_before_the_hit(
        #[case] is_player: bool,
        #[case] health: i32,
        #[case] expected: bool,
    ) {
        let mut client = GClientBuilder::default()
            .build()
            .expect("GClientBuilder has defaults for all fields");
        let client_ptr = if is_player {
            client.borrow_mut() as *mut _
        } else {
            ptr::null_mut()
        };
        let mut entity = GEntityBuilder::default()
            .health(health)
            .client(client_ptr)
            .build()
            .expect("this should not happen");

        assert_eq!(
            was_dead_before_the_hit(entity.borrow_mut() as *mut gentity_t),
            expected
        );
    }

    #[test]
    fn no_entity_was_dead_before_the_hit() {
        assert!(!was_dead_before_the_hit(ptr::null_mut()));
    }
}

#[cfg(test)]
mod stats_hook_tests {
    use core::borrow::BorrowMut;
    use core::ptr;

    use rstest::rstest;

    #[cfg(feature = "target-push-fix")]
    use super::shinqlx_g_sound;
    use super::{report_deaths, shinqlx_stats_flag_status, shinqlx_stats_medal};
    use crate::engine::types::{GEntityBuilder, gentity_t};
    use crate::prelude::*;
    use crate::test_prelude::*;

    fn player_entity() -> MockGameEntity {
        let mut mock_gentity = MockGameEntity::new();
        mock_gentity.expect_get_game_client().returning(|| {
            let mut mock_game_client = MockGameClient::new();
            mock_game_client.expect_get_client_num().return_const(7);
            Ok(mock_game_client)
        });
        mock_gentity
    }

    #[test]
    #[serial]
    fn stats_medal_with_no_main_engine() {
        shinqlx_stats_medal(ptr::null_mut(), c"IMPRESSIVE".as_ptr(), 1);
    }

    #[cfg(feature = "target-push-fix")]
    #[test]
    #[serial]
    fn g_sound_with_no_main_engine() {
        shinqlx_g_sound(ptr::null_mut(), 0, 4);
    }

    #[cfg(feature = "target-push-fix")]
    #[rstest]
    #[serial]
    fn g_sound_with_a_sound_index_is_forwarded() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_g_sound()
                    .withf(|_, &channel, &sound_index| channel == 3 && sound_index == 4)
                    .times(1);
            })
            .run(|| shinqlx_g_sound(ptr::null_mut(), 3, 4));
    }

    #[cfg(feature = "target-push-fix")]
    #[rstest]
    #[serial]
    fn g_sound_without_a_sound_index_is_dropped() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_g_sound().times(0);
            })
            .run(|| shinqlx_g_sound(ptr::null_mut(), 0, 0));
    }

    #[test]
    #[serial]
    fn stats_flag_status_with_no_main_engine() {
        shinqlx_stats_flag_status(1, 0, ptr::null_mut());
    }

    #[rstest]
    #[serial]
    fn the_deaths_in_the_stats_are_reported_and_stay_for_python() {
        use crate::engine::qagame::stats_feed::{queue_message, socket_message, take_pending};

        let _ = take_pending();
        let death = socket_message(
            "PLAYER_DEATH",
            r#"{"KILLER":{"NAME":"Alice"},"MOD":"ROCKET","VICTIM":{"NAME":"Bob"}}"#,
        );
        queue_message(socket_message("PLAYER_MEDAL", r#"{"NAME":"ACCURACY"}"#));
        queue_message(death.clone());
        queue_message(socket_message("PLAYER_DEATH", "{}"));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        report_deaths();

        assert_eq!(
            events.events(),
            [GameEvent::PlayerDeath {
                victim: "Bob".to_owned(),
                killer: Some("Alice".to_owned()),
                cause: "ROCKET".to_owned()
            }]
        );
        assert_eq!(take_pending().len(), 3);
    }

    #[rstest]
    #[serial]
    fn stats_medal_of_a_player_is_reported_and_forwarded() {
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| Ok(player_entity()));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let ent_ptr = ent.borrow_mut() as *mut gentity_t;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_stats_medal()
                    .withf(|_, _, &total| total == 3)
                    .times(1);
            })
            .run(|| shinqlx_stats_medal(ent_ptr, c"IMPRESSIVE".as_ptr(), 3));

        assert_eq!(
            events.events(),
            [GameEvent::Medal {
                client_id: 7,
                medal: "IMPRESSIVE".to_owned(),
                total: 3
            }]
        );
    }

    #[rstest]
    #[serial]
    fn stats_medal_of_something_that_is_no_player_is_only_forwarded() {
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let ent_ptr = ent.borrow_mut() as *mut gentity_t;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_stats_medal().times(1);
            })
            .run(|| shinqlx_stats_medal(ent_ptr, c"EXCELLENT".as_ptr(), 1));

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn stats_flag_status_with_a_carrier_is_reported_and_forwarded() {
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| Ok(player_entity()));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let ent_ptr = ent.borrow_mut() as *mut gentity_t;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_stats_flag_status()
                    .withf(|&team, &status, _| team == 2 && status == 1)
                    .times(1);
            })
            .run(|| shinqlx_stats_flag_status(2, 1, ent_ptr));

        assert_eq!(
            events.events(),
            [GameEvent::FlagStatus {
                team: 2,
                status: 1,
                carrier_id: Some(7)
            }]
        );
    }

    #[rstest]
    #[serial]
    fn stats_flag_status_without_a_carrier_is_reported_without_a_player() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .returning(|_| Err(QuakeLiveEngineError::MainEngineNotInitialized));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_stats_flag_status().times(1);
            })
            .run(|| shinqlx_stats_flag_status(1, 0, ptr::null_mut()));

        assert_eq!(
            events.events(),
            [GameEvent::FlagStatus {
                team: 1,
                status: 0,
                carrier_id: None
            }]
        );
    }

    #[rstest]
    #[serial]
    fn stats_medal_without_a_name_is_only_forwarded() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().times(0);
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_stats_medal().times(1);
            })
            .run(|| shinqlx_stats_medal(ptr::null_mut(), ptr::null(), 1));

        assert_eq!(events.events(), []);
    }
}

#[cfg(test)]
mod scoreboard_hook_tests {
    use core::borrow::BorrowMut;
    use core::ffi::CStr;
    use core::ptr;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{fits_into_a_command, shinqlx_scoreboard};
    use crate::engine::types::{GEntityBuilder, gentity_t};
    use crate::fixes::scoreboard_trim::LONGEST_COMMAND;
    use crate::prelude::*;
    use crate::test_prelude::*;

    const SCOREBOARD: &CStr = c"scores 0";

    fn scoreboard_of(ent: *mut gentity_t) -> *const core::ffi::c_char {
        let mut result = ptr::null();
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_build_scoreboard()
                    .returning(|_, _| SCOREBOARD.as_ptr())
                    .times(1);
            })
            .run(|| result = shinqlx_scoreboard::<0>(ent));
        result
    }

    #[test]
    #[serial]
    fn scoreboard_with_no_main_engine_lets_the_game_send_the_short_one() {
        assert!(shinqlx_scoreboard::<0>(ptr::null_mut()).is_null());
    }

    #[test]
    #[serial]
    fn scoreboard_without_a_level_is_built_as_it_is() {
        let level_ctx = MockCurrentLevel::try_get_context();
        level_ctx
            .expect()
            .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        assert_eq!(scoreboard_of(ptr::null_mut()), SCOREBOARD.as_ptr());
    }

    #[test]
    #[serial]
    fn scoreboard_for_something_that_is_no_entity_is_built_as_it_is() {
        let level_ctx = MockCurrentLevel::try_get_context();
        level_ctx.expect().returning(|| Ok(MockCurrentLevel::new()));
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .returning(|_| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        assert_eq!(scoreboard_of(ptr::null_mut()), SCOREBOARD.as_ptr());
    }

    #[test]
    #[serial]
    fn a_scoreboard_that_fits_is_sent_as_it_is() {
        let level_ctx = MockCurrentLevel::try_get_context();
        level_ctx.expect().returning(|| Ok(MockCurrentLevel::new()));
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity.expect_get_entity_id().return_const(3);
            Ok(mock_gentity)
        });
        let mut ent = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        assert_eq!(scoreboard_of(ent.borrow_mut()), SCOREBOARD.as_ptr());
    }

    #[rstest]
    #[case(0, true)]
    #[case(LONGEST_COMMAND, true)]
    #[case(LONGEST_COMMAND + 1, false)]
    fn a_scoreboard_fits_up_to_the_longest_command(#[case] length: usize, #[case] fits: bool) {
        let mut scoreboard = vec![b'x'; length];
        scoreboard.push(0);

        assert_eq!(fits_into_a_command(scoreboard.as_ptr().cast()), fits);
    }

    #[test]
    fn no_scoreboard_does_not_fit() {
        assert!(!fits_into_a_command(ptr::null()));
    }
}

#[cfg(test)]
mod cvar_set2_hook_tests {
    use core::borrow::BorrowMut;
    use core::ptr;

    use rstest::rstest;

    use super::shinqlx_cvar_set2;
    use crate::engine::CVar;
    use crate::engine::types::{CVarBuilder, qboolean};
    use crate::test_prelude::*;

    fn run_cvar_set2(old_value: &'static core::ffi::CStr, new_value: &'static core::ffi::CStr) {
        let mut old_cvar = CVarBuilder::default()
            .string(old_value.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        let mut new_cvar = CVarBuilder::default()
            .string(new_value.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        let old_pointer = ptr::from_mut(old_cvar.borrow_mut());
        let new_pointer = ptr::from_mut(new_cvar.borrow_mut());

        MockEngineBuilder::default()
            .with_find_cvar(
                |name| name == "sv_hostname",
                move |_| CVar::try_from(old_pointer).ok(),
                1,
            )
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_cvar_undetected()
                    .returning_st(move |_, _, _| new_pointer)
                    .times(1);
            })
            .run(|| {
                let result =
                    shinqlx_cvar_set2(c"sv_hostname".as_ptr(), c"asdf".as_ptr(), qboolean::qfalse);
                assert_eq!(result, new_pointer);
            });
    }

    #[test]
    #[serial]
    fn cvar_set2_with_no_main_engine_returns_null() {
        let result = shinqlx_cvar_set2(c"sv_hostname".as_ptr(), c"asdf".as_ptr(), qboolean::qfalse);
        assert!(result.is_null());
    }

    #[rstest]
    #[serial]
    fn cvar_set2_reports_a_changed_value() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        run_cvar_set2(c"old", c"new");

        assert_eq!(
            events.events(),
            [GameEvent::CvarChanged {
                name: "sv_hostname".to_owned(),
                old_value: "old".to_owned(),
                new_value: "new".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn cvar_set2_does_not_report_an_unchanged_value() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        run_cvar_set2(c"same", c"same");

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn cvar_set2_keeps_sv_fps_when_the_value_is_rejected() {
        let mut cvar = CVarBuilder::default()
            .string(c"125".as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        let pointer = ptr::from_mut(cvar.borrow_mut());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        MockEngineBuilder::default()
            .with_find_cvar(
                |name| name == "sv_fps",
                move |_| CVar::try_from(pointer).ok(),
                1,
            )
            .configure(|mock_engine| {
                mock_engine.expect_set_cvar_undetected().times(0);
            })
            .run(|| {
                let result = shinqlx_cvar_set2(c"sv_fps".as_ptr(), c"0".as_ptr(), qboolean::qtrue);
                assert_eq!(result, pointer);
            });
        assert!(
            console
                .printed()
                .iter()
                .any(|text| text.contains("\"0\" is rejected"))
        );
    }

    #[test]
    #[serial]
    fn cvar_set2_starts_sv_fps_with_the_default_instead_of_a_rejected_value() {
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        MockEngineBuilder::default()
            .with_find_cvar(|name| name == "sv_fps", |_| None, 2)
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_cvar_undetected()
                    .withf_st(|_, &value, _| {
                        // SAFETY: the hook passes a valid, NUL-terminated C string.
                        let passed = unsafe { core::ffi::CStr::from_ptr(value) };
                        passed == c"125"
                    })
                    .returning_st(|_, _, _| ptr::null_mut())
                    .times(1);
            })
            .run(|| {
                shinqlx_cvar_set2(c"sv_fps".as_ptr(), c"1000".as_ptr(), qboolean::qfalse);
            });
        assert_eq!(console.printed().len(), 1);
    }

    #[rstest]
    #[serial]
    fn cvar_set2_does_not_report_a_cvar_that_did_not_exist() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut new_cvar = CVarBuilder::default()
            .string(c"new".as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        let new_pointer = ptr::from_mut(new_cvar.borrow_mut());

        MockEngineBuilder::default()
            .with_find_cvar(|name| name == "sv_hostname", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_cvar_undetected()
                    .returning_st(move |_, _, _| new_pointer)
                    .times(1);
            })
            .run(|| {
                shinqlx_cvar_set2(c"sv_hostname".as_ptr(), c"new".as_ptr(), qboolean::qfalse);
            });

        assert_eq!(events.events(), []);
    }
}

#[cfg(test)]
mod cvar_get_hook_tests {
    use core::borrow::BorrowMut;
    use core::ffi::CStr;
    use core::ptr;

    use rstest::rstest;

    use super::shinqlx_cvar_get;
    use crate::engine::types::{CVarBuilder, cvar_flags};
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn cvar_get_with_no_main_engine_returns_null() {
        let result = shinqlx_cvar_get(c"sv_fps".as_ptr(), c"40".as_ptr(), 0);
        assert!(result.is_null());
    }

    #[rstest]
    #[case(c"sv_fps", cvar_flags::CVAR_ROM as i32, c"125", cvar_flags::CVAR_LATCH as i32)]
    #[case(c"sv_fps", 0, c"40", 0)]
    #[case(c"sv_maxclients", cvar_flags::CVAR_ROM as i32, c"40", cvar_flags::CVAR_ROM as i32)]
    #[serial]
    fn cvar_get_registers_sv_fps_latched_with_125(
        #[case] name: &'static CStr,
        #[case] flags: i32,
        #[case] expected: &'static CStr,
        #[case] expected_flags: i32,
    ) {
        let mut cvar = CVarBuilder::default()
            .build()
            .expect("this should not happen");
        let pointer = ptr::from_mut(cvar.borrow_mut());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar_undetected()
                    .withf_st(move |&passed_name, &passed_value, &passed_flags| {
                        passed_name == name.as_ptr()
                            // SAFETY: the hook passes a valid, NUL-terminated C string.
                            && unsafe { CStr::from_ptr(passed_value) } == expected
                            && passed_flags == expected_flags
                    })
                    .returning_st(move |_, _, _| pointer)
                    .times(1);
            })
            .run(|| {
                let result = shinqlx_cvar_get(name.as_ptr(), c"40".as_ptr(), flags);
                assert_eq!(result, pointer);
            });
    }

    #[test]
    #[serial]
    fn cvar_get_of_sv_fps_with_a_rate_returns_the_cvar() {
        let mut cvar = CVarBuilder::default()
            .string(c"125".as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        let pointer = ptr::from_mut(cvar.borrow_mut());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar_undetected()
                    .returning_st(move |_, _, _| pointer)
                    .times(1);
            })
            .run(|| {
                let result = shinqlx_cvar_get(
                    c"sv_fps".as_ptr(),
                    c"40".as_ptr(),
                    cvar_flags::CVAR_ROM as i32,
                );
                assert_eq!(result, pointer);
            });
    }
}

#[cfg(test)]
mod touch_item_hook_tests {
    use alloc::borrow::Cow;
    use core::borrow::BorrowMut;
    use core::ptr;

    use rstest::rstest;

    use super::shinqlx_touch_item;
    use crate::engine::types::{GEntityBuilder, gentity_t};
    use crate::prelude::*;
    use crate::test_prelude::*;

    fn item_touch_event() -> GameEvent {
        GameEvent::ItemTouch {
            client_id: 3,
            entity_id: 120,
            classname: "item_armor_body".to_owned(),
        }
    }

    fn entities(toucher_is_client: bool, item_available: [bool; 2]) {
        let mut toucher = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let mut item = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let toucher_address = toucher.borrow_mut() as *mut gentity_t as usize;
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(move |ptr| {
            let mut mock_gentity = MockGameEntity::new();
            if ptr as usize == toucher_address {
                mock_gentity.expect_get_entity_id().return_const(3);
                mock_gentity.expect_get_game_client().returning(move || {
                    if toucher_is_client {
                        Ok(MockGameClient::new())
                    } else {
                        Err(QuakeLiveEngineError::MainEngineNotInitialized)
                    }
                });
            } else {
                mock_gentity.expect_get_entity_id().return_const(120);
                mock_gentity
                    .expect_get_classname()
                    .returning(|| Cow::Borrowed("item_armor_body"));
                for available in item_available {
                    mock_gentity
                        .expect_is_available_item()
                        .times(..=1)
                        .return_const(available);
                }
            }
            Ok(mock_gentity)
        });

        let toucher_ptr = toucher.borrow_mut() as *mut gentity_t;
        let item_ptr = item.borrow_mut() as *mut gentity_t;
        let (item_address, toucher_address) = (item_ptr as usize, toucher_ptr as usize);
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_touch_item()
                    .withf(move |&touched_item, &touching, &trace| {
                        touched_item as usize == item_address
                            && touching as usize == toucher_address
                            && trace.is_null()
                    })
                    .times(1);
            })
            .run(|| shinqlx_touch_item(item_ptr, toucher_ptr, ptr::null_mut()));
    }

    #[test]
    #[serial]
    fn touch_item_with_no_main_engine() {
        shinqlx_touch_item(
            ptr::null_mut() as *mut gentity_t,
            ptr::null_mut() as *mut gentity_t,
            ptr::null_mut(),
        );
    }

    #[rstest]
    #[serial]
    fn touch_item_of_a_player_is_forwarded_when_the_dispatcher_allows_it() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        entities(true, [true, true]);

        assert_eq!(events.events(), [item_touch_event()]);
    }

    #[rstest]
    #[serial]
    fn touch_item_that_takes_the_item_away_reports_the_pickup() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        entities(true, [true, false]);

        assert_eq!(
            events.events(),
            [
                item_touch_event(),
                GameEvent::ItemPickup {
                    client_id: 3,
                    entity_id: 120,
                    classname: "item_armor_body".to_owned()
                }
            ]
        );
    }

    #[rstest]
    #[serial]
    fn touch_item_that_leaves_the_item_alone_reports_no_pickup() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        entities(true, [true, true]);

        assert_eq!(events.events(), [item_touch_event()]);
    }

    #[rstest]
    #[serial]
    fn touch_item_of_an_item_that_was_not_available_reports_no_pickup() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        entities(true, [false, false]);

        assert_eq!(events.events(), [item_touch_event()]);
    }

    #[rstest]
    #[serial]
    fn touch_item_of_something_that_is_no_player_skips_the_dispatcher() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        entities(false, [true, true]);

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn touch_item_is_not_forwarded_when_the_dispatcher_stops_it() {
        let mut toucher = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let mut item = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity.expect_get_entity_id().return_const(3);
            mock_gentity
                .expect_get_game_client()
                .returning(|| Ok(MockGameClient::new()));
            mock_gentity
                .expect_get_classname()
                .returning(|| Cow::Borrowed("item_health"));
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default().refusing_item_touches();
        let _events = replace_game_events(events.clone());

        let toucher_ptr = toucher.borrow_mut() as *mut gentity_t;
        let item_ptr = item.borrow_mut() as *mut gentity_t;
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_touch_item().times(0);
            })
            .run(|| shinqlx_touch_item(item_ptr, toucher_ptr, ptr::null_mut()));

        assert_eq!(
            events.events(),
            [GameEvent::ItemTouch {
                client_id: 3,
                entity_id: 3,
                classname: "item_health".to_owned()
            }]
        );
    }
}

#[cfg(test)]
#[mockall::automock]
#[allow(
    dead_code,
    clippy::module_inception,
    reason = "the mock module is named like the module it replaces"
)]
pub(crate) mod hooks {
    use super::{Client, GameEntity};

    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_execute_client_command(
        _client: Option<Client>,
        _cmd: &str,
        _client_ok: bool,
    ) {
    }
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_send_server_command(_client: Option<Client>, _cmd: &str) {}
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_drop_client(_client: &mut Client, _reason: &str) {}
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_client_spawn(_game_entity: &mut GameEntity) {}
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_set_configstring(_index: u32, _value: &str) {}
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn shinqlx_com_printf(_msg: &str) {}
}

#[cfg(test)]
mod hooks_tests {
    use core::borrow::BorrowMut;
    use core::ffi::{CStr, c_int};
    use core::sync::atomic::{AtomicUsize, Ordering};
    use core::{mem, ptr};

    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use tap::Conv;

    use super::{
        RELIABLE_GUARD, ShiNQlx_Com_Printf, ShiNQlx_SV_SendServerCommand, command_line,
        grown_objectives, initialize_static_or_exit, initialize_vm_or_exit,
        reset_objective_tracking, shinqlx_client_connect, shinqlx_client_spawn,
        shinqlx_clientspawn, shinqlx_cmd_addcommand, shinqlx_com_printf, shinqlx_drop_client,
        shinqlx_execute_client_command, shinqlx_g_damage, shinqlx_g_initgame, shinqlx_g_runframe,
        shinqlx_g_shutdowngame, shinqlx_g_startkamikaze, shinqlx_send_server_command,
        shinqlx_set_configstring, shinqlx_sv_cliententerworld, shinqlx_sv_dropclient,
        shinqlx_sv_executeclientcommand, shinqlx_sv_handlesteampacket, shinqlx_sv_map_f,
        shinqlx_sv_setconfigstring, shinqlx_sv_spawnserver, shinqlx_sys_setmoduleoffset,
    };
    use crate::engine::types::{
        CVarBuilder, ClientBuilder, GEntityBuilder, NetadrBuilder, UserCmdBuilder,
        clientConnected_t, clientState_t, cvar_t, gentity_t, msg_t, netadr_t, netadrtype_t,
        qboolean, usercmd_t, vec3_t,
    };
    use crate::engine::{CVar, MockQuakeEngine};
    use crate::fixes::query_rate_limiter;
    use crate::prelude::*;
    use crate::python::events;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    static DUMMY_FUNCTION_CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn dummy_function() {
        DUMMY_FUNCTION_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    fn is_dummy_address(address: usize) -> bool {
        // SAFETY: the address belongs to a function with this signature.
        let function = unsafe {
            mem::transmute::<*const (), unsafe extern "C" fn()>(ptr::with_exposed_provenance(
                address,
            ))
        };
        is_dummy_function(function)
    }

    fn is_dummy_function(function: unsafe extern "C" fn()) -> bool {
        let calls_before = DUMMY_FUNCTION_CALLS.load(Ordering::SeqCst);
        // SAFETY: the function is a dummy without arguments that only counts its calls.
        unsafe { function() };
        DUMMY_FUNCTION_CALLS.load(Ordering::SeqCst) == calls_before + 1
    }

    #[test]
    #[serial]
    fn add_command_with_no_main_engine() {
        let cmd_string = c"";
        shinqlx_cmd_addcommand(cmd_string.as_ptr(), dummy_function);
    }

    #[test]
    #[serial]
    fn add_command_with_main_engine_already_initiailized_command_empty() {
        let cmd_string = c"";
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_is_common_initialized()
                    .return_const(true);
                mock_engine.expect_add_command().times(0);
            })
            .run(|| {
                shinqlx_cmd_addcommand(cmd_string.as_ptr(), dummy_function);
            });
    }

    #[test]
    #[serial]
    fn add_command_with_main_engine_already_initialized() {
        let cmd_string = c"slap";
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_is_common_initialized()
                    .return_const(true);
                mock_engine
                    .expect_add_command()
                    .withf(|cmd, &func| cmd == "slap" && is_dummy_function(func))
                    .times(1);
            })
            .run(|| {
                shinqlx_cmd_addcommand(cmd_string.as_ptr(), dummy_function);
            });
    }

    #[test]
    #[serial]
    fn add_command_with_main_engine_not_initiailized_command_non_empty() {
        let cmd_string = c"slap";
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_is_common_initialized()
                    .return_const(false);
                mock_engine
                    .expect_initialize_static()
                    .returning(|| Ok(()))
                    .times(1);
                mock_engine
                    .expect_add_command()
                    .withf(|cmd, &func| cmd == "slap" && is_dummy_function(func))
                    .times(1);
            })
            .run(|| {
                shinqlx_cmd_addcommand(cmd_string.as_ptr(), dummy_function);
            });
    }

    #[test]
    #[should_panic(expected = "Static initialization failed. Exiting.")]
    fn a_failed_static_initialization_ends_the_server() {
        let mut main_engine = QuakeLiveEngine::default();
        main_engine
            .expect_initialize_static()
            .returning(|| Err(InitError::MainEngineNotInitialized))
            .times(1);

        initialize_static_or_exit(&main_engine);
    }

    #[test]
    #[serial]
    fn sys_setmoduleoffset_no_main_engine() {
        let module_string = c"qagame";
        shinqlx_sys_setmoduleoffset(module_string.as_ptr().cast_mut(), dummy_function);
    }

    #[test]
    #[serial]
    fn sys_setmoduleoffset_vm_init_ok() {
        let module_string = c"qagame";
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_module_offset()
                    .withf(|module_name, &offset| {
                        module_name == "qagame" && is_dummy_function(offset)
                    })
                    .times(1);
                mock_engine
                    .expect_initialize_vm()
                    .withf(|&offset| is_dummy_address(offset))
                    .returning(|_offset| Ok(()))
                    .times(1);
            })
            .run(|| {
                shinqlx_sys_setmoduleoffset(module_string.as_ptr().cast_mut(), dummy_function);
            });
    }

    #[test]
    #[should_panic(expected = "VM could not be initializied. Exiting.")]
    fn a_failed_vm_initialization_ends_the_server() {
        let mut main_engine = QuakeLiveEngine::default();
        main_engine
            .expect_initialize_vm()
            .with(predicate::eq(42))
            .returning(|_offset| Err(InitError::MainEngineNotInitialized))
            .times(1);

        initialize_vm_or_exit(&main_engine, 42);
    }

    #[test]
    #[serial]
    fn init_game_with_no_main_engine() {
        shinqlx_g_initgame(42, 21, 0);
    }

    #[rstest]
    #[serial]
    fn init_game_without_restart() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let _cvars = replace_cvars(MemoryCvars::default());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_init_game()
                    .with(predicate::eq(42), predicate::eq(21), predicate::eq(0))
                    .times(1);
                mock_engine.expect_set_tag().times(1);
                mock_engine.expect_initialize_cvars().times(1);
            })
            .run(|| {
                shinqlx_g_initgame(42, 21, 0);
            });

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn init_game_with_restart() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let _cvars = replace_cvars(MemoryCvars::default());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_init_game()
                    .with(predicate::eq(42), predicate::eq(21), predicate::eq(1))
                    .times(1);
                mock_engine.expect_set_tag().times(1);
                mock_engine.expect_initialize_cvars().times(1);
            })
            .run(|| {
                shinqlx_g_initgame(42, 21, 1);
            });

        assert_eq!(events.events(), [GameEvent::NewGame { restart: true }]);
    }

    #[test]
    #[serial]
    fn shut_down_game_with_no_main_engine() {
        shinqlx_g_shutdowngame(42);
    }

    #[test]
    #[serial]
    fn shut_down_game_unhooks_vm() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_unhook_vm().times(1);
                mock_engine
                    .expect_shutdown_game()
                    .with(predicate::eq(42))
                    .times(1);
            })
            .run(|| {
                shinqlx_g_shutdowngame(42);
            });
    }

    #[test]
    #[serial]
    fn execute_client_command_with_no_main_engine() {
        shinqlx_execute_client_command(None, "cp asdf", true);
    }

    #[test]
    #[serial]
    fn execute_client_command_for_none_client_non_empty_cmd() {
        MockEngineBuilder::default()
            .with_execute_client_command(
                |client, cmd, &client_ok| client.is_none() && cmd == "cp asdf" && client_ok.into(),
                1,
            )
            .run(|| {
                shinqlx_execute_client_command(None, "cp asdf", true);
            });
    }

    #[test]
    #[serial]
    fn execute_client_command_for_not_ok_client_non_empty_cmd() {
        let mock_client = MockClient::new();

        MockEngineBuilder::default()
            .with_execute_client_command(
                |client, cmd, &client_ok| {
                    client.is_some() && cmd == "cp asdf" && !client_ok.conv::<bool>()
                },
                1,
            )
            .run(|| {
                shinqlx_execute_client_command(Some(mock_client), "cp asdf", false);
            });
    }

    #[test]
    #[serial]
    fn execute_client_command_for_ok_client_without_gentity_non_empty_cmd() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_has_gentity()
            .return_const(false)
            .times(1);

        MockEngineBuilder::default()
            .with_execute_client_command(
                |client, cmd, &client_ok| client.is_some() && cmd == "cp asdf" && client_ok.into(),
                1,
            )
            .run(|| {
                shinqlx_execute_client_command(Some(mock_client), "cp asdf", true);
            });
    }

    #[rstest]
    #[serial]
    fn execute_client_command_for_ok_client_with_gentity_non_empty_cmd_dispatcher_returns_none() {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);
        let events = MemoryGameEvents::default().swallowing_client_commands();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_execute_client_command(|_client, _cmd, _client_ok| true, 0)
            .run(|| {
                shinqlx_execute_client_command(Some(mock_client), "cp asdf", true);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientCommand {
                client_id: 42,
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn execute_client_command_for_ok_client_with_gentity_non_empty_cmd_dispatcher_returns_modified_string()
     {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);

        let events = MemoryGameEvents::default().rewriting_client_commands("cp modified");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_execute_client_command(
                |client, cmd, &client_ok| {
                    client.is_some() && cmd == "cp modified" && client_ok.into()
                },
                1,
            )
            .run(|| {
                shinqlx_execute_client_command(Some(mock_client), "cp asdf", true);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientCommand {
                client_id: 42,
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn execute_client_command_for_ok_client_with_gentity_non_empty_cmd_dispatcher_returns_empty_string()
     {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);

        let events = MemoryGameEvents::default().rewriting_client_commands("");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_execute_client_command(|_client, _cmd, _client_ok| true, 0)
            .run(|| {
                shinqlx_execute_client_command(Some(mock_client), "cp asdf", true);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientCommand {
                client_id: 42,
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn send_server_command_with_no_main_engine() {
        shinqlx_send_server_command(None, "cp asdf");
    }

    #[rstest]
    #[serial]
    fn send_server_command_for_none_client_non_empty_cmd_dispatcher_returns_none() {
        let events = MemoryGameEvents::default().swallowing_server_commands();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            .run(|| {
                shinqlx_send_server_command(None, "cp asdf");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: None,
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_for_none_client_non_empty_cmd_dispatcher_returns_modified_cmd() {
        let events = MemoryGameEvents::default().rewriting_server_commands("cp modified");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_none() && cmd == "cp modified", 1)
            .run(|| {
                shinqlx_send_server_command(None, "cp asdf");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: None,
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn send_server_command_for_client_without_gentity_non_empty_cmd() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_has_gentity()
            .return_const(false)
            .times(1);
        #[cfg(feature = "demo-recording")]
        mock_client.expect_get_client_id().return_const(42).times(1);

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_some() && cmd == "cp asdf", 1)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cp asdf");
            });
    }

    #[cfg(feature = "demo-recording")]
    #[test]
    #[serial]
    fn send_server_command_records_what_a_client_without_gentity_is_sent() {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(false);
        mock_client.expect_get_client_id().return_const(42);
        crate::demo_capture::recorded_commands::take();

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 1)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cs 13 \"51300\"\n");
            });

        assert_eq!(
            crate::demo_capture::recorded_commands::take(),
            vec![(Some(42), "cs 13 \"51300\"\n".to_string())]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_for_client_with_gentity_non_empty_cmd_dispatcher_returns_none() {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);

        let events = MemoryGameEvents::default().swallowing_server_commands();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cp asdf");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: Some(42),
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_for_client_with_gentity_non_empty_cmd_dispatcher_returns_modified_string()
     {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);
        mock_client
            .expect_get_reliable_backlog()
            .return_const(0)
            .times(1);

        let events = MemoryGameEvents::default().rewriting_server_commands("cp modified");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_some() && cmd == "cp modified", 1)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cp asdf");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: Some(42),
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_holds_back_low_priority_command_for_a_full_ring() {
        RELIABLE_GUARD.clear(41);
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(41).times(1);
        mock_client
            .expect_get_reliable_backlog()
            .return_const(60)
            .times(1);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "castats 0");
            });

        assert_eq!(
            RELIABLE_GUARD.release(41, 0, crate::fixes::reliable_guard::GuardSettings::DEFAULT),
            ["castats 0"]
        );

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: Some(41),
                command: "castats 0".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_sends_important_command_even_for_a_full_ring() {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(40).times(1);
        mock_client
            .expect_get_reliable_backlog()
            .return_const(63)
            .times(1);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_some() && cmd == "cs 3 \"x\"", 1)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cs 3 \"x\"");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: Some(40),
                command: "cs 3 \"x\"".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn send_server_command_for_client_with_gentity_non_empty_cmd_dispatcher_returns_empty_string() {
        let mut mock_client = MockClient::new();
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);

        let events = MemoryGameEvents::default().rewriting_server_commands("");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            .run(|| {
                shinqlx_send_server_command(Some(mock_client), "cp asdf");
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: Some(42),
                command: "cp asdf".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn client_enter_world_with_no_main_engine() {
        let mock_client = MockClient::new();

        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let mut usercmd = UserCmdBuilder::default()
            .build()
            .expect("this should not happen");

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        shinqlx_sv_cliententerworld(client.borrow_mut(), usercmd.borrow_mut() as *mut usercmd_t);
    }

    #[rstest]
    #[serial]
    fn client_enter_world_for_unprimed_client() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_get_state()
            .return_const(clientState_t::CS_ZOMBIE)
            .times(1);
        mock_client.expect_has_gentity().return_const(true).times(1);

        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let mut usercmd = UserCmdBuilder::default()
            .build()
            .expect("this should not happen");

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_enter_world().times(1);
            })
            .run(|| {
                shinqlx_sv_cliententerworld(
                    client.borrow_mut(),
                    usercmd.borrow_mut() as *mut usercmd_t,
                );
            });

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn client_enter_world_for_primed_client_without_gentity() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_get_state()
            .return_const(clientState_t::CS_PRIMED)
            .times(1);
        mock_client
            .expect_has_gentity()
            .return_const(false)
            .times(1);

        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let mut usercmd = UserCmdBuilder::default()
            .build()
            .expect("this should not happen");
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_enter_world().times(1);
            })
            .run(|| {
                shinqlx_sv_cliententerworld(
                    client.borrow_mut(),
                    usercmd.borrow_mut() as *mut usercmd_t,
                );
            });

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn client_enter_world_for_primed_client_with_gentity_informs_python() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_get_state()
            .return_const(clientState_t::CS_PRIMED)
            .times(1);
        mock_client.expect_has_gentity().return_const(true).times(1);
        mock_client.expect_get_client_id().return_const(42).times(1);
        let mut usercmd = UserCmdBuilder::default()
            .build()
            .expect("this should not happen");
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_enter_world().times(1);
            })
            .run(|| {
                shinqlx_sv_cliententerworld(
                    client.borrow_mut(),
                    usercmd.borrow_mut() as *mut usercmd_t,
                );
            });

        assert_eq!(events.events(), [GameEvent::ClientLoaded(42)]);
    }

    #[rstest]
    #[serial]
    fn sv_set_configstring_with_parseable_variable() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        let value = c"some value";
        shinqlx_sv_setconfigstring(42 as c_int, value.as_ptr());

        assert_eq!(configstrings.get(42), Ok("some value".to_owned()));

        assert_eq!(
            events.events(),
            [GameEvent::SetConfigstring {
                index: 42,
                value: "some value".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn set_configstring_with_an_index_beyond_the_engine_is_ignored() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_set_configstring(u32::MAX, "some value");

        assert_eq!(configstrings.get(0), Ok(String::new()));

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[case(16)]
    #[case(662)]
    #[case(663)]
    #[case(664)]
    #[case(665)]
    #[case(666)]
    #[case(667)]
    #[case(668)]
    #[case(669)]
    #[serial]
    fn set_configstring_for_undispatched_index(#[case] test_index: u16) {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_set_configstring(test_index, "some value");

        assert_eq!(configstrings.get(test_index), Ok("some value".to_owned()));

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn set_confgistring_dispatcher_returns_none() {
        let events = MemoryGameEvents::default().swallowing_configstrings();
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_set_configstring(42u32, "some value");

        assert_eq!(configstrings.get(42), Ok(String::new()));

        assert_eq!(
            events.events(),
            [GameEvent::SetConfigstring {
                index: 42,
                value: "some value".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn set_confgistring_dispatcher_returns_modified_string() {
        let events = MemoryGameEvents::default().rewriting_configstrings("other value");
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_set_configstring(42u32, "some value");

        assert_eq!(configstrings.get(42), Ok("other value".to_owned()));

        assert_eq!(
            events.events(),
            [GameEvent::SetConfigstring {
                index: 42,
                value: "some value".to_owned()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn set_confgistring_dispatcher_returns_unmodified_string() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_set_configstring(42u32, "some value");

        assert_eq!(configstrings.get(42), Ok("some value".to_owned()));

        assert_eq!(
            events.events(),
            [GameEvent::SetConfigstring {
                index: 42,
                value: "some value".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn drop_client_is_dispatched_and_original_function_called() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_disconnect()
            .with(predicate::eq("disconnected."))
            .times(1);
        mock_client.expect_get_client_id().return_const(42);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        shinqlx_drop_client(mock_client.borrow_mut(), "disconnected.");

        assert_eq!(
            events.events(),
            [GameEvent::ClientDisconnect {
                client_id: 42,
                reason: "disconnected.".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn com_printf_without_dispatchers_prints_the_message() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        shinqlx_com_printf("Hello world!");

        assert_eq!(console.printed(), ["Hello world!"]);
        assert_eq!(
            events.events(),
            [GameEvent::ConsolePrint("Hello world!".to_owned())]
        );
    }

    #[test]
    #[serial]
    fn com_printf_when_dispatcher_returns_none() {
        let events = MemoryGameEvents::default().swallowing_console_prints();
        let _events = replace_game_events(events.clone());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        shinqlx_com_printf("Hello World!");

        assert_eq!(console.printed(), Vec::<String>::new());
        assert_eq!(
            events.events(),
            [GameEvent::ConsolePrint("Hello World!".to_owned())]
        );
    }

    #[test]
    #[serial]
    fn com_printf_when_dispatcher_returns_some_value() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        shinqlx_com_printf("Hello World!");

        assert_eq!(console.printed(), ["Hello World!"]);
        assert_eq!(
            events.events(),
            [GameEvent::ConsolePrint("Hello World!".to_owned())]
        );
    }

    #[test]
    #[serial]
    #[cfg(feature = "zmq-rcon-fix")]
    fn com_printf_drops_the_zmq_rcon_report() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        shinqlx_com_printf("zmq RCON client disconnected: 4a3fc7789df54d46b162bef0b2182d0e");

        assert_eq!(console.printed(), Vec::<String>::new());

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn sv_spawnserver_with_no_main_engine() {
        let server_str = c"l33t ql server";
        shinqlx_sv_spawnserver(server_str.as_ptr().cast_mut(), qboolean::qtrue);
    }

    #[test]
    #[serial]
    fn sv_spawnserver_forwards_to_python() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let server_str = c"l33t ql server";
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_spawn_server()
                    .with(predicate::eq("l33t ql server"), predicate::eq(true))
                    .times(1);
            })
            .run(|| {
                shinqlx_sv_spawnserver(server_str.as_ptr().cast_mut(), qboolean::qtrue);
            });

        assert_eq!(events.events(), [GameEvent::NewGame { restart: false }]);
    }

    fn expect_command_line(mock_engine: &mut MockQuakeEngine, arguments: &[&str]) {
        mock_engine
            .expect_cmd_argc()
            .return_const(i32::try_from(arguments.len()).expect("a few arguments"));
        for (index, argument) in arguments.iter().enumerate() {
            mock_engine
                .expect_cmd_argv()
                .with(predicate::eq(
                    i32::try_from(index).expect("a few arguments"),
                ))
                .return_const(Some((*argument).to_string()));
        }
    }

    #[test]
    fn command_line_quotes_empty_arguments_and_those_with_whitespace() {
        let arguments = ["map", "thunderstruck", "", "two words"].map(String::from);

        assert_eq!(
            command_line(&arguments),
            "map thunderstruck \"\" \"two words\""
        );
    }

    #[test]
    fn command_line_quotes_arguments_that_would_start_a_comment() {
        let arguments = ["map", "a//b", "c/*d", "e/f"].map(String::from);

        assert_eq!(command_line(&arguments), "map \"a//b\" \"c/*d\" e/f");
    }

    #[test]
    #[serial]
    fn sv_map_f_with_no_main_engine() {
        shinqlx_sv_map_f();
    }

    #[test]
    #[serial]
    fn sv_map_f_tells_the_plugins_and_runs_the_map_command() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map", "thunderstruck", "ffa"]);
                mock_engine
                    .expect_cmd_tokenizestring()
                    .with(predicate::eq("map thunderstruck ffa"))
                    .times(1);
                mock_engine.expect_map_command().times(1);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });

        assert_eq!(
            events.events(),
            [GameEvent::MapChangeAttempt {
                mapname: "thunderstruck".into(),
                factory: Some("ffa".into()),
            }]
        );
    }

    #[test]
    #[serial]
    fn sv_map_f_without_factory_tells_the_plugins_no_factory() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["devmap", "thunderstruck"]);
                mock_engine
                    .expect_cmd_tokenizestring()
                    .with(predicate::eq("devmap thunderstruck"))
                    .times(1);
                mock_engine.expect_map_command().times(1);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });

        assert_eq!(
            events.events(),
            [GameEvent::MapChangeAttempt {
                mapname: "thunderstruck".into(),
                factory: None,
            }]
        );
    }

    #[test]
    #[serial]
    fn sv_map_f_does_not_run_the_map_command_when_the_plugins_refuse() {
        let events = MemoryGameEvents::default().refusing_map_changes();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map", "thunderstruck"]);
                mock_engine.expect_cmd_tokenizestring().times(0);
                mock_engine.expect_map_command().times(0);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });

        assert_eq!(events.events().len(), 1);
    }

    fn publish_catalog_of_a_cold_map() {
        use crate::maps::model::{MapInfo, MapSource};
        use crate::maps::scan::Snapshot;
        use crate::maps::store;

        let mut snapshot = Snapshot::default();
        let cold = MapInfo::assemble(
            "coldmap",
            None,
            Vec::new(),
            vec![MapSource::from_found_in(
                "/srv/qlds/steamapps/workshop/content/282440/200/cold.pk3",
                "/nowhere",
            )],
        );
        snapshot.catalog.insert(cold.key(), cold);
        store::publish(snapshot);
        let _ = store::take_publication();
    }

    #[test]
    #[serial]
    fn sv_map_f_refuses_a_map_whose_item_is_not_mounted() {
        publish_catalog_of_a_cold_map();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map", "COLDMAP"]);
                mock_engine.expect_cmd_tokenizestring().times(0);
                mock_engine.expect_map_command().times(0);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });

        assert_eq!(events.events().len(), 1);
        assert_eq!(
            console.printed(),
            [
                "The map COLDMAP is not available, its workshop item 200 is not mounted. The map is not changed.\n"
            ]
        );
    }

    #[test]
    #[serial]
    fn sv_map_f_runs_the_map_command_once_the_item_is_mounted() {
        publish_catalog_of_a_cold_map();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100, 200]));
        let _events = replace_game_events(MemoryGameEvents::default());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map", "coldmap"]);
                mock_engine.expect_cmd_tokenizestring().times(1);
                mock_engine.expect_map_command().times(1);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });
    }

    #[test]
    #[serial]
    fn sv_map_f_leaves_a_map_that_the_catalog_does_not_know_to_the_engine() {
        publish_catalog_of_a_cold_map();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));
        let _events = replace_game_events(MemoryGameEvents::default());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map", "nowhere"]);
                mock_engine.expect_cmd_tokenizestring().times(1);
                mock_engine.expect_map_command().times(1);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });
    }

    #[test]
    #[serial]
    fn g_runframe_tells_the_plugins_once_that_a_scan_has_finished() {
        publish_catalog_of_a_cold_map();
        crate::maps::store::publish(crate::maps::scan::Snapshot::default());
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_max_clients(0)
            .configure(|mock_engine| {
                mock_engine.expect_run_frame().times(2);
            })
            .run(|| {
                shinqlx_g_runframe(1);
                shinqlx_g_runframe(2);
            });

        assert_eq!(
            events.events(),
            [
                GameEvent::StatsFeed,
                GameEvent::CatalogReady,
                GameEvent::Frame,
                GameEvent::StatsFeed,
                GameEvent::Frame,
            ]
        );
    }

    #[test]
    #[serial]
    fn sv_map_f_without_arguments_runs_the_map_command_without_telling_the_plugins() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                expect_command_line(mock_engine, &["map"]);
                mock_engine.expect_cmd_tokenizestring().times(0);
                mock_engine.expect_map_command().times(1);
            })
            .run(|| {
                shinqlx_sv_map_f();
            });

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn g_runframe_with_no_main_engine() {
        shinqlx_g_runframe(42);
    }

    #[test]
    #[serial]
    fn g_runframe_forwards_to_python() {
        let _ = crate::maps::store::take_publication();
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_max_clients(0)
            .configure(|mock_engine| {
                mock_engine
                    .expect_run_frame()
                    .with(predicate::eq(42))
                    .times(1);
            })
            .run(|| {
                shinqlx_g_runframe(42);
            });

        assert_eq!(events.events(), [GameEvent::StatsFeed, GameEvent::Frame]);
    }

    #[test]
    fn grown_objectives_names_the_counters_that_grew() {
        let grown = grown_objectives([1, 0, 2, 5, 0, 7], [1, 1, 3, 4, 0, 9]).collect::<Vec<_>>();

        assert_eq!(
            grown,
            vec![("return", 1), ("assist", 3), ("frag_carrier", 9)]
        );
    }

    #[test]
    #[serial]
    fn g_runframe_does_not_look_at_objectives_when_nobody_listens() {
        events::set_event_listened_to(EventName::Objective, false);
        events::configure_no_debug_events("objective");
        reset_objective_tracking();
        let _ = crate::maps::store::take_publication();
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_run_frame().times(1);
                mock_engine.expect_get_max_clients().times(0);
            })
            .run(|| shinqlx_g_runframe(1));
        events::configure_no_debug_events(&events::default_no_debug_events());

        assert_eq!(events.events(), [GameEvent::StatsFeed, GameEvent::Frame]);
    }

    #[test]
    #[serial]
    fn g_runframe_reports_the_objectives_that_grew_after_the_first_look() {
        static CAPTURES: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(2);

        reset_objective_tracking();
        let _ = crate::maps::store::take_publication();
        CAPTURES.store(2, Ordering::Relaxed);
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity.expect_get_game_client().returning(|| {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client
                    .expect_get_connection_state()
                    .return_const(clientConnected_t::CON_CONNECTED);
                mock_game_client
                    .expect_get_objective_counters()
                    .returning(|| [CAPTURES.load(Ordering::Relaxed), 0, 0, 0, 0, 0]);
                Ok(mock_game_client)
            });
            mock_gentity
        });
        MockEngineBuilder::default()
            .with_max_clients(1)
            .configure(|mock_engine| {
                mock_engine.expect_run_frame().times(3);
            })
            .run(|| {
                events::set_event_listened_to(EventName::Objective, true);
                shinqlx_g_runframe(1);
                shinqlx_g_runframe(2);
                CAPTURES.store(3, Ordering::Relaxed);
                shinqlx_g_runframe(3);
            });
        events::set_event_listened_to(EventName::Objective, false);

        assert_eq!(
            events.events(),
            [
                GameEvent::StatsFeed,
                GameEvent::Frame,
                GameEvent::StatsFeed,
                GameEvent::Frame,
                GameEvent::Objective {
                    client_id: 0,
                    kind: "capture".to_owned(),
                    count: 3
                },
                GameEvent::StatsFeed,
                GameEvent::Frame
            ]
        );
    }

    #[test]
    #[serial]
    fn client_connect_with_no_main_engine() {
        let result = shinqlx_client_connect(42, qboolean::qfalse, qboolean::qfalse);
        assert!(result.is_null());
    }

    #[test]
    #[serial]
    fn client_connect_not_first_time_client() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_client_connect()
                    .with(
                        predicate::eq(42),
                        predicate::eq(false),
                        predicate::eq(false),
                    )
                    .returning(|_client_num, _first_time, _is_bot| c"".as_ptr().cast_mut())
                    .times(1);
            })
            .run(|| {
                shinqlx_client_connect(42, qboolean::qfalse, qboolean::qfalse);
            });
    }

    #[rstest]
    #[serial]
    fn client_connect_first_time_client_dispatcher_returns_none() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_client_connect()
                    .with(predicate::eq(42), predicate::eq(true), predicate::eq(false))
                    .returning(|_client_num, _first_time, _is_bot| c"".as_ptr().cast_mut())
                    .times(1);
            })
            .run(|| {
                shinqlx_client_connect(42, qboolean::qtrue, qboolean::qfalse);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientConnect {
                client_id: 42,
                is_bot: false
            }]
        );
    }

    #[rstest]
    #[serial]
    fn client_connect_first_time_client_dispatcher_returns_string() {
        let events =
            MemoryGameEvents::default().refusing_connections("you are banned from this server");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_connect().times(0);
            })
            .run(|| {
                let result = shinqlx_client_connect(42, qboolean::qtrue, qboolean::qfalse);
                assert_eq!(
                    // SAFETY: the mocked engine call passes a valid, NUL-terminated C string.
                    unsafe { CStr::from_ptr(result) },
                    c"you are banned from this server"
                );
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientConnect {
                client_id: 42,
                is_bot: false
            }]
        );
    }

    #[rstest]
    #[serial]
    fn client_connect_first_time_client_dispatcher_returns_some_for_bot() {
        let events = MemoryGameEvents::default().refusing_connections("we don't like bots here");
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_client_connect()
                    .with(predicate::eq(42), predicate::eq(true), predicate::eq(true))
                    .returning(|_client_num, _first_time, _is_bot| c"".as_ptr().cast_mut())
                    .times(1);
            })
            .run(|| {
                shinqlx_client_connect(42, qboolean::qtrue, qboolean::qtrue);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ClientConnect {
                client_id: 42,
                is_bot: true
            }]
        );
    }

    #[test]
    #[serial]
    fn client_spawn_with_no_main_engine() {
        let mut mock_entity = MockGameEntity::new();
        shinqlx_client_spawn(mock_entity.borrow_mut());
    }

    #[test]
    #[serial]
    fn client_spawn_forwards_to_ql_and_python() {
        let mut mock_entity = MockGameEntity::new();
        mock_entity.expect_get_entity_id().return_const(42).times(1);
        mock_entity.expect_is_linked().return_const(false);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let _cvars = replace_cvars(MemoryCvars::default());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_spawn().times(1);
            })
            .run(|| {
                shinqlx_client_spawn(mock_entity.borrow_mut());
            });

        assert_eq!(events.events(), [GameEvent::ClientSpawn(42)]);
    }

    #[rstest]
    #[case::linked_player(true, None, 1)]
    #[case::player_not_in_the_world(false, None, 0)]
    #[case::switched_on_explicitly(true, Some("1"), 1)]
    #[case::switched_off(true, Some("0"), 0)]
    #[serial]
    fn client_spawn_takes_a_linked_player_out_of_the_world_first(
        #[case] linked: bool,
        #[case] cvar: Option<&str>,
        #[case] unlinks: usize,
    ) {
        let mut mock_entity = MockGameEntity::new();
        mock_entity.expect_get_entity_id().return_const(42);
        mock_entity.expect_is_linked().return_const(linked);
        mock_entity
            .expect_unlink()
            .return_const(true)
            .times(unlinks);

        let _events = replace_game_events(MemoryGameEvents::default());
        let _cvars = replace_cvars(
            cvar.into_iter()
                .fold(MemoryCvars::default(), |cvars, value| {
                    cvars.with("qlx_spawnUnlink", value)
                }),
        );

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_spawn().times(1);
            })
            .run(|| {
                shinqlx_client_spawn(mock_entity.borrow_mut());
            });
    }

    #[test]
    #[serial]
    fn kamikaze_start_for_non_game_client() {
        let mut gentity = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_gentity
                .expect_get_activator()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_gentity.expect_start_kamikaze().times(1);
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        shinqlx_g_startkamikaze(gentity.borrow_mut() as *mut gentity_t);

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn kamikaze_start_for_existing_game_client_removes_kamikaze_flag() {
        let mut gentity = GEntityBuilder::default()
            .build()
            .expect("this should not happen");
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().returning(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity
                .expect_get_game_client()
                .times(1)
                .return_once(|| {
                    let mut mock_game_client = MockGameClient::new();
                    mock_game_client.expect_get_client_num().return_const(42);
                    Ok(mock_game_client)
                });
            mock_gentity
                .expect_get_game_client()
                .times(1)
                .return_once(|| {
                    let mut mock_game_client = MockGameClient::new();
                    mock_game_client.expect_remove_kamikaze_flag();
                    Ok(mock_game_client)
                });
            mock_gentity
                .expect_get_game_client()
                .times(1)
                .return_once(|| Ok(MockGameClient::new()));
            mock_gentity.expect_start_kamikaze().times(1);
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        shinqlx_g_startkamikaze(gentity.borrow_mut() as *mut gentity_t);

        assert_eq!(
            events.events(),
            [
                GameEvent::KamikazeUse(42),
                GameEvent::KamikazeExplode {
                    client_id: 42,
                    is_used_on_demand: true
                }
            ]
        );
    }

    #[test]
    #[serial]
    fn kamikaze_start_for_activator_use() {
        let mut gentity = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().return_once(|_| {
            let mut mock_gentity = MockGameEntity::new();
            mock_gentity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_gentity.expect_get_activator().return_once(|| {
                let mut mock_activator = MockActivator::new();
                mock_activator.expect_get_owner_num().return_const(42);
                Ok(mock_activator)
            });
            mock_gentity.expect_start_kamikaze().times(1);
            Ok(mock_gentity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        shinqlx_g_startkamikaze(gentity.borrow_mut() as *mut gentity_t);

        assert_eq!(
            events.events(),
            [GameEvent::KamikazeExplode {
                client_id: 42,
                is_used_on_demand: false
            }]
        );
    }

    #[test]
    #[serial]
    fn g_damage_with_no_main_engine() {
        shinqlx_g_damage(
            ptr::null_mut() as *mut gentity_t,
            ptr::null_mut() as *mut gentity_t,
            ptr::null_mut() as *mut gentity_t,
            ptr::null_mut() as *mut vec3_t,
            ptr::null_mut() as *mut vec3_t,
            0,
            0,
            0,
        );
    }

    #[rstest]
    #[serial]
    fn g_damage_for_null_target_is_not_forwarded() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .return_once(|_| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_register_damage()
                    .withf(
                        |&target,
                         &inflictor,
                         &attacker,
                         &dir,
                         &pos,
                         &damage,
                         &dflags,
                         &means_of_death| {
                            target.is_null()
                                && inflictor.is_null()
                                && attacker.is_null()
                                && pos.is_null()
                                && dir.is_null()
                                && damage == 0
                                && dflags == 0
                                && means_of_death == 0
                        },
                    )
                    .times(1);
            })
            .run(|| {
                shinqlx_g_damage(
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut vec3_t,
                    ptr::null_mut() as *mut vec3_t,
                    0,
                    0,
                    0,
                );
            });

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    fn g_damage_for_null_attacker() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .return_once(|_| {
                let mut mock_gentity = MockGameEntity::new();
                mock_gentity.expect_get_entity_id().return_const(42);
                Ok(mock_gentity)
            })
            .times(1);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let expected_event = GameEvent::Damage {
            target_client_id: 42,
            attacker_client_id: None,
            damage: 666,
            dflags: 0,
            means_of_death: 0,
        };

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_register_damage()
                    .withf(
                        |&target,
                         &inflictor,
                         &attacker,
                         &dir,
                         &pos,
                         &damage,
                         &dflags,
                         &means_of_death| {
                            target.is_null()
                                && inflictor.is_null()
                                && attacker.is_null()
                                && pos.is_null()
                                && dir.is_null()
                                && damage == 666
                                && dflags == 0
                                && means_of_death == 0
                        },
                    )
                    .times(1);
            })
            .run(|| {
                shinqlx_g_damage(
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut vec3_t,
                    ptr::null_mut() as *mut vec3_t,
                    666,
                    0,
                    0,
                );
            });

        assert_eq!(events.events(), [expected_event]);
    }

    #[rstest]
    #[serial]
    fn g_damage_for_non_null_attacker_try_from_returns_err() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .return_once(|_| {
                let mut mock_gentity = MockGameEntity::new();
                mock_gentity.expect_get_entity_id().return_const(42);
                Ok(mock_gentity)
            })
            .times(1);
        try_from_ctx
            .expect()
            .return_once(|_| Err(QuakeLiveEngineError::MainEngineNotInitialized))
            .times(1);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let expected_event = GameEvent::Damage {
            target_client_id: 42,
            attacker_client_id: None,
            damage: 666,
            dflags: 16,
            means_of_death: 7,
        };

        let mut attacker = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_register_damage()
                    .withf(
                        |&target,
                         &inflictor,
                         &attacker,
                         &dir,
                         &pos,
                         &damage,
                         &dflags,
                         &means_of_death| {
                            target.is_null()
                                && inflictor.is_null()
                                && !attacker.is_null()
                                && pos.is_null()
                                && dir.is_null()
                                && damage == 666
                                && dflags == 16
                                && means_of_death == 7
                        },
                    )
                    .times(1);
            })
            .run(|| {
                shinqlx_g_damage(
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    attacker.borrow_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut vec3_t,
                    ptr::null_mut() as *mut vec3_t,
                    666,
                    16,
                    7,
                );
            });

        assert_eq!(events.events(), [expected_event]);
    }

    #[rstest]
    #[serial]
    fn g_damage_for_non_null_attacker_try_from_returns_ok() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .return_once(|_| {
                let mut mock_gentity = MockGameEntity::new();
                mock_gentity.expect_get_entity_id().return_const(42);
                Ok(mock_gentity)
            })
            .times(1);
        try_from_ctx
            .expect()
            .return_once(|_| {
                let mut gentity = MockGameEntity::new();
                gentity.expect_get_entity_id().return_const(21);
                Ok(gentity)
            })
            .times(1);

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let expected_event = GameEvent::Damage {
            target_client_id: 42,
            attacker_client_id: Some(21),
            damage: 50,
            dflags: 4,
            means_of_death: 2,
        };

        let mut attacker = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_register_damage()
                    .withf(
                        |&target,
                         &inflictor,
                         &attacker,
                         &dir,
                         &pos,
                         &damage,
                         &dflags,
                         &means_of_death| {
                            target.is_null()
                                && inflictor.is_null()
                                && !attacker.is_null()
                                && pos.is_null()
                                && dir.is_null()
                                && damage == 50
                                && dflags == 4
                                && means_of_death == 2
                        },
                    )
                    .times(1);
            })
            .run(|| {
                shinqlx_g_damage(
                    ptr::null_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut gentity_t,
                    attacker.borrow_mut() as *mut gentity_t,
                    ptr::null_mut() as *mut vec3_t,
                    ptr::null_mut() as *mut vec3_t,
                    50,
                    4,
                    2,
                );
            });

        assert_eq!(events.events(), [expected_event]);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn com_printf_formats_the_variable_arguments() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        // SAFETY: the format and its variadic arguments match, the strings are NUL-terminated.
        unsafe {
            ShiNQlx_Com_Printf(c"Hello %d %s".as_ptr(), 42 as c_int, c"world".as_ptr());
        }

        assert_eq!(console.printed(), ["Hello 42 world"]);
        assert_eq!(
            events.events(),
            [GameEvent::ConsolePrint("Hello 42 world".to_owned())]
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn com_printf_with_empty_message_is_not_forwarded() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        // SAFETY: the format is a NUL-terminated string without conversions.
        unsafe {
            ShiNQlx_Com_Printf(c"".as_ptr());
        }

        assert_eq!(console.printed(), Vec::<String>::new());

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn send_server_command_formats_arguments_for_null_client() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_none() && cmd == "cp 7", 1)
            // SAFETY: the format and its variadic argument match, a null client is allowed.
            .run(|| unsafe {
                ShiNQlx_SV_SendServerCommand(ptr::null_mut(), c"cp %d".as_ptr(), 7 as c_int);
            });

        assert_eq!(
            events.events(),
            [GameEvent::ServerCommand {
                client_id: None,
                command: "cp 7".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn send_server_command_formats_arguments_for_valid_client() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_has_gentity()
            .return_const(false)
            .times(1);
        #[cfg(feature = "demo-recording")]
        mock_client.expect_get_client_id().return_const(42).times(1);
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_some() && cmd == "print hi", 1)
            // SAFETY: the format and its variadic arguments match, the client is valid.
            .run(|| unsafe {
                ShiNQlx_SV_SendServerCommand(
                    client.borrow_mut(),
                    c"print %s".as_ptr(),
                    c"hi".as_ptr(),
                );
            });
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn send_server_command_for_invalid_client_is_not_forwarded() {
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Err(QuakeLiveEngineError::NullPointerPassed));

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            // SAFETY: the format is a NUL-terminated string without conversions, the client is valid.
            .run(|| unsafe {
                ShiNQlx_SV_SendServerCommand(client.borrow_mut(), c"print hi".as_ptr());
            });
    }

    #[test]
    #[serial]
    fn send_server_command_with_empty_cmd_is_not_forwarded() {
        MockEngineBuilder::default()
            .with_send_server_command(|_client, _cmd| true, 0)
            .run(|| {
                shinqlx_send_server_command(None, "");
            });
    }

    #[test]
    #[serial]
    fn execute_client_command_with_empty_cmd_is_not_forwarded() {
        MockEngineBuilder::default()
            .with_execute_client_command(|_client, _cmd, _client_ok| true, 0)
            .run(|| {
                shinqlx_execute_client_command(None, "", true);
            });
    }

    #[test]
    #[serial]
    fn sv_executeclientcommand_forwards_valid_client() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_has_gentity()
            .return_const(false)
            .times(1);
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .with_execute_client_command(
                |client, cmd, &client_ok| client.is_some() && cmd == "cp asdf" && client_ok.into(),
                1,
            )
            .run(|| {
                shinqlx_sv_executeclientcommand(
                    client.borrow_mut(),
                    c"cp asdf".as_ptr(),
                    qboolean::qtrue,
                );
            });
    }

    #[test]
    #[serial]
    fn sys_setmoduleoffset_for_unknown_module_still_sets_the_offset() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_module_offset()
                    .withf(|module_name, _offset| module_name == "other")
                    .times(1);
                mock_engine
                    .expect_initialize_vm()
                    .returning(|_offset| Ok(()))
                    .times(1);
            })
            .run(|| {
                shinqlx_sys_setmoduleoffset(c"other".as_ptr().cast_mut(), dummy_function);
            });
    }

    #[rstest]
    #[serial]
    fn sv_set_configstring_with_null_value_uses_empty_string() {
        let events = MemoryGameEvents::default().swallowing_configstrings();
        let _events = replace_game_events(events.clone());

        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_sv_setconfigstring(42 as c_int, ptr::null());

        assert_eq!(configstrings.get(42), Ok(String::new()));
        assert_eq!(
            events.events(),
            [GameEvent::SetConfigstring {
                index: 42,
                value: String::new()
            }]
        );
    }

    #[rstest]
    #[serial]
    fn sv_set_configstring_with_negative_index_is_ignored() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        shinqlx_sv_setconfigstring(-1 as c_int, c"value".as_ptr());

        assert_eq!(configstrings.get(0), Ok(String::new()));
    }

    #[test]
    #[serial]
    fn sv_dropclient_dispatches_and_disconnects_valid_client() {
        let mut mock_client = MockClient::new();
        mock_client.expect_get_client_id().return_const(42);
        mock_client
            .expect_disconnect()
            .with(predicate::eq("bye"))
            .times(1);
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .return_once_st(|_| Ok(mock_client));

        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");

        shinqlx_sv_dropclient(client.borrow_mut(), c"bye".as_ptr());

        assert_eq!(
            events.events(),
            [GameEvent::ClientDisconnect {
                client_id: 42,
                reason: "bye".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn sv_dropclient_of_an_invalid_client_does_nothing() {
        let client_try_from_ctx = MockClient::try_from_context();
        client_try_from_ctx
            .expect()
            .returning(|_| Err(QuakeLiveEngineError::NullPointerPassed));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        shinqlx_sv_dropclient(ptr::null_mut(), c"bye".as_ptr());

        assert_eq!(events.events(), []);
    }

    fn query_address(type_: netadrtype_t) -> netadr_t {
        NetadrBuilder::default()
            .type_(type_)
            .ip([192, 0, 2, 7])
            .build()
            .expect("this should not happen")
    }

    const A2S_INFO: &[u8] = b"\xff\xff\xff\xffTSource Engine Query\0";

    fn packet_buffer(payload: &[u8], maxsize: usize) -> msg_t {
        msg_t {
            overflowed: qboolean::qfalse,
            oob: qboolean::qfalse,
            data: payload.as_ptr().cast_mut(),
            maxsize: maxsize as c_int,
            cursize: payload.len() as c_int,
            readcount: 0,
            bit: 0,
        }
    }

    fn send_buffers(from: *const netadr_t, buffer: &msg_t, packets: usize) -> Vec<c_int> {
        let msg = ptr::from_ref(buffer);
        (0..packets)
            .map(|_| shinqlx_sv_handlesteampacket(from, msg))
            .collect()
    }

    fn send_packets(from: *const netadr_t, payload: &[u8], packets: usize) -> Vec<c_int> {
        send_buffers(from, &packet_buffer(payload, payload.len()), packets)
    }

    fn send_query_packets(from: *const netadr_t, packets: usize) -> Vec<c_int> {
        send_packets(from, A2S_INFO, packets)
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_forwards_packets_within_the_burst() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10);
            })
            .run(|| {
                assert_eq!(send_query_packets(&address, 10), vec![0; 10]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_drops_packets_above_the_burst_without_calling_steam() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10);
            })
            .run(|| {
                let results = send_query_packets(&address, 12);

                assert_eq!(results, [vec![0; 10], vec![1; 2]].concat());
            });
    }

    #[rstest]
    #[case::info(b"\xff\xff\xff\xffTSource Engine Query\0".as_slice())]
    #[case::player(b"\xff\xff\xff\xffU\xff\xff\xff\xff".as_slice())]
    #[serial]
    fn sv_handlesteampacket_limits_every_query_opcode(#[case] payload: &[u8]) {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10);
            })
            .run(|| {
                let results = send_packets(&address, payload, 11);

                assert_eq!(results, [vec![0; 10], vec![1]].concat());
            });
    }

    #[rstest]
    #[case::other_opcode(b"\xff\xff\xff\xffW\xff\xff\xff\xff".as_slice())]
    #[case::quake_connectionless(b"\xff\xff\xff\xffgetchallenge\0".as_slice())]
    #[case::missing_header(b"TSource Engine Query\0".as_slice())]
    #[case::header_only(b"\xff\xff\xff\xff".as_slice())]
    #[case::too_short(b"\xff".as_slice())]
    #[serial]
    fn sv_handlesteampacket_forwards_packets_that_are_no_queries_unlimited(#[case] payload: &[u8]) {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(30);
            })
            .run(|| {
                assert_eq!(send_packets(&address, payload, 30), vec![0; 30]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_forwards_packets_without_message_unlimited() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(30);
            })
            .run(|| {
                let results: Vec<c_int> = (0..30)
                    .map(|_| shinqlx_sv_handlesteampacket(&address, ptr::null()))
                    .collect();

                assert_eq!(results, vec![0; 30]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_does_not_trust_messages_larger_than_their_buffer() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let buffer = packet_buffer(A2S_INFO, 4);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(30);
            })
            .run(|| {
                let results = send_buffers(&address, &buffer, 30);

                assert_eq!(results, vec![0; 30]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_does_not_count_other_packets_against_the_query_limit() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10 + 50);
            })
            .run(|| {
                send_packets(&address, b"\xff\xff\xff\xffW\xff\xff\xff\xff", 50);

                assert_eq!(send_query_packets(&address, 10), vec![0; 10]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_does_not_limit_other_address_types() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_LOOPBACK);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(20);
            })
            .run(|| {
                assert_eq!(send_query_packets(&address, 20), vec![0; 20]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_forwards_packets_without_source_address() {
        query_rate_limiter::reset_query_gates();

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(true)
                    .times(1);
            })
            .run(|| {
                assert_eq!(send_query_packets(ptr::null(), 1), vec![1]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_applies_the_limits_from_the_cvars() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let mut burst_cvar = CVarBuilder::default()
            .string(c"2".as_ptr().cast_mut())
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .with_find_cvar(
                |_| true,
                move |name| {
                    (name == "qlx_steamQueryBurst")
                        .then(|| CVar::try_from(burst_cvar.borrow_mut() as *mut cvar_t).ok())
                        .flatten()
                },
                1..,
            )
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(2);
            })
            .run(|| {
                let results = send_query_packets(&address, 4);

                assert_eq!(results, vec![0, 0, 1, 1]);
            });
    }

    const A2S_RULES: &[u8] = b"\xff\xff\xff\xffV\xff\xff\xff\xff";

    fn drop_rules_cvar(value: c_int) -> cvar_t {
        CVarBuilder::default()
            .integer(value)
            .build()
            .expect("this should not happen")
    }

    #[rstest]
    #[case(1, vec![1; 3], 0)]
    #[case(0, vec![0, 0, 1], 2)]
    #[serial]
    fn sv_handlesteampacket_drops_rules_queries_only_while_the_cvar_is_set(
        #[case] cvar_value: c_int,
        #[case] expected: Vec<c_int>,
        #[case] forwarded: usize,
    ) {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let mut drop_rules = drop_rules_cvar(cvar_value);

        MockEngineBuilder::default()
            .with_find_cvar(
                |_| true,
                move |name| {
                    (name == "qlx_steamQueryDropRules")
                        .then(|| CVar::try_from(drop_rules.borrow_mut() as *mut cvar_t).ok())
                        .flatten()
                },
                1..,
            )
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(forwarded);
            })
            .run(|| {
                assert_eq!(send_packets(&address, A2S_RULES, 3), expected);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_forwards_info_queries_while_rules_queries_are_dropped() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let mut drop_rules = drop_rules_cvar(1);

        MockEngineBuilder::default()
            .with_find_cvar(
                |_| true,
                move |name| {
                    (name == "qlx_steamQueryDropRules")
                        .then(|| CVar::try_from(drop_rules.borrow_mut() as *mut cvar_t).ok())
                        .flatten()
                },
                1..,
            )
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(2);
            })
            .run(|| {
                assert_eq!(send_query_packets(&address, 2), vec![0, 0]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_lets_one_complete_rules_query_pass_and_limits_more() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(2);
            })
            .run(|| {
                assert_eq!(send_packets(&address, A2S_RULES, 4), vec![0, 0, 1, 1]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_does_not_charge_dropped_rules_queries_to_the_query_limit() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10);
            })
            .run(|| {
                assert_eq!(
                    send_packets(&address, A2S_RULES, 20),
                    [vec![0; 2], vec![1; 18]].concat()
                );
                assert_eq!(send_query_packets(&address, 8), vec![0; 8]);
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_applies_the_general_limit_when_the_rules_limits_are_off() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let mut zero_cvar = CVarBuilder::default()
            .string(c"0".as_ptr().cast_mut())
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .with_find_cvar(
                |_| true,
                move |name| {
                    ["qlx_steamQueryRulesRate", "qlx_steamQueryRulesGlobalRate"]
                        .contains(&name)
                        .then(|| CVar::try_from(zero_cvar.borrow_mut() as *mut cvar_t).ok())
                        .flatten()
                },
                1..,
            )
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(10);
            })
            .run(|| {
                assert_eq!(
                    send_packets(&address, A2S_RULES, 12),
                    [vec![0; 10], vec![1; 2]].concat()
                );
            });
    }

    #[test]
    #[serial]
    fn sv_handlesteampacket_does_not_trust_messages_with_negative_size() {
        query_rate_limiter::reset_query_gates();
        let address = query_address(netadrtype_t::NA_IP);
        let buffer = msg_t {
            cursize: -1,
            ..packet_buffer(A2S_INFO, A2S_INFO.len())
        };

        MockEngineBuilder::default()
            .with_find_cvar(|_| true, |_| None, 0..)
            .configure(|mock_engine| {
                mock_engine
                    .expect_handle_steam_packet()
                    .return_const(false)
                    .times(30);
            })
            .run(|| {
                assert_eq!(send_buffers(&address, &buffer, 30), vec![0; 30]);
            });
    }

    #[test]
    #[serial]
    fn sv_spawnserver_with_empty_server_name_is_ignored() {
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_spawn_server().times(0);
            })
            .run(|| {
                shinqlx_sv_spawnserver(c"".as_ptr().cast_mut(), qboolean::qfalse);
            });

        assert_eq!(events.events(), []);
    }

    #[test]
    #[serial]
    fn clientspawn_forwards_valid_entity() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx.expect().return_once_st(|_| {
            let mut mock_entity = MockGameEntity::new();
            mock_entity.expect_get_entity_id().return_const(42);
            mock_entity.expect_is_linked().return_const(false);
            Ok(mock_entity)
        });
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());
        let _cvars = replace_cvars(MemoryCvars::default());

        let mut gentity = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine.expect_client_spawn().times(1);
            })
            .run(|| {
                shinqlx_clientspawn(gentity.borrow_mut() as *mut gentity_t);
            });
    }

    #[test]
    #[serial]
    fn kamikaze_start_for_invalid_entity_is_ignored() {
        let try_from_ctx = MockGameEntity::try_from_context();
        try_from_ctx
            .expect()
            .return_once_st(|_| Err(QuakeLiveEngineError::NullPointerPassed));
        let events = MemoryGameEvents::default();
        let _events = replace_game_events(events.clone());

        let mut gentity = GEntityBuilder::default()
            .build()
            .expect("this should not happen");

        shinqlx_g_startkamikaze(gentity.borrow_mut() as *mut gentity_t);

        assert_eq!(events.events(), []);
    }
}
