use pyo3::intern;
use pyo3::types::IntoPyDict;

use super::super::{target, tell};
use super::{Essentials, PlaySound, StopSound, command_prefix, connected_players, plugin_class};
use crate::python::Player;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;

pub(super) const SOUNDS_FLAG: &str = "essentials:sounds_enabled";

pub(super) fn sounds_enabled(
    database: &Bound<'_, PyAny>,
    player: &Bound<'_, Player>,
) -> PyResult<bool> {
    let py = database.py();
    database
        .call_method(
            intern!(py, "get_flag"),
            (player, SOUNDS_FLAG),
            Some(&[("default", true)].into_py_dict(py)?),
        )?
        .extract()
}

pub(super) fn tell_sounds_disabled(player: &Bound<'_, Player>) -> PyResult<()> {
    tell(
        player,
        &format!(
            "Sounds are disabled. Use ^6{}sounds^7 to enable them again.",
            command_prefix()?
        ),
    )
}

pub(super) fn play_for_everybody(
    slf: &Bound<'_, Essentials>,
    player: &Bound<'_, Player>,
    msg: &[String],
    play: PlaySound,
) -> PyResult<Option<i32>> {
    let Some(path) = msg.get(1) else {
        return target::usage();
    };
    let database = slf.as_super().get_db()?;
    if !sounds_enabled(&database, player)? {
        tell_sounds_disabled(player)?;
        return target::stop_all();
    }

    let class = plugin_class(slf.py());
    if !play(&class, path, Some(player.clone()))? {
        tell(player, "Invalid sound.")?;
        return target::stop_all();
    }

    for other in connected_players(slf.py())? {
        if !other.as_any().eq(player)? && sounds_enabled(&database, &other)? {
            play(&class, path, Some(other))?;
        }
    }
    target::stop_all()
}

pub(super) fn stop_playing(
    slf: &Bound<'_, Essentials>,
    player: &Bound<'_, Player>,
    stop: StopSound,
) -> PyResult<Option<i32>> {
    if !sounds_enabled(&slf.as_super().get_db()?, player)? {
        tell_sounds_disabled(player)?;
        return target::stop_all();
    }
    stop(&plugin_class(slf.py()), None).map(|()| None)
}
