use pyo3::intern;

use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player, Plugin, PythonReturnCodes};

pub(super) fn reply(channel: &Bound<'_, AbstractChannel>, message: &str) -> PyResult<Option<i32>> {
    channel
        .call_method1(intern!(channel.py(), "reply"), (message,))
        .map(|_| None)
}

/// Ends the processing of the command when the target has already been reported to the caller.
pub(super) fn stop_all() -> PyResult<Option<i32>> {
    Ok(Some(PythonReturnCodes::RET_STOP_ALL as i32))
}

pub(super) fn usage() -> PyResult<Option<i32>> {
    Ok(Some(PythonReturnCodes::RET_USAGE as i32))
}

pub(super) enum Resolution<'py> {
    Player(Bound<'py, Player>),
    UnknownClientId,
    Reported,
}

fn find_player<'py>(py: Python<'py>, client_id: i64) -> PyResult<Resolution<'py>> {
    Plugin::players(&py.get_type::<Plugin>())?
        .into_iter()
        .find(|player| i64::from(player.id) == client_id)
        .map(|player| Bound::new(py, player))
        .transpose()
        .map(|player| player.map_or(Resolution::UnknownClientId, Resolution::Player))
}

pub(super) fn resolve_text<'py>(
    py: Python<'py>,
    caller: &Bound<'py, Player>,
    text: &str,
) -> PyResult<Resolution<'py>> {
    let text = text.trim();
    if let Ok(client_id) = text.parse::<i64>() {
        return if (0..64).contains(&client_id) {
            find_player(py, client_id)
        } else {
            Ok(Resolution::UnknownClientId)
        };
    }

    Ok(
        Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), caller.as_any(), text, None)?
            .map_or(Resolution::Reported, Resolution::Player),
    )
}
