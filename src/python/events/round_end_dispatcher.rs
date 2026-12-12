use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that goes off when a round ends.
#[pyclass(module = "_events", name = "RoundEndDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct RoundEndDispatcher {}

#[pymethods]
impl RoundEndDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::RoundEnd.as_str();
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

pub(crate) trait RoundEndDispatcherMethods<'py> {
    fn dispatch(&self, data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> RoundEndDispatcherMethods<'py> for Bound<'py, RoundEndDispatcher> {
    fn dispatch(&self, data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        Ok(self.as_super().dispatch(&PyTuple::new(self.py(), [data])?))
    }
}

#[cfg(test)]
mod round_end_dispatcher_tests {

    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{RoundEndDispatcher, RoundEndDispatcherMethods};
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
                        Bound::new(py, RoundEndDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| dispatcher.dispatch(PyString::intern(py, "asdf").as_any()),
                );
            }
        });
    }
}
