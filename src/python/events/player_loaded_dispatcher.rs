use pyo3::types::PyTuple;

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that triggers whenever a player connects and finishes loading.
#[pyclass(module = "_events", name = "PlayerLoadedDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct PlayerLoadedDispatcher {}

#[pymethods]
impl PlayerLoadedDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::PlayerLoaded.as_str();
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
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player)
    }
}

pub(crate) trait PlayerLoadedDispatcherMethods<'py> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> PlayerLoadedDispatcherMethods<'py> for Bound<'py, PlayerLoadedDispatcher> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>> {
        Ok(self
            .as_super()
            .dispatch(&PyTuple::new(self.py(), [player])?))
    }
}

#[cfg(test)]
mod player_loaded_dispatcher_tests {

    use rstest::rstest;

    use super::{PlayerLoadedDispatcher, PlayerLoadedDispatcherMethods};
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
                        Bound::new(py, PlayerLoadedDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this shouöd not happen"),
                        )
                    },
                );
            }
        });
    }
}
