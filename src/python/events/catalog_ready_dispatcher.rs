use pyo3::types::PyTuple;

use crate::python::{events_enum::EventName, prelude::*};

/// Event that goes off when a scan of the maps has finished, so the maps catalog can be read.
#[pyclass(module = "_events", name = "CatalogReadyDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct CatalogReadyDispatcher {}

#[pymethods]
impl CatalogReadyDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::CatalogReady.as_str();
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

pub(crate) trait CatalogReadyDispatcherMethods<'py> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> CatalogReadyDispatcherMethods<'py> for Bound<'py, CatalogReadyDispatcher> {
    fn dispatch(&self) -> PyResult<Bound<'py, PyAny>> {
        Ok(self.as_super().dispatch(&PyTuple::empty(self.py())))
    }
}

#[cfg(test)]
mod catalog_ready_dispatcher_tests {

    use rstest::rstest;

    use super::{CatalogReadyDispatcher, CatalogReadyDispatcherMethods};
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
                        Bound::new(py, CatalogReadyDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| dispatcher.dispatch(),
                );
            }
        });
    }
}
