use pyo3::types::PyTuple;

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when someone is killed.
#[pyclass(module = "_events", name = "KillDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct KillDispatcher {}

#[pymethods]
impl KillDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Kill.as_str();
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
        victim: &Bound<'py, Player>,
        killer: &Bound<'py, Player>,
        data: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(victim, killer, data)
    }
}

pub(crate) trait KillDispatcherMethods<'py> {
    fn dispatch(
        &self,
        victim: &Bound<'py, Player>,
        killer: &Bound<'py, Player>,
        data: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> KillDispatcherMethods<'py> for Bound<'py, KillDispatcher> {
    fn dispatch(
        &self,
        victim: &Bound<'py, Player>,
        killer: &Bound<'py, Player>,
        data: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(self.py(), [victim.as_any(), killer.as_any(), data])?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod kill_dispatcher_tests {

    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{KillDispatcher, KillDispatcherMethods};
    use crate::python::events::scenarios::{Scenario, assert_dispatch_outcome};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support;
    use crate::test_prelude::{pyshinqlx_setup, *};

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
                        Bound::new(py, KillDispatcher::py_new(py)).expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            PyString::intern(py, "asdf").as_any(),
                        )
                    },
                );
            }
        });
    }
}
