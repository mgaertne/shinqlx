use pyo3::types::PyTuple;

use crate::python::Player;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;

/// Event that goes off when a player touches an item, before the game decides whether the player picks it up.
#[pyclass(module = "_events", name = "ItemTouchDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct ItemTouchDispatcher {}

#[pymethods]
impl ItemTouchDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::ItemTouch.as_str();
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
        entity_id: i32,
        classname: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.dispatch(player, entity_id, classname)
    }
}

pub(crate) trait ItemTouchDispatcherMethods<'py> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        entity_id: i32,
        classname: &str,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> ItemTouchDispatcherMethods<'py> for Bound<'py, ItemTouchDispatcher> {
    fn dispatch(
        &self,
        player: &Bound<'py, Player>,
        entity_id: i32,
        classname: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let args_tuple = PyTuple::new(
            self.py(),
            [
                player.as_any().clone(),
                entity_id.into_pyobject(self.py())?.into_any(),
                classname.into_pyobject(self.py())?.into_any(),
            ],
        )?;
        Ok(self.as_super().dispatch(&args_tuple))
    }
}

#[cfg(test)]
mod item_touch_dispatcher_tests {

    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{ItemTouchDispatcher, ItemTouchDispatcherMethods};
    use crate::python::commands::CommandPriorities;
    use crate::python::events::EventDispatcherMethods;
    use crate::python::prelude::*;
    use crate::python::{PythonReturnCodes, pyshinqlx_test_support};
    use crate::test_prelude::{pyshinqlx_setup, *};

    fn with_zmq_stats_engine(test: impl FnOnce()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("zmq_stats_enable", "1"));
        test();
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_with_no_handlers_registered(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let dispatcher =
                Bound::new(py, ItemTouchDispatcher::py_new(py)).expect("this should not happen");

            let result = dispatcher.dispatch(
                &Bound::new(py, pyshinqlx_test_support::default_test_player())
                    .expect("this should not happen"),
                42,
                "item_armor_body",
            );
            assert!(result.is_ok_and(|value| {
                value
                    .cast::<PyBool>()
                    .is_ok_and(|bool_value| bool_value.is_true())
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_stops_the_event(_pyshinqlx_setup: ()) {
        with_zmq_stats_engine(|| {
            Python::attach(|py| {
                let dispatcher = Bound::new(py, ItemTouchDispatcher::py_new(py))
                    .expect("this should not happen");
                let stops_event_hook = pyshinqlx_test_support::python_function_returning(
                    py,
                    &(PythonReturnCodes::RET_STOP_EVENT as i32)
                        .into_pyobject(py)
                        .expect("this should not happen"),
                );
                dispatcher
                    .as_super()
                    .add_hook(
                        "test_plugin",
                        &stops_event_hook,
                        CommandPriorities::PRI_NORMAL as i32,
                    )
                    .expect("this should not happen");

                let result = dispatcher.dispatch(
                    &Bound::new(py, pyshinqlx_test_support::default_test_player())
                        .expect("this should not happen"),
                    42,
                    "item_armor_body",
                );
                assert!(result.is_ok_and(|value| {
                    value
                        .cast::<PyBool>()
                        .is_ok_and(|bool_value| !bool_value.is_true())
                }));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_hands_the_item_to_the_handlers(_pyshinqlx_setup: ()) {
        with_zmq_stats_engine(|| {
            Python::attach(|py| {
                let dispatcher = Bound::new(py, ItemTouchDispatcher::py_new(py))
                    .expect("this should not happen");
                let hook = PyModule::from_code(
                    py,
                    c"
seen = []

def hook(player, entity_id, classname):
    seen.append((entity_id, classname))
",
                    c"",
                    c"",
                )
                .expect("this should not happen");
                dispatcher
                    .as_super()
                    .add_hook(
                        "test_plugin",
                        &hook.getattr("hook").expect("this should not happen"),
                        CommandPriorities::PRI_NORMAL as i32,
                    )
                    .expect("this should not happen");

                dispatcher
                    .dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                        42,
                        "item_armor_body",
                    )
                    .expect("this should not happen");

                assert_eq!(
                    hook.getattr("seen")
                        .expect("this should not happen")
                        .to_string(),
                    "[(42, 'item_armor_body')]"
                );
            });
        });
    }
}
