use core::{cmp, fmt, hint::cold_path};

use itertools::Itertools;
use pyo3::{
    IntoPyObjectExt, PyTraverseError, PyVisit,
    exceptions::{
        PyEnvironmentError, PyKeyError, PyNotImplementedError, PyRuntimeError, PyValueError,
    },
    intern,
    types::{IntoPyDict, PyBool, PyDict, PyInt, PyNone, PyString, PyTuple},
};

use super::{owner, pyshinqlx_get_logger};
use crate::{MAIN_ENGINE, engine::FindCVar, python::prelude::*};

/// The base of the databases that plugins can use.
#[pyclass(name = "AbstractDatabase", module = "database", subclass, frozen)]
pub(crate) struct AbstractDatabase {
    plugin: Py<PyAny>,
}

#[pymethods]
impl AbstractDatabase {
    #[new]
    fn py_new(_py: Python<'_>, plugin: &Bound<'_, PyAny>) -> Self {
        Self {
            plugin: plugin.to_owned().unbind(),
        }
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.plugin)?;
        Ok(())
    }

    fn __clear__(&self) {}

    /// The logging instance for this database instance.
    #[getter(logger)]
    fn get_logger<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.get_logger()
    }

    /// Should set the permission of a player.
    fn set_permission(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        level: i32,
    ) -> PyResult<()> {
        slf.set_permission(&player, level)
    }

    /// Should return the permission of a player.
    fn get_permission(slf: &Bound<'_, Self>, player: DatabasePlayer<'_>) -> PyResult<i32> {
        slf.get_permission(&player)
    }

    /// Should return whether or not a player has more than or equal to a certain permission level.
    #[pyo3(signature = (player, level=5), text_signature = "($self, player, level=5)")]
    fn has_permission(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        level: i32,
    ) -> PyResult<bool> {
        slf.has_permission(&player, level)
    }

    /// Should set specified player flag to value.
    #[pyo3(signature = (player, flag, value=true), text_signature = "($self, player, flag, value=True)")]
    fn set_flag(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        flag: &str,
        value: bool,
    ) -> PyResult<()> {
        slf.set_flag(&player, flag, value)
    }

    /// Clears the specified player flag.
    fn clear_flag(slf: &Bound<'_, Self>, player: DatabasePlayer<'_>, flag: &str) -> PyResult<()> {
        slf.clear_flag(&player, flag)
    }

    /// Should get specified player flag to value.
    #[pyo3(signature = (player, flag, default=false), text_signature = "($self, player, flag, default=False)")]
    fn get_flag(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        flag: &str,
        default: bool,
    ) -> PyResult<bool> {
        slf.get_flag(&player, flag, default)
    }

    /// Should return a connection to the database.
    fn connect<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.connect()
    }

    /// If the database has a connection state, this method should close the connection.
    fn close(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.close()
    }
}

pub(crate) trait AbstractDatabaseMethods<'py> {
    fn get_logger(&self) -> PyResult<Bound<'py, PyAny>>;
    fn set_permission(&self, player: &DatabasePlayer<'py>, level: i32) -> PyResult<()>;
    fn get_permission(&self, player: &DatabasePlayer<'py>) -> PyResult<i32>;
    fn has_permission(&self, player: &DatabasePlayer<'py>, level: i32) -> PyResult<bool>;
    fn set_flag(&self, player: &DatabasePlayer<'py>, flag: &str, value: bool) -> PyResult<()>;
    fn clear_flag(&self, player: &DatabasePlayer<'py>, flag: &str) -> PyResult<()>;
    fn get_flag(&self, player: &DatabasePlayer<'py>, flag: &str, default: bool) -> PyResult<bool>;
    fn connect(&self) -> PyResult<Bound<'py, PyAny>>;
    fn close(&self) -> PyResult<()>;
}

impl<'py> AbstractDatabaseMethods<'py> for Bound<'py, AbstractDatabase> {
    fn get_logger(&self) -> PyResult<Bound<'py, PyAny>> {
        let bound_plugin = self.get().plugin.bind(self.py()).to_owned();
        pyshinqlx_get_logger(self.py(), Some(bound_plugin))
    }

    #[allow(
        unused_variables,
        reason = "the parameter belongs to the Python signature"
    )]
    fn set_permission(&self, player: &DatabasePlayer<'_>, level: i32) -> PyResult<()> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    #[allow(
        unused_variables,
        reason = "the parameter belongs to the Python signature"
    )]
    fn get_permission(&self, player: &DatabasePlayer<'_>) -> PyResult<i32> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    #[allow(
        unused_variables,
        reason = "the parameter belongs to the Python signature"
    )]
    fn has_permission(&self, player: &DatabasePlayer<'_>, level: i32) -> PyResult<bool> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    #[allow(
        unused_variables,
        reason = "the parameter belongs to the Python signature"
    )]
    fn set_flag(&self, player: &DatabasePlayer<'_>, flag: &str, value: bool) -> PyResult<()> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    fn clear_flag(&self, player: &DatabasePlayer<'_>, flag: &str) -> PyResult<()> {
        self.set_flag(player, flag, false)
    }

    #[allow(
        unused_variables,
        reason = "the parameter belongs to the Python signature"
    )]
    fn get_flag(&self, player: &DatabasePlayer<'_>, flag: &str, default: bool) -> PyResult<bool> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    fn connect(&self) -> PyResult<Bound<'py, PyAny>> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }

    fn close(&self) -> PyResult<()> {
        Err(PyNotImplementedError::new_err(
            "The abstract base database can't do database actions.",
        ))
    }
}

#[cfg(test)]
mod abstract_database_tests {
    use pyo3::{exceptions::PyNotImplementedError, intern};
    use rstest::rstest;

    use super::{
        super::{pyshinqlx_test_support, pyshinqlx_test_support::test_plugin},
        AbstractDatabase, AbstractDatabaseMethods, DatabasePlayer,
    };
    use crate::{python::prelude::*, test_prelude::pyshinqlx_setup};

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_logger_returns_logger_for_plugin(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let test_plugin = test_plugin(py).call0().expect("this should not happen");
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, test_plugin.as_any()))
                    .expect("this should not happen");

            let result = abstract_database.getattr(intern!(py, "logger"));
            assert!(result.is_ok_and(|logger| {
                logger
                    .getattr(intern!(py, "name"))
                    .expect("this should not happen")
                    .to_string()
                    == "shinqlx.test_plugin"
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn set_permission_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.set_permission(
                &DatabasePlayer::Player(pyshinqlx_test_support::default_test_player().steam_id),
                42,
            );

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_permission_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.get_permission(&DatabasePlayer::Player(
                pyshinqlx_test_support::default_test_player().steam_id,
            ));

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn has_permission_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.has_permission(
                &DatabasePlayer::Player(pyshinqlx_test_support::default_test_player().steam_id),
                42,
            );

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn set_flag_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.set_flag(
                &DatabasePlayer::Player(pyshinqlx_test_support::default_test_player().steam_id),
                "asdf",
                true,
            );

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn clear_flag_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.clear_flag(
                &DatabasePlayer::Player(pyshinqlx_test_support::default_test_player().steam_id),
                "asdf",
            );

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_flag_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.get_flag(
                &DatabasePlayer::Player(pyshinqlx_test_support::default_test_player().steam_id),
                "asdf",
                true,
            );

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn connect_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.connect();

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn close_returns_not_implemented(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let abstract_database =
                Bound::new(py, AbstractDatabase::py_new(py, py.None().bind(py)))
                    .expect("this should not happen");

            let result = abstract_database.close();

            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)))
        });
    }

    fn python_test_db(py: Python<'_>) -> Bound<'_, PyAny> {
        PyModule::from_code(
            py,
            cr#"
from shinqlx import Plugin
from shinqlx.database import AbstractDatabase

class test_plugin(Plugin):
    pass

db = AbstractDatabase(test_plugin())
            "#,
            c"",
            c"",
        )
        .expect("this should not happen")
        .getattr(intern!(py, "db"))
        .expect("this should not happen")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_logger_returns_logger_for_plugin_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.getattr(intern!(py, "logger"));
            assert!(result.is_ok_and(|logger| {
                logger
                    .getattr(intern!(py, "name"))
                    .expect("this should not happen")
                    .to_string()
                    == "shinqlx.test_plugin"
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn set_permission_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "set_permission"), (py.None(), 0));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        })
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_permission_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "get_permission"), (py.None(),));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn has_permission_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "has_permission"), (py.None(),));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn set_flag_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "set_flag"), (py.None(), "asdf"));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn clear_flag_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "clear_flag"), (py.None(), "asdf"));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn get_flag_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method1(intern!(py, "get_flag"), (py.None(), "asdf"));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn connect_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method0(intern!(py, "connect"));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial_test::serial]
    fn close_returns_not_implemented_in_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let db = python_test_db(py);

            let result = db.call_method0(intern!(py, "close"));
            assert!(result.is_err_and(|err| err.is_instance_of::<PyNotImplementedError>(py)));
        });
    }
}

/// A subclass of `AbstractDatabase` providing support for Redis.
#[pyclass(name = "Redis", module = "database", extends = AbstractDatabase, dict, frozen)]
pub(crate) struct Redis {}

#[pymethods]
impl Redis {
    #[new]
    fn py_new(py: Python<'_>, plugin: &Bound<'_, PyAny>) -> PyClassInitializer<Self> {
        let redis_type = py.get_type::<Self>();
        let counter = redis_type
            .getattr(intern!(py, "_counter"))
            .and_then(|py_counter| py_counter.extract::<i32>())
            .unwrap_or(0);
        let _ = redis_type.setattr(intern!(py, "_counter"), counter + 1);

        PyClassInitializer::from(AbstractDatabase {
            plugin: plugin.to_owned().unbind(),
        })
        .add_subclass(Self {})
    }

    fn __del__(slf_: &Bound<'_, Self>) -> PyResult<()> {
        Self::close(slf_)?;
        let redis_type = slf_.py().get_type::<Redis>();
        let counter = redis_type
            .getattr(intern!(slf_.py(), "_counter"))
            .and_then(|py_counter| py_counter.extract::<i32>())
            .unwrap_or(0);
        redis_type.setattr(intern!(slf_.py(), "_counter"), cmp::max(0, counter - 1))?;

        Ok(())
    }

    /// Access to the underlying redis instance.
    #[getter(r)]
    fn get_redis<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        slf.get_redis()
    }

    fn __contains__(slf_: &Bound<'_, Self>, key: &str) -> PyResult<bool> {
        let redis_connection = Self::get_redis(slf_)?;
        redis_connection
            .call_method1(intern!(slf_.py(), "exists"), (key,))
            .map(|value| value.to_string() != "0")
    }

    fn __getitem__<'py>(slf_: &Bound<'py, Self>, key: &str) -> PyResult<Bound<'py, PyAny>> {
        let redis_connection = Self::get_redis(slf_)?;
        redis_connection
            .call_method1(intern!(slf_.py(), "get"), (key,))
            .and_then(|value| {
                if value.is_none() {
                    let error_msg = format!("The key '{key}' is not present in the database.");
                    Err(PyKeyError::new_err(error_msg))
                } else {
                    Ok(value)
                }
            })
    }

    fn __setitem__(slf_: &Bound<'_, Self>, key: &str, item: &Bound<'_, PyAny>) -> PyResult<()> {
        let redis_connection = Self::get_redis(slf_)?;
        let returned = redis_connection
            .call_method1(intern!(slf_.py(), "set"), (key, item))
            .and_then(|value| value.extract::<bool>())?;

        if !returned {
            cold_path();
            return Err(PyRuntimeError::new_err("The database assignment failed."));
        }

        Ok(())
    }

    fn __delitem__(slf_: &Bound<'_, Self>, key: &str) -> PyResult<()> {
        let redis_connection = Self::get_redis(slf_)?;
        let returned = redis_connection
            .call_method1(intern!(slf_.py(), "delete"), (key,))
            .and_then(|value| value.extract::<i32>())?;

        if returned == 0 {
            let error_msg = format!("The key '{key}' is not present in the database.");
            return Err(PyKeyError::new_err(error_msg));
        }

        Ok(())
    }

    fn __getattr__<'py>(slf_: &Bound<'py, Self>, attr: &str) -> PyResult<Bound<'py, PyAny>> {
        if ["_conn", "_pool"].contains(&attr) {
            return Ok(slf_.py().None().into_bound(slf_.py()));
        }
        let redis_connection = Self::get_redis(slf_)?;
        redis_connection.getattr(attr)
    }

    /// Sets the permission of a player.
    #[pyo3(name = "set_permission")]
    fn set_permission(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        level: i32,
    ) -> PyResult<()> {
        slf.set_permission(&player, level)
    }

    /// Gets the permission of a player.
    fn get_permission(slf: &Bound<'_, Self>, player: DatabasePlayer<'_>) -> PyResult<i32> {
        slf.get_permission(&player)
    }

    /// Checks if the player has higher than or equal to *level*.
    #[pyo3(name = "has_permission", signature = (player, level = 5), text_signature = "($self, player, level=5)")]
    fn has_permission(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        level: i32,
    ) -> PyResult<bool> {
        slf.has_permission(&player, level)
    }

    /// Sets specified player flag to value.
    #[pyo3(name = "set_flag", signature = (player, flag, value = true), text_signature = "($self, player, flag, value = True)")]
    fn set_flag(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        flag: &str,
        value: bool,
    ) -> PyResult<()> {
        slf.set_flag(&player, flag, value)
    }

    /// Gets the specified player flag, or the default value.
    #[pyo3(name = "get_flag", signature = (player, flag, default = false), text_signature = "($self, player, flag, default=False)")]
    fn get_flag(
        slf: &Bound<'_, Self>,
        player: DatabasePlayer<'_>,
        flag: &str,
        default: bool,
    ) -> PyResult<bool> {
        slf.get_flag(&player, flag, default)
    }

    /// Returns a connection to a Redis database.
    #[pyo3(name = "connect", signature = (host = None, database = 0, unix_socket = false, password = None), text_signature = "($self, host = None, database = 0, unix_socket = False, password = None)")]
    fn connect<'py>(
        slf: &Bound<'py, Self>,
        host: Option<&str>,
        database: i64,
        unix_socket: bool,
        password: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        match host {
            None => slf.connect(),
            Some(hostname) => {
                slf.connect_with_parameters(hostname, database, unix_socket, password)
            }
        }
    }

    /// Close the Redis connection if the config was overridden.
    fn close(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.close()
    }

    /// Closes the connection that all plugins with the default configuration share.
    fn close_shared(slf: &Bound<'_, Self>) -> PyResult<()> {
        RedisMethods::close_shared(slf)
    }

    /// Gets the specified flag for each of the `players` with a single request, in the order of `players`.
    #[pyo3(name = "get_flags", signature = (players, flag, default = false), text_signature = "($self, players, flag, default=False)")]
    fn get_flags(
        slf: &Bound<'_, Self>,
        players: &Bound<'_, PyAny>,
        flag: &str,
        default: bool,
    ) -> PyResult<Vec<bool>> {
        RedisMethods::get_flags(slf, players, flag, default)
    }

    fn __enter__<'py>(slf: Bound<'py, Self>) -> PyResult<Bound<'py, Self>> {
        slf.connect()?;
        Ok(slf)
    }

    #[pyo3(signature = (_exc_type, _exc_value, _traceback))]
    fn __exit__(
        slf: &Bound<'_, Self>,
        _exc_type: &Bound<'_, PyAny>,
        _exc_value: &Bound<'_, PyAny>,
        _traceback: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        slf.close()?;
        Ok(false)
    }

    /// Set multiple keys at once.
    #[pyo3(name = "mset", signature = (*args, **kwargs))]
    fn mset<'py>(
        slf: &Bound<'py, Self>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.mset(args, kwargs)
    }

    /// Set multiple keys at once, only if none of the keys exist yet.
    #[pyo3(name = "msetnx", signature = (*args, **kwargs))]
    fn msetnx<'py>(
        slf: &Bound<'py, Self>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.msetnx(args, kwargs)
    }

    /// Add members to the sorted set `name`.
    #[pyo3(name = "zadd", signature = (name, *args, **kwargs))]
    fn zadd<'py>(
        slf: &Bound<'py, Self>,
        name: &str,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.zadd(name, args, kwargs)
    }

    /// Increment the score of `value` in the sorted set `name` by `amount`.
    #[pyo3(name = "zincrby", signature = (name, *, value, amount = None), text_signature = "($self, name, *, value, amount = 1)")]
    fn zincrby<'py>(
        slf: &Bound<'py, Self>,
        name: &str,
        value: &Bound<'py, PyAny>,
        amount: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let default_amount = PyInt::new(slf.py(), 1).into_any();
        slf.zincrby(name, value, amount.unwrap_or(&default_amount))
    }

    /// Set the `value` of the key `name` that expires after `time`.
    #[pyo3(name = "setex", signature = (name, *, value, time), text_signature = "($self, name, *, value, time)")]
    fn setex<'py>(
        slf: &Bound<'py, Self>,
        name: &str,
        value: &Bound<'py, PyAny>,
        time: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.setex(name, value, time)
    }

    /// Remove occurrences of `value` from the list `name`.
    #[pyo3(name = "lrem", signature = (name, *, value, count = 0), text_signature = "($self, name, *, value, count = 0)")]
    fn lrem<'py>(
        slf: &Bound<'py, Self>,
        name: &str,
        value: &Bound<'py, PyAny>,
        count: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.lrem(name, value, &PyInt::new(slf.py(), count).into_any())
    }
}

impl<'py> AbstractDatabaseMethods<'py> for Bound<'py, Redis> {
    fn get_logger(&self) -> PyResult<Bound<'py, PyAny>> {
        self.as_super().get_logger()
    }

    fn set_permission(&self, player: &DatabasePlayer<'py>, level: i32) -> PyResult<()> {
        self.set_item(&permission_key(player)?, PyInt::new(self.py(), level))
    }

    fn get_permission(&self, player: &DatabasePlayer<'py>) -> PyResult<i32> {
        let steam_id = player.steam_id()?;

        if Some(steam_id) == owner()? {
            return Ok(5);
        }

        let key = format!("{}:permission", player_key(steam_id));
        if !self.contains(&key)? {
            return Ok(0);
        }
        self.get_item(&key).and_then(|value| {
            value.to_string().parse::<i32>().map_err(|_| {
                let error_msg = format!("invalid literal for int() with base 10: '{value}'",);
                PyValueError::new_err(error_msg)
            })
        })
    }

    fn has_permission(&self, player: &DatabasePlayer<'py>, level: i32) -> PyResult<bool> {
        self.get_permission(player).map(|value| value >= level)
    }

    fn set_flag(&self, player: &DatabasePlayer<'py>, flag: &str, value: bool) -> PyResult<()> {
        let key = flag_key(player, flag)?;

        let redis_value = if value { 1i32 } else { 0i32 };

        self.set_item(&key, PyInt::new(self.py(), redis_value))
    }

    fn clear_flag(&self, player: &DatabasePlayer<'py>, flag: &str) -> PyResult<()> {
        self.set_flag(player, flag, false)
    }

    fn get_flag(&self, player: &DatabasePlayer<'py>, flag: &str, default: bool) -> PyResult<bool> {
        let key = flag_key(player, flag)?;

        if !self.contains(&key)? {
            return Ok(default);
        }

        self.get_item(&key).map(|value| value.to_string() != "0")
    }

    fn connect(&self) -> PyResult<Bound<'py, PyAny>> {
        let py = self.py();
        if let Some(connection) = existing_connection(self) {
            return Ok(connection);
        }

        let py_redis_module = py.import(intern!(py, "redis"))?;
        let py_redis_client = py_redis_module.getattr(intern!(py, "Redis"))?;
        let settings = RedisSettings::from_cvars()?;

        let class_connection = if settings.unix_socket {
            unix_socket_connection(&py_redis_client, &settings)
        } else {
            pooled_connection(&py_redis_module, &py_redis_client, &settings)
        }?;
        py.get_type::<Redis>()
            .setattr(intern!(py, "_conn"), &class_connection)?;
        self.setattr(intern!(py, "_conn"), py.None())?;
        Ok(class_connection)
    }

    fn close(&self) -> PyResult<()> {
        match self.getattr(intern!(self.py(), "_conn")) {
            Ok(instance_connection) if !instance_connection.is_none() => {
                self.setattr(intern!(self.py(), "_conn"), self.py().None())?;
                match self.getattr(intern!(self.py(), "_pool")) {
                    Ok(instance_pool) if !instance_pool.is_none() => {
                        instance_pool.call_method0(intern!(self.py(), "disconnect"))?;
                        self.setattr(intern!(self.py(), "_pool"), self.py().None())?;
                    }
                    _ => (),
                }
            }
            _ => (),
        }

        let class_counter = self
            .py()
            .get_type::<Redis>()
            .getattr(intern!(self.py(), "_counter"))
            .and_then(|value| value.extract::<i32>())
            .unwrap_or(0);
        if class_counter <= 1 {
            self.close_shared()?;
        }
        Ok(())
    }
}

/// The connection of the instance, or else the one shared by the class, if either is open.
fn existing_connection<'py>(redis: &Bound<'py, Redis>) -> Option<Bound<'py, PyAny>> {
    let py = redis.py();
    redis
        .getattr(intern!(py, "_conn"))
        .ok()
        .filter(|connection| !connection.is_none())
        .or_else(|| {
            py.get_type::<Redis>()
                .getattr(intern!(py, "_conn"))
                .ok()
                .filter(|connection| !connection.is_none())
        })
}

/// Where and how to reach Redis, as the `qlx_redis*` cvars configure it.
struct RedisSettings {
    address: String,
    database: i64,
    unix_socket: bool,
    password: String,
}

impl RedisSettings {
    fn from_cvars() -> PyResult<Self> {
        let Some(ref main_engine) = *MAIN_ENGINE.load() else {
            cold_path();
            return Err(PyEnvironmentError::new_err(
                "could not get access to main engine.",
            ));
        };

        let Some(address) = main_engine.find_cvar("qlx_redisAddress") else {
            cold_path();
            return Err(PyValueError::new_err("cvar qlx_redisAddress misconfigured"));
        };
        let Some(database) = main_engine
            .find_cvar("qlx_redisDatabase")
            .and_then(|cvar| cvar.get_string().parse::<i64>().ok())
        else {
            cold_path();
            return Err(PyValueError::new_err(
                "cvar qlx_redisDatabase misconfigured.",
            ));
        };
        let Some(unix_socket) = main_engine.find_cvar("qlx_redisUnixSocket").map(|cvar| {
            let cvar_string = cvar.get_string();
            !cvar_string.is_empty() && cvar_string != "0"
        }) else {
            cold_path();
            return Err(PyValueError::new_err(
                "cvar qlx_redisUnixSocket misconfigured.",
            ));
        };
        let Some(password) = main_engine.find_cvar("qlx_redisPassword") else {
            cold_path();
            return Err(PyValueError::new_err(
                "cvar qlx_redisPassword misconfigured.",
            ));
        };

        Ok(Self {
            address: address.get_string(),
            database,
            unix_socket,
            password: password.get_string(),
        })
    }

    /// Host and port of the address, with the default port where it names none.
    fn host_and_port(&self) -> (&str, &str) {
        let (host, port) = self
            .address
            .split_once(':')
            .unwrap_or((&self.address, "6379"));
        (host, if port.is_empty() { "6379" } else { port })
    }
}

fn unix_socket_connection<'py>(
    redis_client: &Bound<'py, PyAny>,
    settings: &RedisSettings,
) -> PyResult<Bound<'py, PyAny>> {
    let py = redis_client.py();
    redis_client.call(
        PyTuple::empty(py),
        Some(
            &[
                (
                    "unix_socket_path",
                    PyString::intern(py, &settings.address).into_any(),
                ),
                ("db", PyInt::new(py, settings.database).into_any()),
                (
                    "password",
                    PyString::intern(py, &settings.password).into_any(),
                ),
                (
                    "decode_responses",
                    PyBool::new(py, true).to_owned().into_any(),
                ),
                ("socket_timeout", PyNone::get(py).to_owned().into_any()),
                ("protocol", PyInt::new(py, 2).into_any()),
            ]
            .into_py_dict(py)?,
        ),
    )
}

/// Connects through a connection pool, which the class keeps for closing it later.
fn pooled_connection<'py>(
    redis_module: &Bound<'py, PyModule>,
    redis_client: &Bound<'py, PyAny>,
    settings: &RedisSettings,
) -> PyResult<Bound<'py, PyAny>> {
    let py = redis_client.py();
    let (host, port) = settings.host_and_port();
    let connection_pool = redis_module.getattr(intern!(py, "ConnectionPool"))?;
    let redis_pool = connection_pool.call(
        PyTuple::empty(py),
        Some(
            &[
                ("host", PyString::intern(py, host).into_any()),
                ("port", PyString::intern(py, port).into_any()),
                ("db", PyInt::new(py, settings.database).into_any()),
                (
                    "password",
                    PyString::intern(py, &settings.password).into_any(),
                ),
                (
                    "decode_responses",
                    PyBool::new(py, true).to_owned().into_any(),
                ),
            ]
            .into_py_dict(py)?,
        ),
    )?;
    py.get_type::<Redis>()
        .setattr(intern!(py, "_pool"), &redis_pool)?;
    redis_client.call(
        PyTuple::empty(py),
        Some(
            &[
                ("connection_pool", redis_pool),
                (
                    "decode_responses",
                    PyBool::new(py, true).to_owned().into_any(),
                ),
            ]
            .into_py_dict(py)?,
        ),
    )
}

/// The key of a player, under which everything that is stored about them lives.
pub(crate) fn player_key(steam_id: i64) -> String {
    key_of_id(steam_id)
}

fn key_of_id(id: impl fmt::Display) -> String {
    format!("minqlx:players:{id}")
}

fn permission_key(player: &DatabasePlayer<'_>) -> PyResult<String> {
    Ok(format!("{}:permission", player.key()?))
}

fn flag_key(player: &DatabasePlayer<'_>, flag: &str) -> PyResult<String> {
    Ok(format!("{}:flags:{flag}", player.key()?))
}

/// A player as the databases of minqlx name one: a `Player`, or something that stands for its
/// Steam ID.
pub(crate) enum DatabasePlayer<'py> {
    Player(i64),
    Other(Bound<'py, PyAny>),
}

impl<'a, 'py> FromPyObject<'a, 'py> for DatabasePlayer<'py> {
    type Error = PyErr;

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        Ok(match obj.cast::<Player>() {
            Ok(player) => Self::Player(player.get().steam_id),
            Err(_) => Self::Other(obj.to_owned()),
        })
    }
}

impl DatabasePlayer<'_> {
    /// The key everything stored about the player lives under; any other object by its text.
    fn key(&self) -> PyResult<String> {
        match self {
            Self::Player(steam_id) => Ok(player_key(*steam_id)),
            Self::Other(other) => Ok(key_of_id(other.str()?)),
        }
    }

    /// The Steam ID: of the `Player`, or an int or the text of one.
    fn steam_id(&self) -> PyResult<i64> {
        match self {
            Self::Player(steam_id) => Ok(*steam_id),
            Self::Other(other) => other
                .extract::<i64>()
                .ok()
                .or_else(|| {
                    other
                        .extract::<String>()
                        .ok()
                        .and_then(|text| text.parse().ok())
                })
                .ok_or_else(|| {
                    cold_path();
                    PyValueError::new_err(
                        "Invalid player. Use either a shinqlx.Player instance or a SteamID64.",
                    )
                }),
        }
    }
}

pub(crate) trait RedisMethods<'py> {
    fn get_redis(&self) -> PyResult<Bound<'py, PyAny>>;
    fn close_shared(&self) -> PyResult<()>;
    fn get_flags(
        &self,
        players: &Bound<'py, PyAny>,
        flag: &str,
        default: bool,
    ) -> PyResult<Vec<bool>>;
    fn connect_with_parameters(
        &self,
        host: &str,
        database: i64,
        unix_socket: bool,
        password: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn mset(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn msetnx(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn zadd(
        &self,
        name: &str,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn zincrby(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        amount: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn setex(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        time: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn lrem(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        count: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
}

impl<'py> RedisMethods<'py> for Bound<'py, Redis> {
    fn get_redis(&self) -> PyResult<Bound<'py, PyAny>> {
        self.connect()
    }

    fn close_shared(&self) -> PyResult<()> {
        let redis_type = self.py().get_type::<Redis>();
        if redis_type
            .getattr(intern!(self.py(), "_conn"))
            .is_ok_and(|class_connection| !class_connection.is_none())
        {
            redis_type.setattr(intern!(self.py(), "_conn"), self.py().None())?;
            match redis_type.getattr(intern!(self.py(), "_pool")) {
                Ok(class_pool) if !class_pool.is_none() => {
                    class_pool.call_method0(intern!(self.py(), "disconnect"))?;
                    redis_type.setattr(intern!(self.py(), "_pool"), self.py().None())?;
                }
                _ => (),
            }
        }
        Ok(())
    }

    fn get_flags(
        &self,
        players: &Bound<'py, PyAny>,
        flag: &str,
        default: bool,
    ) -> PyResult<Vec<bool>> {
        let keys = players
            .try_iter()?
            .map(|player| flag_key(&player?.extract()?, flag))
            .collect::<PyResult<Vec<_>>>()?;
        if keys.is_empty() {
            return Ok(vec![]);
        }

        let values = self
            .get_redis()?
            .call_method1(intern!(self.py(), "mget"), (keys,))?
            .extract::<Vec<Option<String>>>()?;
        Ok(values
            .into_iter()
            .map(|value| value.map_or(default, |text| text != "0"))
            .collect())
    }

    fn connect_with_parameters(
        &self,
        host: &str,
        database: i64,
        unix_socket: bool,
        password: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        match self.getattr(intern!(self.py(), "_conn")) {
            Ok(redis_connection) if !redis_connection.is_none() => Ok(redis_connection),
            _ => {
                match self
                    .py()
                    .get_type::<Redis>()
                    .getattr(intern!(self.py(), "_conn"))
                {
                    Ok(class_connection) if !class_connection.is_none() => Ok(class_connection),
                    _ => {
                        let py_redis_module = self.py().import(intern!(self.py(), "redis"))?;
                        let py_redis_client =
                            py_redis_module.getattr(intern!(self.py(), "Redis"))?;
                        let instance_connection = if unix_socket {
                            py_redis_client.call(
                                PyTuple::empty(self.py()),
                                Some(
                                    &[
                                        (
                                            "unix_socket_path",
                                            PyString::intern(self.py(), host).into_any(),
                                        ),
                                        ("db", PyInt::new(self.py(), database).into_any()),
                                        ("password", password.into_bound_py_any(self.py())?),
                                        (
                                            "decode_responses",
                                            PyBool::new(self.py(), true).to_owned().into_any(),
                                        ),
                                        (
                                            "socket_timeout",
                                            PyNone::get(self.py()).to_owned().into_any(),
                                        ),
                                        ("protocol", PyInt::new(self.py(), 2).into_any()),
                                    ]
                                    .into_py_dict(self.py())?,
                                ),
                            )
                        } else {
                            let (redis_hostname, port) =
                                host.split_once(':').unwrap_or((host, "6379"));
                            let redis_port = if port.is_empty() { "6379" } else { port };
                            let connection_pool =
                                py_redis_module.getattr(intern!(self.py(), "ConnectionPool"))?;

                            let redis_pool = connection_pool.call(
                                PyTuple::empty(self.py()),
                                Some(
                                    &[
                                        (
                                            "host",
                                            PyString::intern(self.py(), redis_hostname).into_any(),
                                        ),
                                        (
                                            "port",
                                            PyString::intern(self.py(), redis_port).into_any(),
                                        ),
                                        ("db", PyInt::new(self.py(), database).into_any()),
                                        ("password", password.into_bound_py_any(self.py())?),
                                        (
                                            "decode_responses",
                                            PyBool::new(self.py(), true).to_owned().into_any(),
                                        ),
                                    ]
                                    .into_py_dict(self.py())?,
                                ),
                            )?;
                            self.setattr(intern!(self.py(), "_pool"), &redis_pool)?;
                            py_redis_client.call(
                                PyTuple::empty(self.py()),
                                Some(
                                    &[
                                        ("connection_pool", redis_pool),
                                        (
                                            "decode_responses",
                                            PyBool::new(self.py(), true).to_owned().into_any(),
                                        ),
                                    ]
                                    .into_py_dict(self.py())?,
                                ),
                            )
                        }?;
                        self.setattr(intern!(self.py(), "_conn"), &instance_connection)?;
                        Ok(instance_connection)
                    }
                }
            }
        }
    }

    fn mset(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_module = self.py().import(intern!(self.py(), "redis"))?;
        let redis_error = redis_module.getattr(intern!(self.py(), "RedisError"))?;

        let mapping = PyDict::new(self.py());

        if args.len() > 1 {
            cold_path();
            let error = redis_error.call1((intern!(
                self.py(),
                "MSET requires **kwargs or a single dict arg"
            ),))?;
            return Err(PyErr::from_value(error));
        }

        if args.len() == 1 {
            let Some(dict_arg) = args
                .get_item(0)
                .ok()
                .and_then(|item| item.cast_into::<PyDict>().ok())
            else {
                cold_path();
                let error = redis_error.call1((intern!(
                    self.py(),
                    "MSET requires **kwargs or a single dict arg"
                ),))?;
                return Err(PyErr::from_value(error));
            };
            mapping.update(dict_arg.as_mapping())?;
        }

        if let Some(kwargs_dict) = kwargs {
            mapping.update(kwargs_dict.as_mapping())?;
        }

        let redis_connection = self.get_redis()?;
        redis_connection.call_method1(intern!(self.py(), "mset"), (mapping,))
    }

    fn msetnx(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_module = self.py().import(intern!(self.py(), "redis"))?;
        let redis_error = redis_module.getattr(intern!(self.py(), "RedisError"))?;

        let mapping = PyDict::new(self.py());

        if args.len() > 1 {
            cold_path();
            let error = redis_error.call1((intern!(
                self.py(),
                "MSETNX requires **kwargs or a single dict arg"
            ),))?;
            return Err(PyErr::from_value(error));
        }

        if args.len() == 1 {
            let Some(dict_arg) = args
                .get_item(0)
                .ok()
                .and_then(|item| item.cast_into::<PyDict>().ok())
            else {
                cold_path();
                let error = redis_error.call1((intern!(
                    self.py(),
                    "MSETNX requires **kwargs or a single dict arg"
                ),))?;
                return Err(PyErr::from_value(error));
            };
            mapping.update(dict_arg.as_mapping())?;
        }

        if let Some(kwargs_dict) = kwargs {
            mapping.update(kwargs_dict.as_mapping())?;
        }

        let redis_connection = Self::get_redis(self)?;
        redis_connection.call_method1(intern!(self.py(), "msetnx"), (mapping,))
    }

    fn zadd(
        &self,
        name: &str,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_connection = self.get_redis()?;

        if args.len() == 1 && args.get_item(0)?.is_instance_of::<PyDict>() {
            let args_tuple = PyTuple::new(self.py(), [name].iter())?
                .as_sequence()
                .concat(args.as_sequence())?
                .to_tuple()?;
            return redis_connection.call_method(intern!(self.py(), "zadd"), args_tuple, kwargs);
        }

        let redis_module = self.py().import(intern!(self.py(), "redis"))?;
        let redis_error = redis_module.getattr(intern!(self.py(), "RedisError"))?;

        if args.len() % 2 != 0 {
            cold_path();
            let error = redis_error.call1((intern!(
                self.py(),
                "ZADD requires an equal number of values and scores"
            ),))?;
            return Err(PyErr::from_value(error));
        }
        let pieces = args
            .iter()
            .map(|item| item.to_string())
            .tuples()
            .map(|(a, b)| (b, a))
            .collect::<Vec<_>>();

        redis_connection.call_method(
            intern!(self.py(), "zadd"),
            (name, pieces.into_py_dict(self.py())?),
            kwargs,
        )
    }

    fn zincrby(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        amount: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_connection = self.get_redis()?;

        redis_connection.call_method(
            intern!(self.py(), "zincrby"),
            (name,),
            Some(&[("value", value), ("amount", amount)].into_py_dict(self.py())?),
        )
    }

    fn setex(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        time: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_connection = self.get_redis()?;

        redis_connection.call_method(
            intern!(self.py(), "setex"),
            (name,),
            Some(&[("value", value), ("time", time)].into_py_dict(self.py())?),
        )
    }

    fn lrem(
        &self,
        name: &str,
        value: &Bound<'py, PyAny>,
        count: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let redis_connection = self.get_redis()?;

        redis_connection.call_method(
            intern!(self.py(), "lrem"),
            (name,),
            Some(&[("value", value), ("count", count)].into_py_dict(self.py())?),
        )
    }
}

#[cfg(test)]
mod redis_tests {
    use core::{borrow::BorrowMut, ffi::CStr};

    use pyo3::{
        exceptions::{
            PyEnvironmentError, PyImportError, PyKeyError, PyRuntimeError, PyTypeError,
            PyValueError,
        },
        intern,
        types::{PyDict, PyFloat, PyInt, PyString, PyTuple},
    };
    use rstest::rstest;

    use super::{
        super::{pyshinqlx_test_support, pyshinqlx_test_support::test_plugin},
        AbstractDatabaseMethods, Redis, RedisMethods,
    };
    use crate::{
        engine::{
            CVar,
            types::{CVarBuilder, cvar_t},
        },
        python::prelude::*,
        test_prelude::{pyshinqlx_setup, *},
    };

    const FAKE_REDIS: &CStr = cr#"
class RedisError(Exception):
    pass


class ConnectionPool:
    def __init__(self, **kwargs):
        self.kwargs = kwargs
        self.disconnects = 0

    def disconnect(self):
        self.disconnects += 1


class Redis:
    def __init__(self, **kwargs):
        self.kwargs = kwargs
        self.data = {}
        self.calls = []

    def exists(self, key):
        return 1 if key in self.data else 0

    def get(self, key):
        return self.data.get(key)

    def set(self, key, value):
        if key == "fail":
            return False
        self.data[key] = str(value)
        return True

    def delete(self, key):
        return 1 if self.data.pop(key, None) is not None else 0

    def mget(self, keys):
        self.calls.append(("mget", list(keys)))
        return [self.data.get(key) for key in keys]

    def mset(self, mapping):
        self.data.update({key: str(value) for key, value in mapping.items()})
        return True

    def msetnx(self, mapping):
        if any(key in self.data for key in mapping):
            return False
        return self.mset(mapping)

    def zadd(self, name, mapping, **kwargs):
        self.calls.append(("zadd", name, dict(mapping), kwargs))
        return len(mapping)

    def zincrby(self, name, amount, value):
        self.calls.append(("zincrby", name, amount, value))
        return float(amount)

    def setex(self, name, time, value):
        self.calls.append(("setex", name, time, value))
        return True

    def lrem(self, name, count, value):
        self.calls.append(("lrem", name, count, value))
        return 1
"#;

    struct FakeRedis<'py> {
        modules: Bound<'py, PyDict>,
        previous: Option<Bound<'py, PyAny>>,
    }

    fn reset_redis_class_state(py: Python<'_>) {
        let redis_type = py.get_type::<Redis>();
        for attribute in ["_conn", "_pool", "_counter"] {
            let _ = redis_type.delattr(attribute);
        }
    }

    impl<'py> FakeRedis<'py> {
        fn install(py: Python<'py>) -> Self {
            let modules = py
                .import(intern!(py, "sys"))
                .and_then(|sys| sys.getattr(intern!(py, "modules")))
                .and_then(|modules| Ok(modules.cast_into::<PyDict>()?))
                .expect("could not get sys.modules");
            let previous = modules
                .get_item("redis")
                .expect("could not look up the redis module");
            PyModule::from_code(py, FAKE_REDIS, c"fake_redis.py", c"redis")
                .expect("could not create the fake redis module");
            reset_redis_class_state(py);

            Self { modules, previous }
        }
    }

    impl Drop for FakeRedis<'_> {
        fn drop(&mut self) {
            reset_redis_class_state(self.modules.py());
            let _ = match &self.previous {
                Some(previous) => self.modules.set_item("redis", previous),
                None => self.modules.del_item("redis"),
            };
        }
    }

    #[derive(Debug, Clone, Copy)]
    struct RedisCvars {
        address: Option<&'static CStr>,
        database: Option<&'static CStr>,
        unix_socket: Option<&'static CStr>,
        password: Option<&'static CStr>,
    }

    fn default_cvars() -> RedisCvars {
        RedisCvars {
            address: Some(c"localhost:6380"),
            database: Some(c"3"),
            unix_socket: Some(c"0"),
            password: Some(c"secret"),
        }
    }

    fn with_cvar(
        engine: MockEngineBuilder,
        name: &'static str,
        value: Option<&'static CStr>,
    ) -> MockEngineBuilder {
        let Some(value) = value else {
            return engine.with_find_cvar(move |cmd| cmd == name, |_| None, 0..);
        };
        let mut raw_cvar = CVarBuilder::default()
            .string(value.as_ptr().cast_mut())
            .build()
            .expect("this should not happen");
        engine.with_find_cvar(
            move |cmd| cmd == name,
            move |_| CVar::try_from(raw_cvar.borrow_mut() as *mut cvar_t).ok(),
            0..,
        )
    }

    fn redis_engine(cvars: RedisCvars) -> MockEngineBuilder {
        let engine = with_cvar(
            MockEngineBuilder::default(),
            "qlx_redisAddress",
            cvars.address,
        );
        let engine = with_cvar(engine, "qlx_redisDatabase", cvars.database);
        let engine = with_cvar(engine, "qlx_redisUnixSocket", cvars.unix_socket);
        with_cvar(engine, "qlx_redisPassword", cvars.password)
    }

    fn owner_engine(owner: &'static CStr) -> MockEngineBuilder {
        with_cvar(MockEngineBuilder::default(), "qlx_owner", Some(owner))
    }

    fn with_fake_redis<F>(test: F)
    where
        F: for<'py> FnOnce(Python<'py>, Bound<'py, Redis>),
    {
        Python::attach(|py| {
            let _fake = FakeRedis::install(py);
            let plugin = test_plugin(py)
                .call0()
                .expect("could not create the plugin");
            let redis = Bound::new(py, Redis::py_new(py, plugin.as_any()))
                .expect("could not create the database");
            test(py, redis);
        });
    }

    fn with_redis<F>(mut engine: MockEngineBuilder, test: F)
    where
        F: for<'py> FnOnce(Python<'py>, Bound<'py, Redis>),
    {
        engine.run(|| with_fake_redis(test));
    }

    fn connected<'py>(redis: &Bound<'py, Redis>) -> Bound<'py, PyAny> {
        redis
            .connect_with_parameters("localhost", 0, false, None)
            .expect("could not connect")
    }

    fn kwarg(object: &Bound<'_, PyAny>, name: &str) -> String {
        object
            .getattr("kwargs")
            .and_then(|kwargs| kwargs.get_item(name))
            .map(|value| value.to_string())
            .expect("missing keyword argument")
    }

    fn stored(connection: &Bound<'_, PyAny>, key: &str) -> Option<String> {
        connection
            .getattr("data")
            .and_then(|data| data.get_item(key))
            .map(|value| value.to_string())
            .ok()
    }

    fn calls(connection: &Bound<'_, PyAny>) -> String {
        connection
            .getattr("calls")
            .map(|calls| calls.to_string())
            .expect("could not get calls")
    }

    fn error_details(py: Python<'_>, err: &PyErr) -> (String, String) {
        (
            err.get_type(py)
                .name()
                .map(|name| name.to_string())
                .unwrap_or_default(),
            err.value(py).to_string(),
        )
    }

    #[rstest]
    #[case(c"localhost:6380", "localhost", "6380")]
    #[case(c"localhost", "localhost", "6379")]
    #[case(c"localhost:", "localhost", "6379")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_cvars_uses_a_connection_pool(
        _pyshinqlx_setup: (),
        #[case] address: &'static CStr,
        #[case] host: &str,
        #[case] port: &str,
    ) {
        let cvars = RedisCvars {
            address: Some(address),
            ..default_cvars()
        };
        with_redis(redis_engine(cvars), |py, redis| {
            let connection = redis.connect().expect("could not connect");

            let pool = py
                .get_type::<Redis>()
                .getattr("_pool")
                .expect("no pool created");
            assert_eq!(kwarg(&pool, "host"), host);
            assert_eq!(kwarg(&pool, "port"), port);
            assert_eq!(kwarg(&pool, "db"), "3");
            assert_eq!(kwarg(&pool, "password"), "secret");
            assert_eq!(kwarg(&pool, "decode_responses"), "True");
            assert_eq!(kwarg(&connection, "decode_responses"), "True");
            assert!(
                connection
                    .getattr("kwargs")
                    .and_then(|kwargs| kwargs.get_item("connection_pool"))
                    .is_ok_and(|used_pool| used_pool.is(&pool))
            );
            assert!(redis.connect().is_ok_and(|again| again.is(&connection)));
            assert!(redis.getattr("_conn").is_ok_and(|conn| conn.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_unix_socket_cvar_does_not_use_a_pool(_pyshinqlx_setup: ()) {
        let cvars = RedisCvars {
            address: Some(c"/tmp/redis.sock"),
            unix_socket: Some(c"1"),
            ..default_cvars()
        };
        with_redis(redis_engine(cvars), |py, redis| {
            let connection = redis.connect().expect("could not connect");

            assert_eq!(kwarg(&connection, "unix_socket_path"), "/tmp/redis.sock");
            assert_eq!(kwarg(&connection, "db"), "3");
            assert_eq!(kwarg(&connection, "password"), "secret");
            assert_eq!(kwarg(&connection, "decode_responses"), "True");
            assert_eq!(kwarg(&connection, "socket_timeout"), "None");
            assert_eq!(kwarg(&connection, "protocol"), "2");
            assert!(py.get_type::<Redis>().getattr("_pool").is_err());
        });
    }

    #[rstest]
    #[case::address(
        RedisCvars { address: None, ..default_cvars() },
        "cvar qlx_redisAddress misconfigured"
    )]
    #[case::database_missing(
        RedisCvars { database: None, ..default_cvars() },
        "cvar qlx_redisDatabase misconfigured."
    )]
    #[case::database_not_a_number(
        RedisCvars { database: Some(c"abc"), ..default_cvars() },
        "cvar qlx_redisDatabase misconfigured."
    )]
    #[case::unix_socket(
        RedisCvars { unix_socket: None, ..default_cvars() },
        "cvar qlx_redisUnixSocket misconfigured."
    )]
    #[case::password(
        RedisCvars { password: None, ..default_cvars() },
        "cvar qlx_redisPassword misconfigured."
    )]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_misconfigured_cvars_fails(
        _pyshinqlx_setup: (),
        #[case] cvars: RedisCvars,
        #[case] message: &str,
    ) {
        with_redis(redis_engine(cvars), |py, redis| {
            let result = redis.connect();

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string() == message)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_without_main_engine_fails(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let result = redis.connect();

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_parameters_builds_an_instance_pool(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = redis
                .connect_with_parameters("db.example:6400", 2, false, Some("pw"))
                .expect("could not connect");

            let pool = redis.getattr("_pool").expect("no pool created");
            assert_eq!(kwarg(&pool, "host"), "db.example");
            assert_eq!(kwarg(&pool, "port"), "6400");
            assert_eq!(kwarg(&pool, "db"), "2");
            assert_eq!(kwarg(&pool, "password"), "pw");
            assert_eq!(kwarg(&pool, "decode_responses"), "True");
            assert!(
                redis
                    .connect_with_parameters("other:1", 9, false, None)
                    .is_ok_and(|again| again.is(&connection))
            );
            assert!(py.get_type::<Redis>().getattr("_conn").is_err());
        });
    }

    #[rstest]
    #[case("db.example", "6379")]
    #[case("db.example:", "6379")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_parameters_defaults_the_port(
        _pyshinqlx_setup: (),
        #[case] host: &str,
        #[case] port: &str,
    ) {
        with_fake_redis(|_, redis| {
            redis
                .connect_with_parameters(host, 0, false, None)
                .expect("could not connect");

            let pool = redis.getattr("_pool").expect("no pool created");
            assert_eq!(kwarg(&pool, "port"), port);
            assert_eq!(kwarg(&pool, "password"), "None");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_parameters_and_unix_socket_does_not_use_a_pool(_pyshinqlx_setup: ()) {
        with_fake_redis(|_, redis| {
            let connection = redis
                .connect_with_parameters("/tmp/other.sock", 1, true, Some("pw"))
                .expect("could not connect");

            assert_eq!(kwarg(&connection, "unix_socket_path"), "/tmp/other.sock");
            assert_eq!(kwarg(&connection, "db"), "1");
            assert_eq!(kwarg(&connection, "password"), "pw");
            assert_eq!(kwarg(&connection, "socket_timeout"), "None");
            assert_eq!(kwarg(&connection, "protocol"), "2");
            assert!(redis.getattr("_pool").is_ok_and(|pool| pool.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_with_host_argument_connects_to_that_host(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let kwargs = PyDict::new(py);
            kwargs
                .set_item("database", 4)
                .expect("this should not happen");

            let connection = redis
                .call_method("connect", ("db.example:6400",), Some(&kwargs))
                .expect("could not connect");

            let pool = redis.getattr("_pool").expect("no pool created");
            assert_eq!(kwarg(&pool, "host"), "db.example");
            assert_eq!(kwarg(&pool, "db"), "4");
            assert_eq!(kwarg(&connection, "decode_responses"), "True");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_disconnects_the_instance_pool(_pyshinqlx_setup: ()) {
        with_fake_redis(|_, redis| {
            connected(&redis);
            let pool = redis.getattr("_pool").expect("no pool created");

            assert!(redis.close().is_ok());

            assert_eq!(kwarg_free(&pool, "disconnects"), "1");
            assert!(redis.getattr("_conn").is_ok_and(|conn| conn.is_none()));
            assert!(redis.getattr("_pool").is_ok_and(|pool| pool.is_none()));
        });
    }

    fn kwarg_free(object: &Bound<'_, PyAny>, name: &str) -> String {
        object
            .getattr(name)
            .map(|value| value.to_string())
            .expect("missing attribute")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_flags_reads_all_flags_with_one_request(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            connection
                .getattr("data")
                .and_then(|data| {
                    data.set_item("minqlx:players:1:flags:mute", "1")?;
                    data.set_item("minqlx:players:2:flags:mute", "0")
                })
                .expect("could not prepare the data");
            let players = PyTuple::new(py, [1i64, 2, 3]).expect("could not create the players");

            let flags = RedisMethods::get_flags(&redis, players.as_any(), "mute", true);

            assert_eq!(
                flags.expect("could not read the flags"),
                [true, false, true]
            );
            assert_eq!(
                calls(&connection),
                "[('mget', ['minqlx:players:1:flags:mute', \
                'minqlx:players:2:flags:mute', 'minqlx:players:3:flags:mute'])]"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_flags_without_players_sends_no_request(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let players = PyTuple::empty(py);

            let flags = RedisMethods::get_flags(&redis, players.as_any(), "mute", false);

            assert_eq!(flags.expect("could not read the flags"), Vec::<bool>::new());
            assert_eq!(calls(&connection), "[]");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_shared_closes_the_default_connection_of_all_instances(_pyshinqlx_setup: ()) {
        with_redis(redis_engine(default_cvars()), |py, redis| {
            let plugin = test_plugin(py)
                .call0()
                .expect("could not create the plugin");
            let _other = Bound::new(py, Redis::py_new(py, plugin.as_any()))
                .expect("could not create the second database");
            redis.connect().expect("could not connect");
            let redis_type = py.get_type::<Redis>();
            let pool = redis_type.getattr("_pool").expect("no pool created");

            assert!(RedisMethods::close_shared(&redis).is_ok());

            assert_eq!(kwarg_free(&pool, "disconnects"), "1");
            assert!(redis_type.getattr("_conn").is_ok_and(|conn| conn.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_with_block_connects_and_closes(_pyshinqlx_setup: ()) {
        with_redis(redis_engine(default_cvars()), |py, redis| {
            let locals = PyDict::new(py);
            locals
                .set_item("db", &redis)
                .expect("could not create the locals");
            py.run(
                c"
with db as same:
    assert same is db
    assert same.r is not None
    pool = type(db)._pool
assert pool.disconnects == 1
",
                None,
                Some(&locals),
            )
            .expect("the with block failed");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_without_a_connection_succeeds(_pyshinqlx_setup: ()) {
        with_fake_redis(|_, redis| {
            assert!(redis.close().is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_of_the_last_instance_closes_the_default_connection(_pyshinqlx_setup: ()) {
        with_redis(redis_engine(default_cvars()), |py, redis| {
            redis.connect().expect("could not connect");
            let redis_type = py.get_type::<Redis>();
            let pool = redis_type.getattr("_pool").expect("no pool created");

            assert!(redis.close().is_ok());

            assert_eq!(kwarg_free(&pool, "disconnects"), "1");
            assert!(redis_type.getattr("_conn").is_ok_and(|conn| conn.is_none()));
            assert!(redis_type.getattr("_pool").is_ok_and(|pool| pool.is_none()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_keeps_the_default_connection_while_other_instances_use_it(_pyshinqlx_setup: ()) {
        with_redis(redis_engine(default_cvars()), |py, redis| {
            let plugin = test_plugin(py)
                .call0()
                .expect("could not create the plugin");
            let _other = Bound::new(py, Redis::py_new(py, plugin.as_any()))
                .expect("could not create the second database");
            let connection = redis.connect().expect("could not connect");

            assert!(redis.close().is_ok());

            assert!(
                py.get_type::<Redis>()
                    .getattr("_conn")
                    .is_ok_and(|conn| conn.is(&connection))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn creating_and_deleting_databases_counts_the_instances(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let redis_type = py.get_type::<Redis>();
            assert_eq!(kwarg_free(&redis_type, "_counter"), "1");

            let plugin = test_plugin(py)
                .call0()
                .expect("could not create the plugin");
            let other = Bound::new(py, Redis::py_new(py, plugin.as_any()))
                .expect("could not create the second database");
            assert_eq!(kwarg_free(&redis_type, "_counter"), "2");

            other.call_method0("__del__").expect("could not delete");
            assert_eq!(kwarg_free(&redis_type, "_counter"), "1");

            redis.call_method0("__del__").expect("could not delete");
            other.call_method0("__del__").expect("could not delete");
            assert_eq!(kwarg_free(&redis_type, "_counter"), "0");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn item_access_reads_writes_and_deletes_keys(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);

            assert!(redis.contains("key").is_ok_and(|contained| !contained));
            redis.set_item("key", "value").expect("could not set item");
            assert!(redis.contains("key").is_ok_and(|contained| contained));
            assert_eq!(stored(&connection, "key"), Some("value".to_string()));
            assert!(
                redis
                    .get_item("key")
                    .is_ok_and(|value| value.to_string() == "value")
            );

            redis.del_item("key").expect("could not delete item");
            assert!(redis.contains("key").is_ok_and(|contained| !contained));

            let missing_get = redis.get_item("key");
            assert!(
                missing_get.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)
                    && err.value(py).to_string()
                        == "\"The key 'key' is not present in the database.\"")
            );
            let missing_delete = redis.del_item("key");
            assert!(missing_delete.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn item_assignment_that_redis_rejects_fails(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            connected(&redis);

            let result = redis.set_item("fail", "value");

            assert!(result.is_err_and(|err| err.is_instance_of::<PyRuntimeError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unknown_attributes_are_looked_up_on_the_connection(_pyshinqlx_setup: ()) {
        with_fake_redis(|_, redis| {
            let connection = connected(&redis);

            assert!(redis.getattr("_pool").is_ok_and(|pool| !pool.is_none()));
            assert!(redis.getattr("r").is_ok_and(|r| r.is(&connection)));
            assert!(
                redis
                    .getattr("data")
                    .is_ok_and(|data| data.len().is_ok_and(|n| n == 0))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_permission_stores_the_level_per_steam_id(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            let connection = connected(&redis);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            redis
                .set_permission(&pyshinqlx_test_support::database_player(player.as_any()), 3)
                .expect("could not set permission");
            redis
                .set_permission(
                    &pyshinqlx_test_support::database_player(PyInt::new(py, 42).as_any()),
                    1,
                )
                .expect("could not set permission");

            assert_eq!(
                stored(&connection, "minqlx:players:1234567890:permission"),
                Some("3".to_string())
            );
            assert_eq!(
                stored(&connection, "minqlx:players:42:permission"),
                Some("1".to_string())
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_returns_zero_for_unknown_players(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            connected(&redis);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(player.as_any()))
                    .is_ok_and(|level| level == 0)
            );
            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(
                        PyInt::new(py, 42).as_any()
                    ))
                    .is_ok_and(|level| level == 0)
            );
            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(
                        PyString::new(py, "42").as_any()
                    ))
                    .is_ok_and(|level| level == 0)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_returns_stored_levels(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            let connection = connected(&redis);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            redis
                .set_permission(&pyshinqlx_test_support::database_player(player.as_any()), 4)
                .expect("could not set permission");
            redis
                .set_permission(
                    &pyshinqlx_test_support::database_player(PyInt::new(py, 42).as_any()),
                    2,
                )
                .expect("could not set permission");

            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(player.as_any()))
                    .is_ok_and(|level| level == 4)
            );
            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(
                        PyInt::new(py, 42).as_any()
                    ))
                    .is_ok_and(|level| level == 2)
            );
            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(
                        PyString::new(py, "42").as_any()
                    ))
                    .is_ok_and(|level| level == 2)
            );
            assert!(
                redis
                    .has_permission(&pyshinqlx_test_support::database_player(player.as_any()), 4)
                    .is_ok_and(|has| has)
            );
            assert!(
                redis
                    .has_permission(&pyshinqlx_test_support::database_player(player.as_any()), 5)
                    .is_ok_and(|has| !has)
            );
            drop(connection);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_of_the_owner_is_five(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"1234567890"), |py, redis| {
            connected(&redis);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(player.as_any()))
                    .is_ok_and(|level| level == 5)
            );
            assert!(
                redis
                    .get_permission(&pyshinqlx_test_support::database_player(
                        PyInt::new(py, 1234567890).as_any()
                    ))
                    .is_ok_and(|level| level == 5)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_with_an_invalid_player_fails(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            connected(&redis);

            let result = redis.get_permission(&pyshinqlx_test_support::database_player(
                PyString::new(py, "abc").as_any(),
            ));

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string()
                        == "Invalid player. Use either a shinqlx.Player instance or a SteamID64.")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_with_a_corrupt_stored_level_fails(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            let connection = connected(&redis);
            connection
                .getattr("data")
                .and_then(|data| data.set_item("minqlx:players:42:permission", "x"))
                .expect("could not store level");

            let result = redis.get_permission(&pyshinqlx_test_support::database_player(
                PyInt::new(py, 42).as_any(),
            ));

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string() == "invalid literal for int() with base 10: 'x'")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flags_are_stored_cleared_and_read(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let steam_id = PyInt::new(py, 42);

            assert!(
                redis
                    .get_flag(
                        &pyshinqlx_test_support::database_player(player.as_any()),
                        "admin",
                        true
                    )
                    .is_ok_and(|flag| flag)
            );
            assert!(
                redis
                    .get_flag(
                        &pyshinqlx_test_support::database_player(player.as_any()),
                        "admin",
                        false
                    )
                    .is_ok_and(|flag| !flag)
            );

            redis
                .set_flag(
                    &pyshinqlx_test_support::database_player(player.as_any()),
                    "admin",
                    true,
                )
                .expect("could not set flag");
            redis
                .set_flag(
                    &pyshinqlx_test_support::database_player(steam_id.as_any()),
                    "muted",
                    true,
                )
                .expect("could not set flag");
            assert_eq!(
                stored(&connection, "minqlx:players:1234567890:flags:admin"),
                Some("1".to_string())
            );
            assert_eq!(
                stored(&connection, "minqlx:players:42:flags:muted"),
                Some("1".to_string())
            );
            assert!(
                redis
                    .get_flag(
                        &pyshinqlx_test_support::database_player(player.as_any()),
                        "admin",
                        false
                    )
                    .is_ok_and(|flag| flag)
            );

            redis
                .clear_flag(
                    &pyshinqlx_test_support::database_player(player.as_any()),
                    "admin",
                )
                .expect("could not clear flag");
            assert_eq!(
                stored(&connection, "minqlx:players:1234567890:flags:admin"),
                Some("0".to_string())
            );
            assert!(
                redis
                    .get_flag(
                        &pyshinqlx_test_support::database_player(player.as_any()),
                        "admin",
                        true
                    )
                    .is_ok_and(|flag| !flag)
            );
            assert!(
                redis
                    .get_flag(
                        &pyshinqlx_test_support::database_player(steam_id.as_any()),
                        "muted",
                        false
                    )
                    .is_ok_and(|flag| flag)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn permissions_and_flags_are_stored_under_the_text_of_any_other_object(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);

            redis
                .set_permission(
                    &pyshinqlx_test_support::database_player(PyString::new(py, "abc").as_any()),
                    2,
                )
                .expect("could not set permission");
            redis
                .set_flag(
                    &pyshinqlx_test_support::database_player(PyFloat::new(py, 1.5).as_any()),
                    "muted",
                    true,
                )
                .expect("could not set flag");

            assert_eq!(
                stored(&connection, "minqlx:players:abc:permission"),
                Some("2".to_string())
            );
            assert_eq!(
                stored(&connection, "minqlx:players:1.5:flags:muted"),
                Some("1".to_string())
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_permission_with_a_number_that_is_no_int_fails(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            connected(&redis);

            let result = redis.get_permission(&pyshinqlx_test_support::database_player(
                PyFloat::new(py, 42.0).as_any(),
            ));

            assert!(
                result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)
                    && err.value(py).to_string()
                        == "Invalid player. Use either a shinqlx.Player instance or a SteamID64.")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mset_accepts_a_dict_and_keyword_arguments(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let dict = PyDict::new(py);
            dict.set_item("a", 1).expect("this should not happen");
            let kwargs = PyDict::new(py);
            kwargs.set_item("b", 2).expect("this should not happen");

            redis
                .mset(
                    &PyTuple::new(py, [dict]).expect("this should not happen"),
                    Some(&kwargs),
                )
                .expect("could not mset");

            assert_eq!(stored(&connection, "a"), Some("1".to_string()));
            assert_eq!(stored(&connection, "b"), Some("2".to_string()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mset_and_msetnx_reject_other_positional_arguments(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            connected(&redis);
            let two_args = PyTuple::new(py, [1, 2]).expect("this should not happen");
            let not_a_dict = PyTuple::new(py, [1]).expect("this should not happen");

            for (result, message) in [
                (
                    redis.mset(&two_args, None),
                    "MSET requires **kwargs or a single dict arg",
                ),
                (
                    redis.mset(&not_a_dict, None),
                    "MSET requires **kwargs or a single dict arg",
                ),
                (
                    redis.msetnx(&two_args, None),
                    "MSETNX requires **kwargs or a single dict arg",
                ),
                (
                    redis.msetnx(&not_a_dict, None),
                    "MSETNX requires **kwargs or a single dict arg",
                ),
            ] {
                let err = result.expect_err("should have been rejected");
                assert_eq!(error_details(py, &err), redis_error_details(message));
            }
        });
    }

    fn redis_error_details(message: &str) -> (String, String) {
        ("RedisError".to_string(), message.to_string())
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn msetnx_only_sets_keys_that_do_not_exist(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let kwargs = PyDict::new(py);
            kwargs.set_item("a", 1).expect("this should not happen");

            let first = redis
                .msetnx(&PyTuple::empty(py), Some(&kwargs))
                .expect("could not msetnx");
            let second = redis
                .msetnx(&PyTuple::empty(py), Some(&kwargs))
                .expect("could not msetnx");

            assert_eq!(first.to_string(), "True");
            assert_eq!(second.to_string(), "False");
            assert_eq!(stored(&connection, "a"), Some("1".to_string()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn zadd_passes_a_dict_and_keyword_arguments_through(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let scores = PyDict::new(py);
            scores.set_item("a", 1).expect("this should not happen");
            let kwargs = PyDict::new(py);
            kwargs.set_item("nx", true).expect("this should not happen");

            redis
                .zadd(
                    "z",
                    &PyTuple::new(py, [scores]).expect("this should not happen"),
                    Some(&kwargs),
                )
                .expect("could not zadd");

            assert_eq!(
                calls(&connection),
                "[('zadd', 'z', {'a': 1}, {'nx': True})]"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn zadd_converts_score_and_value_pairs_to_a_mapping(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let pairs = PyTuple::new(py, [10, 1, 20, 2]).expect("this should not happen");

            redis.zadd("z", &pairs, None).expect("could not zadd");

            assert_eq!(
                calls(&connection),
                "[('zadd', 'z', {'1': '10', '2': '20'}, {})]"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn zadd_rejects_an_odd_number_of_arguments(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            connected(&redis);
            let odd = PyTuple::new(py, [1, 2, 3]).expect("this should not happen");

            let err = redis
                .zadd("z", &odd, None)
                .expect_err("should have been rejected");

            assert_eq!(
                error_details(py, &err),
                redis_error_details("ZADD requires an equal number of values and scores")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn zincrby_passes_value_and_amount_by_name(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let explicit = PyDict::new(py);
            explicit
                .set_item("value", "m")
                .expect("this should not happen");
            explicit
                .set_item("amount", 2)
                .expect("this should not happen");
            let defaulted = PyDict::new(py);
            defaulted
                .set_item("value", "n")
                .expect("this should not happen");

            redis
                .call_method("zincrby", ("z",), Some(&explicit))
                .expect("could not zincrby");
            redis
                .call_method("zincrby", ("z",), Some(&defaulted))
                .expect("could not zincrby");

            assert_eq!(
                calls(&connection),
                "[('zincrby', 'z', 2, 'm'), ('zincrby', 'z', 1, 'n')]"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setex_passes_value_and_time_by_name(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let kwargs = PyDict::new(py);
            kwargs
                .set_item("value", "v")
                .expect("this should not happen");
            kwargs.set_item("time", 60).expect("this should not happen");

            redis
                .call_method("setex", ("k",), Some(&kwargs))
                .expect("could not setex");

            assert_eq!(calls(&connection), "[('setex', 'k', 60, 'v')]");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn lrem_takes_value_and_an_optional_count_by_name(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let only_value = PyDict::new(py);
            only_value
                .set_item("value", "v")
                .expect("this should not happen");
            let with_count = PyDict::new(py);
            with_count
                .set_item("value", "w")
                .expect("this should not happen");
            with_count
                .set_item("count", 2)
                .expect("this should not happen");

            redis
                .call_method("lrem", ("l",), Some(&only_value))
                .expect("could not lrem");
            redis
                .call_method("lrem", ("l",), Some(&with_count))
                .expect("could not lrem");

            assert_eq!(
                calls(&connection),
                "[('lrem', 'l', 0, 'v'), ('lrem', 'l', 2, 'w')]"
            );
        });
    }

    #[rstest]
    #[case("lrem", ("l", 2, "v"))]
    #[case("setex", ("k", 60, "v"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn positional_calls_are_rejected_to_keep_the_calls_unambiguous(
        _pyshinqlx_setup: (),
        #[case] method: &str,
        #[case] arguments: (&str, i32, &str),
    ) {
        with_fake_redis(|py, redis| {
            connected(&redis);

            let result = redis.call_method1(method, arguments);

            assert!(result.is_err_and(|err| err.is_instance_of::<PyTypeError>(py)));
        });
    }

    #[rstest]
    #[case("zincrby", "amount", Some("1"))]
    #[case("lrem", "count", Some("0"))]
    #[case("lrem", "value", None)]
    #[case("setex", "time", None)]
    #[case("connect", "database", Some("0"))]
    #[case("get_flag", "default", Some("False"))]
    #[case("has_permission", "level", Some("5"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn python_signatures_expose_the_defaults(
        _pyshinqlx_setup: (),
        #[case] method: &str,
        #[case] parameter: &str,
        #[case] default: Option<&str>,
    ) {
        Python::attach(|py| {
            let signature = py
                .import("inspect")
                .and_then(|inspect| {
                    inspect.call_method1("signature", (py.get_type::<Redis>().getattr(method)?,))
                })
                .unwrap_or_else(|err| panic!("no signature for {method}: {err}"));

            let parameter = signature
                .getattr("parameters")
                .and_then(|parameters| parameters.get_item(parameter))
                .expect("parameter missing in the signature");
            let default_value = parameter
                .getattr("default")
                .expect("parameter without default attribute");
            let empty = py
                .import("inspect")
                .and_then(|inspect| inspect.getattr("Parameter"))
                .and_then(|parameter_class| parameter_class.getattr("empty"))
                .expect("could not get the empty marker");

            match default {
                Some(expected) => assert_eq!(default_value.to_string(), expected),
                None => assert!(default_value.is(&empty)),
            }
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setex_replaces_the_misnamed_setx(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let redis_type = py.get_type::<Redis>();

            assert!(redis_type.hasattr("setex").is_ok_and(|has| has));
            assert!(redis_type.hasattr("setx").is_ok_and(|has| !has));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn permissions_can_be_managed_from_python(_pyshinqlx_setup: ()) {
        with_redis(owner_engine(c"76561198000000001"), |py, redis| {
            connected(&redis);

            redis
                .call_method1("set_permission", (42, 3))
                .expect("could not set permission");

            assert!(
                redis
                    .call_method1("get_permission", (42,))
                    .is_ok_and(|level| level.to_string() == "3")
            );
            assert!(
                redis
                    .call_method1("has_permission", (42,))
                    .is_ok_and(|has| has.to_string() == "False")
            );
            assert!(
                redis
                    .call_method1("has_permission", (42, 3))
                    .is_ok_and(|has| has.to_string() == "True")
            );
            assert!(
                redis
                    .call_method1("get_permission", ("not a number",))
                    .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flags_can_be_managed_from_python(_pyshinqlx_setup: ()) {
        with_fake_redis(|_py, redis| {
            let connection = connected(&redis);

            redis
                .call_method1("set_flag", (42, "flag"))
                .expect("could not set the flag");
            assert_eq!(
                stored(&connection, "minqlx:players:42:flags:flag"),
                Some("1".to_string())
            );
            assert!(
                redis
                    .call_method1("get_flag", (42, "flag"))
                    .is_ok_and(|flag| flag.to_string() == "True")
            );

            redis
                .call_method1("set_flag", (42, "flag", false))
                .expect("could not clear the flag");
            assert!(
                redis
                    .call_method1("get_flag", (42, "flag"))
                    .is_ok_and(|flag| flag.to_string() == "False")
            );
            assert!(
                redis
                    .call_method1("get_flag", (42, "unknown", true))
                    .is_ok_and(|flag| flag.to_string() == "True")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_from_python_without_a_host_uses_the_cvars(_pyshinqlx_setup: ()) {
        with_redis(redis_engine(default_cvars()), |_py, redis| {
            let connection = redis
                .call_method0("connect")
                .expect("could not connect from python");

            assert_eq!(kwarg(&connection, "decode_responses"), "True");
            assert!(redis.connect().is_ok_and(|again| again.is(&connection)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn close_from_python_returns_none(_pyshinqlx_setup: ()) {
        with_fake_redis(|_py, redis| {
            connected(&redis);

            assert!(
                redis
                    .call_method0("close")
                    .is_ok_and(|result| result.is_none())
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mset_msetnx_and_zadd_can_be_called_from_python(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let connection = connected(&redis);
            let kwargs = PyDict::new(py);
            kwargs.set_item("a", 1).expect("this should not happen");

            redis
                .call_method("mset", (), Some(&kwargs))
                .expect("could not mset");
            let msetnx_result = redis
                .call_method("msetnx", (), Some(&kwargs))
                .expect("could not msetnx");
            redis
                .call_method1("zadd", ("z", 10, 1, 20, 2))
                .expect("could not zadd");

            assert_eq!(stored(&connection, "a"), Some("1".to_string()));
            assert_eq!(msetnx_result.to_string(), "False");
            assert_eq!(
                calls(&connection),
                "[('zadd', 'z', {'1': '10', '2': '20'}, {})]"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_logger_is_delegated_to_the_abstract_database(_pyshinqlx_setup: ()) {
        with_fake_redis(|_py, redis| {
            assert!(
                AbstractDatabaseMethods::get_logger(&redis)
                    .is_ok_and(|logger| logger.hasattr("name").is_ok_and(|has| has))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn connect_fails_when_the_redis_module_is_missing(_pyshinqlx_setup: ()) {
        with_fake_redis(|py, redis| {
            let modules = py
                .import(intern!(py, "sys"))
                .and_then(|sys| sys.getattr(intern!(py, "modules")))
                .expect("could not get sys.modules");
            modules
                .set_item("redis", py.None())
                .expect("could not hide the redis module");

            let result = redis.connect_with_parameters("localhost", 0, false, None);

            assert!(result.is_err_and(|err| err.is_instance_of::<PyImportError>(py)));
        });
    }
}
