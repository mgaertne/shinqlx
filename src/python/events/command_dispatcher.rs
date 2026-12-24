use pyo3::types::{PyString, PyTuple};

use crate::python::events_enum::EventName;
use crate::python::prelude::*;
use crate::python::{Command, Player};

/// Event that goes off when a command is executed.
#[pyclass(module = "_events", name = "CommandDispatcher", extends = EventDispatcher, frozen)]
#[derive(Clone)]
pub(crate) struct CommandDispatcher {}

#[pymethods]
impl CommandDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::Command.as_str();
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
        command: &Bound<'py, Command>,
        args: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, command, args)
    }
}

pub(crate) trait CommandDispatcherMethods<'py> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        command: &Bound<'py, Command>,
        args: &str,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> CommandDispatcherMethods<'py> for Bound<'py, CommandDispatcher> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        command: &Bound<'py, Command>,
        args: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                player.as_any(),
                command.as_any(),
                PyString::new(self.py(), args).as_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod command_dispatcher_tests {

    use rstest::rstest;

    use super::{CommandDispatcher, CommandDispatcherMethods};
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
                        Bound::new(py, CommandDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            &Bound::new(py, pyshinqlx_test_support::default_command(py))
                                .expect("this should not happen"),
                            "asdf",
                        )
                    },
                );
            }
        });
    }
}
