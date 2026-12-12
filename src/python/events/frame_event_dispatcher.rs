use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that triggers every frame.
#[pyclass(module = "_events", name = "FrameEventDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct FrameEventDispatcher {}

#[pymethods]
impl FrameEventDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Frame.as_str();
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

    fn dispatch<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch()
    }
}

pub(crate) trait FrameEventDispatcherMethods<'py> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> FrameEventDispatcherMethods<'py> for Bound<'py, FrameEventDispatcher> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>> {
        Ok(self.as_super().dispatch(&PyTuple::empty(self.py())))
    }
}

#[cfg(test)]
mod frame_event_dispatcher_tests {

    use rstest::rstest;

    use super::{FrameEventDispatcher, FrameEventDispatcherMethods};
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
                        Bound::new(py, FrameEventDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| dispatcher.dispatch(),
                );
            }
        });
    }
}
