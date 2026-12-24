use pyo3::types::{PyString, PyTuple};

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off whenever a player tries to call a vote.
#[pyclass(module = "_events", name = "VoteCalledDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct VoteCalledDispatcher {}

#[pymethods]
impl VoteCalledDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::VoteCalled.as_str();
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
        vote: &str,
        args: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, vote, args)
    }
}

pub(crate) trait VoteCalledDispatcherMethods<'py> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        vote: &str,
        args: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> VoteCalledDispatcherMethods<'py> for Bound<'py, VoteCalledDispatcher> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        vote: &str,
        args: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                player.as_any(),
                PyString::intern(self.py(), vote).as_any(),
                args,
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}
#[cfg(test)]
mod vote_called_dispatcher_tests {

    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{VoteCalledDispatcher, VoteCalledDispatcherMethods};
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
                        Bound::new(py, VoteCalledDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            "map",
                            PyString::intern(py, "thunderstruck").as_any(),
                        )
                    },
                );
            }
        });
    }
}
