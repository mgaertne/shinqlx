//! The commands of the essentials plugin that tell something about players, commands, the database and time.

use pyo3::intern;

use super::super::{target, tell};
use crate::python::Player;
use crate::python::prelude::*;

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
