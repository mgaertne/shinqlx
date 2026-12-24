use pyo3::types::{PyInt, PyTuple};

use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when someone is inflicted with damage.
#[pyclass(module = "_events", name = "DamageDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct DamageDispatcher {}

#[pymethods]
impl DamageDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Damage.as_str();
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
        target: &Bound<'py, PyAny>,
        attacker: &Bound<'py, PyAny>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(target, attacker, damage, dflags, means_of_death)
    }
}

pub(crate) trait DamageDispatcherMethods<'py> {
    fn dispatch(
        &self,
        target: &Bound<'py, PyAny>,
        attacker: &Bound<'py, PyAny>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> DamageDispatcherMethods<'py> for Bound<'py, DamageDispatcher> {
    fn dispatch(
        &self,
        target: &Bound<'py, PyAny>,
        attacker: &Bound<'py, PyAny>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                target,
                attacker,
                PyInt::new(self.py(), damage).as_any(),
                PyInt::new(self.py(), dflags).as_any(),
                PyInt::new(self.py(), means_of_death).as_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod damage_dispatcher_tests {

    use rstest::rstest;

    use super::{DamageDispatcher, DamageDispatcherMethods};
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
                        Bound::new(py, DamageDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            py.None().bind(py),
                            0i32,
                            0i32,
                            0i32,
                        )
                    },
                );
            }
        });
    }
}
