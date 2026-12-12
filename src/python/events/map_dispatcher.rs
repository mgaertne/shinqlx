use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that goes off when a map is loaded, even if the same map is loaded again.
#[pyclass(module = "_events", name = "MapDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct MapDispatcher {}

#[pymethods]
impl MapDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Map.as_str();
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

    fn dispatch<'py>(
        slf: &Bound<'py, Self>,
        mapname: &str,
        factory: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(mapname, factory)
    }
}

pub(crate) trait MapDispatcherMethods<'py> {
    fn dispatch(&self, mapname: &str, factory: &str) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> MapDispatcherMethods<'py> for Bound<'py, MapDispatcher> {
    fn dispatch(&self, mapname: &str, factory: &str) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(self.py(), [mapname, factory])?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod map_dispatcher_tests {

    use rstest::rstest;

    use super::{MapDispatcher, MapDispatcherMethods};
    use crate::{
        python::{
            events::scenarios::{Scenario, assert_dispatch_outcome},
            prelude::*,
        },
        test_prelude::{pyshinqlx_setup, *},
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_follows_the_hook_scenarios(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            for scenario in Scenario::ALL {
                assert_dispatch_outcome(
                    py,
                    scenario,
                    |py| Bound::new(py, MapDispatcher::py_new(py)).expect("this should not happen"),
                    |dispatcher| dispatcher.dispatch("thunderstruck", "ca"),
                );
            }
        });
    }
}
