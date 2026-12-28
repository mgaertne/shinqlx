use pyo3::intern;

use crate::python::prelude::*;
use crate::python::{AbstractChannel, PythonReturnCodes};

pub(super) fn reply(channel: &Bound<'_, AbstractChannel>, message: &str) -> PyResult<Option<i32>> {
    channel
        .call_method1(intern!(channel.py(), "reply"), (message,))
        .map(|_| None)
}

pub(super) fn usage() -> PyResult<Option<i32>> {
    Ok(Some(PythonReturnCodes::RET_USAGE as i32))
}
