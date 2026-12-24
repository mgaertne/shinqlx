use pyo3::types::{PyBool, PyTuple};

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off whenever someone tries to vote either yes or no.
#[pyclass(module = "_events", name = "VoteDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct VoteDispatcher {}

#[pymethods]
impl VoteDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Vote.as_str();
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
        player: &Bound<'py, Player>,
        yes: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, yes)
    }
}

pub(crate) trait VoteDispatcherMethods<'py> {
    fn dispatch(&self, player: &Bound<'py, Player>, yes: bool) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> VoteDispatcherMethods<'py> for Bound<'py, VoteDispatcher> {
    fn dispatch(&self, player: &Bound<'py, Player>, yes: bool) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [player.as_any(), PyBool::new(self.py(), yes).as_any()],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod vote_dispatcher_tests {

    use rstest::rstest;

    use super::{VoteDispatcher, VoteDispatcherMethods};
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
                        Bound::new(py, VoteDispatcher::py_new(py)).expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            true,
                        )
                    },
                );
            }
        });
    }
}
