use pyo3::types::{PyString, PyTuple};

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// For when a player attempts to join a team.
#[pyclass(module = "_events", name = "TeamSwitchAttemptDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct TeamSwitchAttemptDispatcher {}

#[pymethods]
impl TeamSwitchAttemptDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::TeamSwitchAttempt.as_str();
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
        old_team: &str,
        new_team: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, old_team, new_team)
    }
}

pub(crate) trait TeamSwitchAttemptDispatcherMethods<'py> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        old_team: &str,
        new_team: &str,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> TeamSwitchAttemptDispatcherMethods<'py> for Bound<'py, TeamSwitchAttemptDispatcher> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        old_team: &str,
        new_team: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                player.as_any(),
                PyString::intern(self.py(), old_team).as_any(),
                PyString::intern(self.py(), new_team).as_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod team_switch_attempt_dispatcher_tests {

    use rstest::rstest;

    use super::{TeamSwitchAttemptDispatcher, TeamSwitchAttemptDispatcherMethods};
    use crate::python::events::scenarios::{Scenario, assert_dispatch_outcome};
    use crate::python::prelude::*;
    use crate::python::{Teams, pyshinqlx_test_support};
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
                        Bound::new(py, TeamSwitchAttemptDispatcher::py_new(py))
                            .expect("this should not happen")
                    },
                    |dispatcher| {
                        dispatcher.dispatch(
                            &Bound::new(py, pyshinqlx_test_support::default_test_player())
                                .expect("this should not happen"),
                            &Teams::Red.to_string(),
                            &Teams::Spectator.to_string(),
                        )
                    },
                );
            }
        });
    }
}
