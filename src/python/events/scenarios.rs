//! The hook scenarios that every event dispatcher has to survive, shared by their tests.

use pyo3::PyClass;
use pyo3::types::PyBool;

use super::{EventDispatcher, EventDispatcherMethods};
use crate::python::commands::CommandPriorities;
use crate::python::prelude::*;
use crate::python::{PythonReturnCodes, pyshinqlx_test_support};
use crate::test_prelude::*;

/// What the only hook of a dispatcher does when the event goes off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scenario {
    NoHandlers,
    RaisesException,
    ReturnsNone,
    ReturnsRetNone,
    ReturnsRetStop,
    ReturnsRetStopEvent,
    ReturnsRetStopAll,
    ReturnsString,
}

impl Scenario {
    pub(crate) const ALL: [Self; 8] = [
        Self::NoHandlers,
        Self::RaisesException,
        Self::ReturnsNone,
        Self::ReturnsRetNone,
        Self::ReturnsRetStop,
        Self::ReturnsRetStopEvent,
        Self::ReturnsRetStopAll,
        Self::ReturnsString,
    ];

    /// Whether the event goes on to the engine afterwards.
    const fn lets_event_pass(self) -> bool {
        !matches!(self, Self::ReturnsRetStopEvent | Self::ReturnsRetStopAll)
    }

    fn hook<'py>(self, py: Python<'py>) -> Option<Bound<'py, PyAny>> {
        let return_code = |code: PythonReturnCodes| {
            pyshinqlx_test_support::python_function_returning(py, &(code as i32))
        };
        match self {
            Self::NoHandlers => None,
            Self::RaisesException => Some(
                pyshinqlx_test_support::python_function_raising_exception(py),
            ),
            Self::ReturnsNone => Some(pyshinqlx_test_support::python_function_returning(
                py,
                &py.None().into_bound(py),
            )),
            Self::ReturnsRetNone => Some(return_code(PythonReturnCodes::RET_NONE)),
            Self::ReturnsRetStop => Some(return_code(PythonReturnCodes::RET_STOP)),
            Self::ReturnsRetStopEvent => Some(return_code(PythonReturnCodes::RET_STOP_EVENT)),
            Self::ReturnsRetStopAll => Some(return_code(PythonReturnCodes::RET_STOP_ALL)),
            Self::ReturnsString => Some(pyshinqlx_test_support::python_function_returning(
                py,
                &"return string",
            )),
        }
    }
}

/// Hooks `scenario` to a fresh dispatcher, fires the event with `dispatch` and checks that the
/// event passes or is stopped as the scenario demands.
pub(crate) fn assert_dispatch_outcome<'py, D>(
    py: Python<'py>,
    scenario: Scenario,
    new_dispatcher: impl FnOnce(Python<'py>) -> Bound<'py, D>,
    dispatch: impl FnOnce(&Bound<'py, D>) -> PyResult<Bound<'py, PyAny>>,
) where
    D: PyClass<BaseType = EventDispatcher>,
{
    let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
    let dispatcher = new_dispatcher(py);
    if let Some(hook) = scenario.hook(py) {
        dispatcher
            .as_super()
            .add_hook("test_plugin", &hook, CommandPriorities::PRI_NORMAL as i32)
            .expect("this should not happen");
    }

    let result = dispatch(&dispatcher).expect("dispatching should not fail");
    let passes = result
        .cast::<PyBool>()
        .expect("dispatching should return a bool")
        .is_true();
    assert_eq!(passes, scenario.lets_event_pass(), "{scenario:?}");
}
