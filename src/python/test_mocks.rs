#[mockall::automock]
#[allow(
    dead_code,
    clippy::module_inception,
    reason = "the mock module is named like the module it replaces"
)]
pub(crate) mod handlers {
    use crate::python::{Outcome, prelude::*};

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_rcon<'a>(_py: Python<'a>, _cmd: &str) -> Option<bool> {
        None
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_client_command_outcome<'a>(
        _py: Python<'a>,
        _client_id: i32,
        _cmd: &str,
    ) -> Outcome {
        Outcome::Ignored
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_server_command_outcome<'a>(
        _py: Python<'a>,
        _client_id: i32,
        _cmd: &str,
    ) -> Outcome {
        Outcome::Ignored
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_frame<'a>(_py: Python<'a>) -> Option<bool> {
        None
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_new_game<'a>(_py: Python<'a>, _is_restart: bool) -> Option<bool> {
        None
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_set_configstring_outcome<'a>(
        _py: Python<'a>,
        _index: u32,
        _value: &str,
    ) -> Outcome {
        Outcome::Ignored
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_player_connect<'a>(
        py: Python<'a>,
        _client_id: i32,
        _is_bot: bool,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_player_loaded<'a>(py: Python<'a>, _client_id: i32) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_player_disconnect<'a>(
        py: Python<'a>,
        _client_id: i32,
        _reason: Option<String>,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_player_spawn<'a>(py: Python<'a>, _client_id: i32) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_kamikaze_use<'a>(py: Python<'a>, _client_id: i32) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_weapon_fired<'a>(
        py: Python<'a>,
        _client_id: i32,
        _weapon: i32,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_cvar_changed<'a>(
        py: Python<'a>,
        _cvar_name: &str,
        _old_value: &str,
        _new_value: &str,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_item_pickup<'a>(
        py: Python<'a>,
        _client_id: i32,
        _entity_id: i32,
        _classname: &str,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_item_touch<'a>(
        py: Python<'a>,
        _client_id: i32,
        _entity_id: i32,
        _classname: &str,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_objective<'a>(
        py: Python<'a>,
        _client_id: i32,
        _kind: &str,
        _count: i32,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_medal<'a>(
        py: Python<'a>,
        _client_id: i32,
        _medal: &str,
        _total: i32,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_flag_status<'a>(
        py: Python<'a>,
        _team: i32,
        _status: i32,
        _carrier_id: Option<i32>,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_kamikaze_explode<'a>(
        py: Python<'a>,
        _client_id: i32,
        _is_used_on_demand: bool,
    ) -> Py<PyAny> {
        py.None()
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_damage<'a>(
        _py: Python<'a>,
        _target_id: i32,
        _attacker_id: Option<i32>,
        _damage: i32,
        _dflags: i32,
        _means_of_death: i32,
    ) -> Option<bool> {
        None
    }

    #[allow(
        clippy::needless_lifetimes,
        clippy::extra_unused_lifetimes,
        reason = "the mock repeats the lifetimes of the real handler signature"
    )]
    #[cfg(not(tarpaulin_include))]
    pub(crate) fn handle_console_print_outcome<'a>(_py: Python<'a>, _text: &str) -> Outcome {
        Outcome::Ignored
    }

    #[cfg(not(tarpaulin_include))]
    pub(crate) fn register_handlers() {}
}
