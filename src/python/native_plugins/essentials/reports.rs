//! The commands of the essentials plugin that tell something about players, commands, the database and time.

use pyo3::intern;
use pyo3::types::IntoPyDict;

use super::super::{target, tell};
use super::Essentials;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player};

pub(super) fn database_value(
    slf: &Bound<'_, Essentials>,
    msg: &[String],
    channel: &Bound<'_, AbstractChannel>,
) -> PyResult<Option<i32>> {
    let Some(key) = msg.get(1) else {
        return target::usage();
    };
    let py = slf.py();
    let database = slf.as_super().get_db()?;

    let lookup = || -> PyResult<Option<String>> {
        if !database.contains(key)? {
            return Ok(None);
        }
        let kind = database
            .call_method1(intern!(py, "type"), (key,))?
            .str()?
            .to_string();
        let value = match kind.as_str() {
            "string" => database.get_item(key)?,
            "list" => database.call_method1(intern!(py, "lrange"), (key, 0, -1))?,
            "set" => database.call_method1(intern!(py, "smembers"), (key,))?,
            "zset" => database.call_method(
                intern!(py, "zrange"),
                (key, 0, -1),
                Some(&[("withscores", true)].into_py_dict(py)?),
            )?,
            _ => database.call_method1(intern!(py, "hgetall"), (key,))?,
        };
        Ok(Some(value.str()?.to_string()))
    };

    match lookup() {
        Ok(Some(value)) => target::reply(channel, &value),
        Ok(None) => target::reply(channel, "The key is not present in the database."),
        Err(err) => {
            let name = err
                .get_type(py)
                .name()
                .map_or_else(|_| "Exception".to_owned(), |name| name.to_string());
            target::reply(channel, &format!("^1{name}^7: {}", err.value(py)))?;
            Err(err)
        }
    }
}

pub(super) fn about(py: Python<'_>, player: &Bound<'_, Player>) -> PyResult<Option<i32>> {
    let shinqlx = py.import(intern!(py, "shinqlx"))?;
    tell(
        player,
        &format!(
            "shinqlx: ^6{}^7 - Plugins: ^6{}",
            env!("SHINQLX_VERSION"),
            shinqlx.getattr(intern!(py, "__plugins_version__"))?
        ),
    )?;
    tell(
        player,
        "See ^6github.com/mgaertne/shinqlx^7 for more info about the mod and its commands.",
    )?;
    target::stop_all()
}
