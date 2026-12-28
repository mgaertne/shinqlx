use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use super::{register_command, rust_entry, target};
use crate::python;
use crate::python::handlers::PrintRedirectorMethods;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player, Plugin, handlers};

mod reports;

static STARTED: AtomicBool = AtomicBool::new(false);

/// Everyday commands for the admins of a server, and the bookkeeping of players, ips and votes.
#[pyclass(name = "essentials", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct Essentials;

#[pymethods]
impl Essentials {
    fn cmd_help(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        _msg: Vec<String>,
        _channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        reports::about(slf.py(), player)
    }

    fn cmd_rcon(
        slf: &Bound<'_, Self>,
        _player: &Bound<'_, Player>,
        msg: Vec<String>,
        channel: &Bound<'_, AbstractChannel>,
    ) -> PyResult<Option<i32>> {
        if msg.len() < 2 {
            return target::usage();
        }
        let py = slf.py();
        let redirector = Bound::new(
            py,
            handlers::redirect_print(py, channel.clone().into_any())?,
        )?;
        let redirector = redirector.context_manager_enter();
        let result = python::console_command(&msg[1..].join(" "));
        redirector.context_manager_exit(py.None(), py.None(), py.None())?;
        result.map(|()| None)
    }
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    rust_entry::start_plugin(&STARTED, || {
        Arc::new(crate::native_plugins::essentials::Essentials::default())
    });
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(Essentials),
    )?;

    for (names, handler, permission, usage) in [
        (&["help", "about", "version"][..], "cmd_help", 0, ""),
        (&["rcon"], "cmd_rcon", 5, ""),
    ] {
        register_command(plugin.as_super(), names, handler, permission, usage, None)?;
    }
    Ok(plugin.into_super())
}

#[cfg(test)]
mod creation_tests;
#[cfg(test)]
mod tests;
