use pyo3::types::PyTuple;

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when a player uses the kamikaze item.
#[pyclass(module = "_events", name = "KamikazeUseDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct KamikazeUseDispatcher {}

#[pymethods]
impl KamikazeUseDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::KamikazeUse.as_str();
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

pub(crate) trait KamikazeUseDispatcherMethods<'py> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> KamikazeUseDispatcherMethods<'py> for Bound<'py, KamikazeUseDispatcher> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(self.py(), [player])?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod kamikaze_use_dispatcher_tests {

    use rstest::rstest;

    use super::{KamikazeUseDispatcher, KamikazeUseDispatcherMethods};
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
                        Bound::new(py, KamikazeUseDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                        )
                    },
                );
            }
        });
    }
}
