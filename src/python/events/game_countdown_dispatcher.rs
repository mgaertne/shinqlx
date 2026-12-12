use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that goes off when the countdown before a game starts.
#[pyclass(module = "_events", name = "GameCountdownDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct GameCountdownDispatcher {}

#[pymethods]
impl GameCountdownDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::GameCountdown.as_str();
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

pub(crate) trait GameCountdownDispatcherMethods<'py> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> GameCountdownDispatcherMethods<'py> for Bound<'py, GameCountdownDispatcher> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>> {
        Ok(self.as_super().dispatch(&PyTuple::empty(self.py())))
    }
}

#[cfg(test)]
mod game_countdown_dispatcher_tests {

    use rstest::rstest;

    use super::{GameCountdownDispatcher, GameCountdownDispatcherMethods};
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
                        Bound::new(py, GameCountdownDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| dispatcher.dispatch(),
                );
            }
        });
    }
}
