use pyo3::{
    PyTraverseError,
    gc::PyVisit,
    types::{PyString, PyTuple},
};

use super::EventDispatcher;
use crate::python::{events_enum::EventName, prelude::*};

/// Event that goes off whenever a vote starts.
#[pyclass(module = "_events", name = "VoteStartedDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct VoteStartedDispatcher {
    player: parking_lot::RwLock<Py<PyAny>>,
}

#[pymethods]
impl VoteStartedDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::VoteStarted.as_str();
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const need_zmq_stats_enabled: bool = false;

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        // The collector runs inside allocations, also while this lock is held, so it must not wait for it.
        self.player
            .try_read()
            .map_or(Ok(()), |player| visit.call(&*player))
    }

    #[new]
    fn py_new(py: Python<'_>) -> PyClassInitializer<Self> {
        PyClassInitializer::from(EventDispatcher::default()).add_subclass(Self {
            player: py.None().into(),
        })
    }

    fn dispatch<'py>(
        slf: &Bound<'py, Self>,
        vote: &str,
        args: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(vote, args)
    }

    /// Sets the caller for the next "vote_started" event.
    fn caller(slf: &Bound<'_, Self>, player: &Bound<'_, PyAny>) {
        slf.caller(player)
    }
}

pub(crate) trait VoteStartedDispatcherMethods<'py> {
    fn dispatch(&self, vote: &str, args: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>>;
    fn caller(&self, player: &Bound<'py, PyAny>);
}

impl<'py> VoteStartedDispatcherMethods<'py> for Bound<'py, VoteStartedDispatcher> {
    fn dispatch(&self, vote: &str, args: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let player = &self
            .get()
            .player
            .read()
            .clone_ref(self.py())
            .into_bound(self.py())
            .into_any();

        let args_tuple = PyTuple::new(
            self.py(),
            [player, PyString::intern(self.py(), vote).as_any(), args],
        )?;

        Ok(self.as_super().dispatch(&args_tuple))
    }

    fn caller(&self, player: &Bound<'py, PyAny>) {
        *self.get().player.write() = player.as_unbound().clone_ref(self.py());
    }
}

#[cfg(test)]
mod vote_started_dispatcher_tests {

    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{VoteStartedDispatcher, VoteStartedDispatcherMethods};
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
                        Bound::new(py, VoteStartedDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch("map", PyString::intern(py, "thunderstruck").as_any())
                    },
                );
            }
        });
    }
}
