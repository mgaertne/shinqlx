use pyo3::types::{PyBool, PyTuple};

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when the kamikaze of a player explodes.
#[pyclass(module = "_events", name = "KamikazeExplodeDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct KamikazeExplodeDispatcher {}

#[pymethods]
impl KamikazeExplodeDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::KamikazeExplode.as_str();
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
        is_used_on_demand: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, is_used_on_demand)
    }
}

pub(crate) trait KamikazeExplodeDispatcherMethods<'py> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        is_used_on_demand: bool,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> KamikazeExplodeDispatcherMethods<'py> for Bound<'py, KamikazeExplodeDispatcher> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        is_used_on_demand: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                player.as_any(),
                PyBool::new(self.py(), is_used_on_demand).as_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod kamikaze_explode_dispatcher_tests {

    use rstest::rstest;

    use super::{KamikazeExplodeDispatcher, KamikazeExplodeDispatcherMethods};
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
                        Bound::new(py, KamikazeExplodeDispatcher::py_new(py))
                            .expect("this should not happen")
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
