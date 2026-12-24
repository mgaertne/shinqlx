use pyo3::types::PyTuple;

use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when the server is told to change the map with ``map`` or ``devmap``, before the engine looks
/// for the map.
#[pyclass(module = "_events", name = "MapChangeAttemptDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct MapChangeAttemptDispatcher {}

#[pymethods]
impl MapChangeAttemptDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::MapChangeAttempt.as_str();
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const need_zmq_stats_enabled: bool = false;

    #[new]
    fn py_new(_py: Python<'_>) -> PyClassInitializer<Self> {
        PyClassInitializer::from(EventDispatcher::default()).add_subclass(Self {})
    }

    #[pyo3(signature = (mapname, factory=None))]
    fn dispatch<'py>(
        slf: &Bound<'py, Self>,
        mapname: &str,
        factory: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(mapname, factory)
    }
}

pub(crate) trait MapChangeAttemptDispatcherMethods<'py> {
    fn dispatch(&self, mapname: &str, factory: Option<&str>) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> MapChangeAttemptDispatcherMethods<'py> for Bound<'py, MapChangeAttemptDispatcher> {
    fn dispatch(&self, mapname: &str, factory: Option<&str>) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                mapname.into_pyobject(self.py())?.into_any(),
                factory.into_pyobject(self.py())?.into_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod map_change_attempt_dispatcher_tests {
    use pyo3::types::{PyBool, PyModule};
    use rstest::rstest;

    use super::{MapChangeAttemptDispatcher, MapChangeAttemptDispatcherMethods};
    use crate::python::commands::CommandPriorities;
    use crate::python::events::EventDispatcherMethods;
    use crate::python::prelude::*;
    use crate::python::{PythonReturnCodes, pyshinqlx_test_support};
    use crate::test_prelude::{pyshinqlx_setup, *};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_with_no_handlers_registered(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let dispatcher = Bound::new(py, MapChangeAttemptDispatcher::py_new(py))
                .expect("this should not happen");

            let result = dispatcher.dispatch("thunderstruck", None);
            assert!(result.is_ok_and(|value| {
                value
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_stops_the_event(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let dispatcher = Bound::new(py, MapChangeAttemptDispatcher::py_new(py))
                .expect("this should not happen");
            let stops_event_hook = pyshinqlx_test_support::python_function_returning(
                py,
                &(PythonReturnCodes::RET_STOP_EVENT as i32)
                    .into_pyobject(py)
                    .expect("this should not happen"),
            );
            dispatcher
                .as_super()
                .add_hook(
                    "test_plugin",
                    &stops_event_hook,
                    CommandPriorities::PRI_NORMAL as i32,
                )
                .expect("this should not happen");

            let result = dispatcher.dispatch("thunderstruck", Some("ffa"));
            assert!(result.is_ok_and(|value| {
                value
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| !bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_hands_the_map_and_the_factory_to_the_handlers(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        Python::attach(|py| {
            let dispatcher = Bound::new(py, MapChangeAttemptDispatcher::py_new(py))
                .expect("this should not happen");
            let hook = PyModule::from_code(
                py,
                c"
seen = []

def hook(mapname, factory):
    seen.append((mapname, factory))
",
                c"",
                c"",
            )
            .expect("this should not happen");
            dispatcher
                .as_super()
                .add_hook(
                    "test_plugin",
                    &hook.getattr("hook").expect("this should not happen"),
                    CommandPriorities::PRI_NORMAL as i32,
                )
                .expect("this should not happen");

            dispatcher
                .dispatch("thunderstruck", None)
                .expect("this should not happen");
            dispatcher
                .dispatch("campgrounds", Some("ca"))
                .expect("this should not happen");

            assert_eq!(
                hook.getattr("seen")
                    .expect("this should not happen")
                    .to_string(),
                "[('thunderstruck', None), ('campgrounds', 'ca')]"
            );
        });
    }
}
