use alloc::borrow::Cow;
use core::hint::cold_path;
use core::sync::atomic::Ordering;

use pyo3::types::{PyBool, PyString};

use super::events_enum::EventName;
use super::{events, stats_listener};
use crate::domain::game_events::{ChatScope, Team as DomainTeam, TeamChoice, UserinfoDecision};
use crate::python;
use crate::python::prelude::*;
use crate::python::{ALLOW_FREE_CLIENT, handle_frame};

pub(crate) fn client_command_dispatcher(client_id: i32, cmd: &str) -> Option<Cow<'_, str>> {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return Some(Cow::Borrowed(cmd));
    }

    Python::attach(|py| python::handle_client_command_outcome(py, client_id, cmd).into_text(cmd))
}

pub(crate) fn server_command_dispatcher(client_id: Option<i32>, cmd: &str) -> Option<Cow<'_, str>> {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return Some(Cow::Borrowed(cmd));
    }

    Python::attach(|py| {
        python::handle_server_command_outcome(py, client_id.unwrap_or(-1), cmd).into_text(cmd)
    })
}

pub(crate) fn frame_dispatcher() {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    let _ = Python::attach(handle_frame);
}

/// The reason to refuse a connection, if the handlers of the event gave one.
fn connection_refusal(result: &Bound<'_, PyAny>) -> Option<String> {
    match result.cast::<PyBool>() {
        Ok(py_bool) if !py_bool.is_true() => Some("You are banned from this server.".to_string()),
        _ => result
            .cast::<PyString>()
            .ok()
            .map(|py_string| py_string.to_string_lossy().into_owned()),
    }
}

pub(crate) fn client_connect_dispatcher(client_id: i32, is_bot: bool) -> Option<String> {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return None;
    }

    {
        let allowed_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);
        ALLOW_FREE_CLIENT.store(allowed_clients | (1 << client_id as u64), Ordering::Release);
    }

    let returned = Python::attach(|py| {
        connection_refusal(&python::handle_player_connect(py, client_id, is_bot).into_bound(py))
    });

    {
        let allowed_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);
        ALLOW_FREE_CLIENT.store(
            allowed_clients & !(1 << client_id as u64),
            Ordering::Release,
        );
    }

    returned
}

pub(crate) fn client_disconnect_dispatcher<T>(client_id: i32, reason: T)
where
    T: AsRef<str>,
{
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    {
        let allowed_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);
        ALLOW_FREE_CLIENT.store(allowed_clients | (1 << client_id as u64), Ordering::Release);
    }

    Python::attach(|py| {
        python::handle_player_disconnect(py, client_id, Some(reason.as_ref().to_string()))
    });

    {
        let allowed_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);
        ALLOW_FREE_CLIENT.store(
            allowed_clients & !(1 << client_id as u64),
            Ordering::Release,
        );
    }
}

pub(crate) fn client_loaded_dispatcher(client_id: i32) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_player_loaded(py, client_id));
}

pub(crate) fn new_game_dispatcher(restart: bool) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    let _ = Python::attach(|py| python::handle_new_game(py, restart));
}

pub(crate) fn chat_dispatcher(client_id: i32, scope: ChatScope, message: &str) -> bool {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| python::handle_chat(py, client_id, scope, message))
}

pub(crate) fn vote_called_dispatcher(client_id: i32, vote: &str, args: &str) -> bool {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| python::handle_vote_called(py, client_id, vote, args))
}

pub(crate) fn vote_dispatcher(client_id: i32, yes: bool) -> bool {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| python::handle_vote(py, client_id, yes))
}

pub(crate) fn team_switch_attempt_dispatcher(
    client_id: i32,
    current: DomainTeam,
    target: TeamChoice,
) -> bool {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| python::handle_team_switch_attempt(py, client_id, current, target))
}

pub(crate) fn userinfo_dispatcher(
    client_id: i32,
    changed: &[(String, String)],
) -> UserinfoDecision {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return UserinfoDecision::Keep;
    }

    Python::attach(|py| python::handle_userinfo_change(py, client_id, changed))
}

pub(crate) fn vote_started_dispatcher(caller: Option<i32>, vote: &str, args: &str) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_vote_started(py, caller, vote, args));
}

pub(crate) fn vote_ended_dispatcher(passed: bool) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_vote_ended(py, passed));
}

pub(crate) fn game_countdown_dispatcher() {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(python::handle_game_countdown);
}

pub(crate) fn round_countdown_dispatcher(round: i32) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_round_countdown(py, round));
}

pub(crate) fn round_start_dispatcher(round: i32) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_round_start(py, round));
}

pub(crate) fn map_dispatcher(mapname: &str, factory: &str) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_map(py, mapname, factory));
}

pub(crate) fn set_configstring_dispatcher<T>(index: T, value: &str) -> Option<Cow<'_, str>>
where
    T: Into<u32>,
{
    if !pyshinqlx_is_initialized() {
        cold_path();
        return Some(Cow::Borrowed(value));
    }

    Python::attach(|py| {
        python::handle_set_configstring_outcome(py, index.into(), value).into_text(value)
    })
}

pub(crate) fn rcon_dispatcher<T>(cmd: T)
where
    T: AsRef<str>,
{
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_rcon(py, cmd.as_ref()));
}

pub(crate) fn console_print_dispatcher(text: &str) -> Option<Cow<'_, str>> {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return Some(Cow::Borrowed(text));
    }

    Python::attach(|py| python::handle_console_print_outcome(py, text).into_text(text))
}

pub(crate) fn client_spawn_dispatcher(client_id: i32) {
    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_player_spawn(py, client_id));
}

pub(crate) fn kamikaze_use_dispatcher(client_id: i32) {
    if !events::event_wanted(EventName::KamikazeUse) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_kamikaze_use(py, client_id));
}

/// Hands the stats messages that the game module produced since the last frame to the plugins.
pub(crate) fn stats_feed_dispatcher() {
    let messages = crate::engine::qagame::stats_feed::take_pending();
    if messages.is_empty() {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        for message in &messages {
            stats_listener::handle_zmq_msg(py, message);
        }
    });
}

pub(crate) fn weapon_fired_dispatcher(client_id: i32, weapon: i32) {
    if !events::event_wanted(EventName::WeaponFired) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_weapon_fired(py, client_id, weapon);
    });
}

pub(crate) fn medal_dispatcher(client_id: i32, medal: &str, total: i32) {
    if !events::event_wanted(EventName::Medal) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_medal(py, client_id, medal, total);
    });
}

pub(crate) fn flag_status_dispatcher(team: i32, status: i32, carrier_id: Option<i32>) {
    if !events::event_wanted(EventName::FlagStatus) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_flag_status(py, team, status, carrier_id);
    });
}

pub(crate) fn objective_dispatcher(client_id: i32, kind: &str, count: i32) {
    if !events::event_wanted(EventName::Objective) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_objective(py, client_id, kind, count);
    });
}

pub(crate) fn cvar_changed_dispatcher(cvar_name: &str, old_value: &str, new_value: &str) {
    if !events::event_wanted(EventName::CvarChanged) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_cvar_changed(py, cvar_name, old_value, new_value);
    });
}

pub(crate) fn item_pickup_dispatcher(client_id: i32, entity_id: i32, classname: &str) {
    if !events::event_wanted(EventName::ItemPickup) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        let _ = python::handle_item_pickup(py, client_id, entity_id, classname);
    });
}

/// Whether the player may go on touching the item, `false` if a handler stopped the event.
pub(crate) fn item_touch_dispatcher(client_id: i32, entity_id: i32, classname: &str) -> bool {
    if !events::event_wanted(EventName::ItemTouch) {
        return true;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| {
        let result = python::handle_item_touch(py, client_id, entity_id, classname).into_bound(py);
        !result
            .cast::<PyBool>()
            .is_ok_and(|py_bool| !py_bool.is_true())
    })
}

/// Whether the engine may change the map, `false` if a handler stopped the event.
pub(crate) fn map_change_attempt_dispatcher(mapname: &str, factory: Option<&str>) -> bool {
    if !events::event_wanted(EventName::MapChangeAttempt) {
        return true;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return true;
    }

    Python::attach(|py| {
        let result = python::handle_map_change_attempt(py, mapname, factory).into_bound(py);
        !result
            .cast::<PyBool>()
            .is_ok_and(|py_bool| !py_bool.is_true())
    })
}

pub(crate) fn catalog_ready_dispatcher() {
    if !events::event_wanted(EventName::CatalogReady) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    let _ = Python::attach(python::handle_catalog_ready);
}

pub(crate) fn kamikaze_explode_dispatcher(client_id: i32, is_used_on_demand: bool) {
    if !events::event_wanted(EventName::KamikazeExplode) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| python::handle_kamikaze_explode(py, client_id, is_used_on_demand));
}

pub(crate) fn damage_dispatcher(
    target_client_id: i32,
    attacker_client_id: Option<i32>,
    damage: i32,
    dflags: i32,
    means_of_death: i32,
) {
    if !events::event_wanted(EventName::Damage) {
        return;
    }

    if !pyshinqlx_is_initialized() {
        cold_path();
        return;
    }

    Python::attach(|py| {
        python::handle_damage(
            py,
            target_client_id,
            attacker_client_id,
            damage,
            dflags,
            means_of_death,
        )
    });
}

#[cfg(test)]
mod pyshinqlx_dispatcher_tests {
    use alloc::borrow::Cow;
    use alloc::ffi::CString;
    use core::sync::atomic::Ordering;

    use pretty_assertions::assert_eq;
    use pyo3::PyTypeInfo;
    use pyo3::types::{PyModule, PyTuple};
    use rstest::rstest;

    use super::{
        client_command_dispatcher, client_connect_dispatcher, client_disconnect_dispatcher,
        client_loaded_dispatcher, client_spawn_dispatcher, connection_refusal,
        console_print_dispatcher, cvar_changed_dispatcher, damage_dispatcher,
        flag_status_dispatcher, frame_dispatcher, item_pickup_dispatcher, item_touch_dispatcher,
        kamikaze_explode_dispatcher, kamikaze_use_dispatcher, map_change_attempt_dispatcher,
        medal_dispatcher, new_game_dispatcher, objective_dispatcher, rcon_dispatcher,
        server_command_dispatcher, set_configstring_dispatcher, stats_feed_dispatcher,
        weapon_fired_dispatcher,
    };
    use crate::python::commands::CommandPriorities;
    use crate::python::events::{
        ClientCommandDispatcher, ConsolePrintDispatcher, CvarChangedDispatcher, DamageDispatcher,
        EventDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        EventDispatcherMethods, FlagStatusDispatcher, FrameEventDispatcher, ItemPickupDispatcher,
        ItemTouchDispatcher, KamikazeExplodeDispatcher, KamikazeUseDispatcher,
        MapChangeAttemptDispatcher, MedalDispatcher, NewGameDispatcher, ObjectiveDispatcher,
        PlayerDisconnectDispatcher, PlayerLoadedDispatcher, PlayerSpawnDispatcher,
        ServerCommandDispatcher, SetConfigstringDispatcher, WeaponFiredDispatcher,
    };
    use crate::python::events_enum::EventName;
    use crate::python::handlers::IS_FIRST_GAME;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::{ReplacedGlobal, capturing_hook};
    use crate::python::{COMMANDS, EVENT_DISPATCHERS};
    use crate::test_prelude::*;

    fn install<'py, D: PyTypeInfo>(
        py: Python<'py>,
        event: EventName,
        hook: &Bound<'py, PyAny>,
    ) -> Box<dyn core::any::Any> {
        let cvars = replace_cvars(MemoryCvars::default());
        let players = replace_players(
            MemoryPlayers::default()
                .with_client(7, 4, r"\name\Mynx", 42)
                .with_client(42, 4, r"\name\Hawk", 43),
        );
        let manager =
            Bound::new(py, EventDispatcherManager::default()).expect("a dispatcher manager");
        manager
            .add_dispatcher(&py.get_type::<D>())
            .expect("added the dispatcher");
        EVENT_DISPATCHERS.store(Some(manager.clone().unbind().into()));
        manager
            .get_item(event.as_str())
            .expect("registered")
            .cast::<EventDispatcher>()
            .expect("a dispatcher")
            .add_hook("test_plugin", hook, CommandPriorities::PRI_NORMAL as i32)
            .expect("hooked");
        Box::new((cvars, players))
    }

    fn hook_returning<'py>(py: Python<'py>, expression: &str) -> Bound<'py, PyAny> {
        let code = CString::new(format!(
            "import shinqlx\n\ndef hook(*args, **kwargs):\n    return {expression}\n"
        ))
        .expect("no NUL in the hook");
        PyModule::from_code(py, &code, c"", c"")
            .expect("the hook module")
            .getattr("hook")
            .expect("the hook")
    }

    /// Hooks the event with a recorder, runs `call` and checks how the plugins were told.
    ///
    /// `expected` is a Python tuple where `"_"` matches anything. Nothing must have reached the
    /// plugins when the scripting layer is not initialized.
    fn plugins_hear<D: PyTypeInfo>(
        event: EventName,
        initialized: bool,
        expected: &str,
        call: impl FnOnce(),
    ) {
        let _initialized = python_initialized(initialized);
        Python::attach(|py| {
            let recorder = capturing_hook(py);
            let _hooked = install::<D>(
                py,
                event,
                &recorder.getattr("hook").expect("the recorder hook"),
            );

            call();

            let recorded = recorder.getattr("_args").expect("recorded arguments");
            if initialized {
                let expected = CString::new(expected).expect("no NUL in the expectation");
                let expected = py
                    .eval(&expected, None, None)
                    .expect("a python expression")
                    .cast_into::<PyTuple>()
                    .expect("a tuple");
                recorder
                    .getattr("assert_called_with")
                    .expect("the assertion")
                    .call1(expected)
                    .expect("the plugins heard what was expected");
                assert_eq!(recorded.len().expect("a list"), 0);
            } else {
                assert_eq!(recorded.len().expect("a list"), 0);
            }
        });
    }

    #[test]
    #[serial]
    fn stats_feed_dispatcher_without_messages_does_not_touch_python() {
        let _ = crate::engine::qagame::stats_feed::take_pending();
        let _initialized = python_initialized(true);

        stats_feed_dispatcher();
    }

    #[test]
    #[serial]
    fn stats_feed_dispatcher_drops_messages_when_python_not_initiailized() {
        let _ = crate::engine::qagame::stats_feed::take_pending();
        crate::engine::qagame::stats_feed::queue_message("{}".to_string());
        let _initialized = python_initialized(false);

        stats_feed_dispatcher();

        assert!(crate::engine::qagame::stats_feed::take_pending().is_empty());
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn weapon_fired_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<WeaponFiredDispatcher>(
            EventName::WeaponFired,
            initialized,
            "('_', 5)",
            || weapon_fired_dispatcher(7, 5),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn item_pickup_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<ItemPickupDispatcher>(
            EventName::ItemPickup,
            initialized,
            "('_', 42, 'item_armor_body')",
            || item_pickup_dispatcher(7, 42, "item_armor_body"),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn medal_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<MedalDispatcher>(
            EventName::Medal,
            initialized,
            "('_', 'IMPRESSIVE', 2)",
            || medal_dispatcher(7, "IMPRESSIVE", 2),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flag_status_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<FlagStatusDispatcher>(
            EventName::FlagStatus,
            initialized,
            "('_', '_', '_')",
            || flag_status_dispatcher(1, 1, Some(7)),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn objective_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<ObjectiveDispatcher>(
            EventName::Objective,
            initialized,
            "('_', 'capture', 3)",
            || objective_dispatcher(7, "capture", 3),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cvar_changed_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<CvarChangedDispatcher>(
            EventName::CvarChanged,
            initialized,
            "('sv_hostname', 'old', 'new')",
            || cvar_changed_dispatcher("sv_hostname", "old", "new"),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_spawn_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<PlayerSpawnDispatcher>(
            EventName::PlayerSpawn,
            initialized,
            "('_',)",
            || client_spawn_dispatcher(7),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kamikaze_use_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<KamikazeUseDispatcher>(
            EventName::KamikazeUse,
            initialized,
            "('_',)",
            || kamikaze_use_dispatcher(7),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kamikaze_explode_dispatcher_tells_the_plugins(
        _pyshinqlx_setup: (),
        #[case] initialized: bool,
    ) {
        plugins_hear::<KamikazeExplodeDispatcher>(
            EventName::KamikazeExplode,
            initialized,
            "('_', True)",
            || kamikaze_explode_dispatcher(7, true),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn damage_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<DamageDispatcher>(
            EventName::Damage,
            initialized,
            "('_', '_', 50, 4, '_')",
            || damage_dispatcher(7, Some(42), 50, 4, 2),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_loaded_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<PlayerLoadedDispatcher>(
            EventName::PlayerLoaded,
            initialized,
            "('_',)",
            || client_loaded_dispatcher(7),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_disconnect_dispatcher_tells_the_plugins(
        _pyshinqlx_setup: (),
        #[case] initialized: bool,
    ) {
        plugins_hear::<PlayerDisconnectDispatcher>(
            EventName::PlayerDisconnect,
            initialized,
            "('_', 'ragequit')",
            || client_disconnect_dispatcher(7, "ragequit"),
        );
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn new_game_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        IS_FIRST_GAME.store(false, Ordering::Release);
        let _configstrings = replace_configstrings(MemoryConfigstrings::default());

        plugins_hear::<NewGameDispatcher>(EventName::NewGame, initialized, "()", || {
            new_game_dispatcher(true)
        });
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn frame_dispatcher_tells_the_plugins(_pyshinqlx_setup: (), #[case] initialized: bool) {
        plugins_hear::<FrameEventDispatcher>(EventName::Frame, initialized, "()", frame_dispatcher);
    }

    #[rstest]
    #[case("True", true)]
    #[case("shinqlx.RET_STOP_EVENT", false)]
    #[case("None", true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn item_touch_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: bool,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<ItemTouchDispatcher>(
                py,
                EventName::ItemTouch,
                &hook_returning(py, returned),
            );

            assert_eq!(item_touch_dispatcher(7, 42, "item_armor_body"), expected);
        });
    }

    #[test]
    #[serial]
    fn item_touch_dispatcher_lets_the_player_touch_when_python_not_initiailized() {
        let _initialized = python_initialized(false);

        assert!(item_touch_dispatcher(7, 42, "item_armor_body"));
    }

    #[rstest]
    #[case("True", true)]
    #[case("shinqlx.RET_STOP_EVENT", false)]
    #[case("None", true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn map_change_attempt_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: bool,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<MapChangeAttemptDispatcher>(
                py,
                EventName::MapChangeAttempt,
                &hook_returning(py, returned),
            );

            assert_eq!(
                map_change_attempt_dispatcher("thunderstruck", Some("ffa")),
                expected
            );
        });
    }

    #[test]
    #[serial]
    fn map_change_attempt_dispatcher_lets_the_map_change_pass_when_python_not_initialized() {
        let _initialized = python_initialized(false);

        assert!(map_change_attempt_dispatcher("thunderstruck", None));
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("True", Some("asdf"))]
    #[case("shinqlx.RET_STOP_EVENT", None)]
    #[case("None", Some("asdf"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_configstring_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<SetConfigstringDispatcher>(
                py,
                EventName::SetConfigstring,
                &hook_returning(py, returned),
            );

            let result = set_configstring_dispatcher(42u32, "asdf");

            assert_eq!(result.as_deref(), expected);
        });
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("True", Some("asdf"))]
    #[case("shinqlx.RET_STOP_EVENT", None)]
    #[case("None", Some("asdf"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn console_print_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<ConsolePrintDispatcher>(
                py,
                EventName::ConsolePrint,
                &hook_returning(py, returned),
            );

            let result = console_print_dispatcher("asdf");

            assert_eq!(result.as_deref(), expected);
        });
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("True", Some("asdf"))]
    #[case("shinqlx.RET_STOP_EVENT", None)]
    #[case("None", Some("asdf"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<ClientCommandDispatcher>(
                py,
                EventName::ClientCommand,
                &hook_returning(py, returned),
            );

            let result = client_command_dispatcher(7, "asdf");

            assert_eq!(result.as_deref(), expected);
        });
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("True", Some("asdf"))]
    #[case("shinqlx.RET_STOP_EVENT", None)]
    #[case("None", Some("asdf"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn server_command_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<ServerCommandDispatcher>(
                py,
                EventName::ServerCommand,
                &hook_returning(py, returned),
            );

            let result = server_command_dispatcher(Some(7), "asdf");

            assert_eq!(result.as_deref(), expected);
        });
    }

    #[test]
    #[serial]
    fn text_dispatchers_leave_the_text_alone_when_python_not_initiailized() {
        let _initialized = python_initialized(false);

        assert!(matches!(
            client_command_dispatcher(7, "asdf"),
            Some(Cow::Borrowed("asdf"))
        ));
        assert!(matches!(
            server_command_dispatcher(Some(7), "asdf"),
            Some(Cow::Borrowed("asdf"))
        ));
        assert!(matches!(
            set_configstring_dispatcher(42u32, "asdf"),
            Some(Cow::Borrowed("asdf"))
        ));
        assert!(matches!(
            console_print_dispatcher("asdf"),
            Some(Cow::Borrowed("asdf"))
        ));
    }

    #[test]
    #[serial]
    fn client_connect_dispatcher_lets_clients_in_when_python_not_initiailized() {
        let _initialized = python_initialized(false);

        assert_eq!(client_connect_dispatcher(42, false), None);
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("True", None)]
    #[case("False", Some("You are banned from this server."))]
    #[case("None", None)]
    #[case("(1, 2, 3)", None)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connection_refusal_reads_what_the_plugins_returned(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        Python::attach(|py| {
            let code = CString::new(returned).expect("no NUL in the value");
            let value = py.eval(&code, None, None).expect("a python value");

            assert_eq!(connection_refusal(&value).as_deref(), expected);
        });
    }

    #[rstest]
    #[case("'qwertz'", Some("qwertz"))]
    #[case("shinqlx.RET_STOP_EVENT", Some("You are banned from this server."))]
    #[case("True", None)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_connect_dispatcher_follows_the_plugins(
        _pyshinqlx_setup: (),
        #[case] returned: &str,
        #[case] expected: Option<&str>,
    ) {
        use crate::python::events::PlayerConnectDispatcher;

        let _initialized = python_initialized(true);
        Python::attach(|py| {
            let _hooked = install::<PlayerConnectDispatcher>(
                py,
                EventName::PlayerConnect,
                &hook_returning(py, returned),
            );

            assert_eq!(client_connect_dispatcher(42, false).as_deref(), expected);
        });
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn rcon_dispatcher_runs_the_commands_only_when_initialized(
        _pyshinqlx_setup: (),
        #[case] initialized: bool,
    ) {
        let _initialized = python_initialized(initialized);
        let _commands = ReplacedGlobal::new(&COMMANDS, None);

        rcon_dispatcher("!version");
    }
}
