use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that triggers whenever the server sends stats over ZMQ.
#[pyclass(module = "_events", name = "StatsDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct StatsDispatcher {}

#[pymethods]
impl StatsDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Stats.as_str();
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
        data: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(data)
    }
}

pub(crate) trait StatsDispatcherMethods<'py> {
    fn dispatch(&self, data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> StatsDispatcherMethods<'py> for Bound<'py, StatsDispatcher> {
    fn dispatch(&self, data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        Ok(self.as_super().dispatch(&PyTuple::new(self.py(), [data])?))
    }
}

#[cfg(test)]
mod stats_dispatcher_tests {

    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{StatsDispatcher, StatsDispatcherMethods};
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
                    |py| {
                        Bound::new(py, StatsDispatcher::py_new(py)).expect("this should not happen")
                    },
                    |dispatcher| dispatcher.dispatch(&PyString::intern(py, "asdf")),
                );
            }
        });
    }
}
