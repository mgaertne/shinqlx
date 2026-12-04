use pyo3::types::{PyString, PyTuple};

use crate::python::{Player, events_enum::EventName, prelude::*};

/// Event that triggers whenever a player tries to connect. If the event
/// is not stopped, it will let the player connect as usual. If it is stopped
/// it will either display a generic ban message, or whatever string is returned
/// by the handler.
#[pyclass(module = "_events", name = "PlayerConnectDispatcher", extends = EventDispatcher, frozen)]
pub(crate) struct PlayerConnectDispatcher {}

#[pymethods]
impl PlayerConnectDispatcher {
    #[classattr]
    #[allow(
        non_upper_case_globals,
        reason = "exposed to Python as a lower-case class attribute"
    )]
    const name: &'static str = EventName::PlayerConnect.as_str();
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

    fn handle_return<'py>(
        slf: &Bound<'py, Self>,
        handler: &Bound<'py, PyAny>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.handle_return(handler, value)
    }
}

pub(crate) trait PlayerConnectDispatcherMethods<'py> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>>;

    fn handle_return(
        &self,
        handler: &Bound<'py, PyAny>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> PlayerConnectDispatcherMethods<'py> for Bound<'py, PlayerConnectDispatcher> {
    fn dispatch(&self, player: &Bound<'py, Player>) -> PyResult<Bound<'py, PyAny>> {
        Ok(self
            .as_super()
            .dispatch(&PyTuple::new(self.py(), [player])?))
    }

    fn handle_return(
        &self,
        handler: &Bound<'py, PyAny>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if value.is_instance_of::<PyString>() {
            return Ok(value.to_owned());
        }

        self.as_super().handle_return(handler, value)
    }
}

#[cfg(test)]
mod player_connect_dispatcher_tests {
    use core::borrow::BorrowMut;

    use pyo3::types::PyBool;
    use rstest::rstest;

    use super::{PlayerConnectDispatcher, PlayerConnectDispatcherMethods};
    use crate::{
        engine::{
            CVar,
            types::{CVarBuilder, cvar_t},
        },
        python::{
            PythonReturnCodes, commands::CommandPriorities, events::EventDispatcherMethods,
            prelude::*, pyshinqlx_test_support,
        },
        test_prelude::{pyshinqlx_setup, *},
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_with_no_handlers_registered(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                .expect("this should not happen");

            let result = dispatcher.dispatch(
                &Bound::new(py, pyshinqlx_test_support::default_test_player())
                    .expect("this should not happen"),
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
    fn dispatch_when_handler_returns_exception(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let throws_exception_hook =
                        pyshinqlx_test_support::python_function_raising_exception(py);
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &throws_exception_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .is_ok_and(|bool_value| bool_value.is_true())
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_returns_none(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_none_hook = pyshinqlx_test_support::python_function_returning(
                        py,
                        &py.None().into_bound(py),
                    );
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_none_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .is_ok_and(|bool_value| bool_value.is_true())
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_returns_ret_none(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_none_hook = pyshinqlx_test_support::python_function_returning(
                        py,
                        &(PythonReturnCodes::RET_NONE as i32),
                    );
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_none_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .is_ok_and(|bool_value| bool_value.is_true())
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_returns_ret_stop(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_stop_hook = pyshinqlx_test_support::python_function_returning(
                        py,
                        &(PythonReturnCodes::RET_STOP as i32),
                    );
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_stop_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .is_ok_and(|bool_value| bool_value.is_true())
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_returns_ret_stop_event(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_stop_event_hook = pyshinqlx_test_support::python_function_returning(
                        py,
                        &(PythonReturnCodes::RET_STOP_EVENT as i32),
                    );
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_stop_event_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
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
    fn dispatch_when_handler_returns_ret_stop_all(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_stop_all_hook = pyshinqlx_test_support::python_function_returning(
                        py,
                        &(PythonReturnCodes::RET_STOP_ALL as i32),
                    );
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_stop_all_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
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
    fn dispatch_when_handler_returns_string(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_string_hook =
                        pyshinqlx_test_support::python_function_returning(py, &"return string");
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_string_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .extract::<String>()
                            .is_ok_and(|str_value| str_value == "return string")
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dispatch_when_handler_returns_unexpected_return_value(_pyshinqlx_setup: ()) {
        let cvar_string = c"1";
        let mut raw_cvar = CVarBuilder::default()
            .string(cvar_string.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        MockEngineBuilder::default()
            .with_find_cvar(
                |cmd| cmd == "zmq_stats_enable",
                move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let dispatcher = Bound::new(py, PlayerConnectDispatcher::py_new(py))
                        .expect("this should not happen");

                    let returns_string_hook =
                        pyshinqlx_test_support::python_function_returning(py, &42);
                    dispatcher
                        .as_super()
                        .add_hook(
                            "test_plugin",
                            &returns_string_hook,
                            CommandPriorities::PRI_NORMAL as i32,
                        )
                        .expect("this should not happen");

                    let result = dispatcher.dispatch(
                        &Bound::new(py, pyshinqlx_test_support::default_test_player())
                            .expect("this should not happen"),
                    );
                    assert!(result.is_ok_and(|value| {
                        value
                            .cast::<PyBool>()
                            .is_ok_and(|bool_value| bool_value.is_true())
                    }));
                });
            });
    }
}
