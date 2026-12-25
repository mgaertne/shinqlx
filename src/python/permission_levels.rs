use log::warn;
use pyo3::intern;

use super::{Plugin, owner};
use crate::domain::permission_levels::PermissionLevels;
use crate::python::prelude::*;

/// The permission levels of the players as the database of the plugins knows them.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PythonPermissionLevels;

impl PermissionLevels for PythonPermissionLevels {
    fn is_owner(&self, steam_id: i64) -> bool {
        owner().ok().flatten() == Some(steam_id)
    }

    fn level(&self, steam_id: i64) -> i32 {
        Python::attach(|py| database_level(py, steam_id)).unwrap_or_else(|err| {
            warn!(
                target: "shinqlx",
                func = "level";
                "Could not read the permission level of {steam_id}: {err}"
            );
            0
        })
    }
}

fn database_level(py: Python<'_>, steam_id: i64) -> PyResult<i32> {
    let database_class = py.get_type::<Plugin>().getattr(intern!(py, "database"))?;
    if database_class.is_none() {
        return Ok(0);
    }

    // The database only needs the plugin for its logger, and the levels do not belong to a plugin.
    database_class
        .call1((py.None(),))?
        .call_method1(intern!(py, "get_permission"), (steam_id,))?
        .extract::<Option<i32>>()
        .map(Option::unwrap_or_default)
}

#[cfg(test)]
mod python_permission_levels_tests {
    use pretty_assertions::assert_eq;
    use pyo3::types::PyDict;
    use rstest::rstest;

    use super::PythonPermissionLevels;
    use crate::composition;
    use crate::domain::permission_levels::PermissionLevels;
    use crate::python::Plugin;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::RestoredAttribute;
    use crate::test_prelude::*;

    fn database_class<'py>(py: Python<'py>, body: &str) -> Bound<'py, PyAny> {
        let locals = PyDict::new(py);
        let code = alloc::ffi::CString::new(format!(
            "class levels_db:\n    def __init__(self, plugin):\n        pass\n    def get_permission(self, player):\n        {body}\n"
        ))
        .expect("this should not happen");
        py.run(&code, Some(&locals), Some(&locals))
            .expect("this should not happen");
        locals
            .get_item("levels_db")
            .expect("this should not happen")
            .expect("this should not happen")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_level_comes_from_the_database_of_the_plugins(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let _restore_database =
                RestoredAttribute::capture(py.get_type::<Plugin>().as_any(), "database");
            py.get_type::<Plugin>()
                .setattr("database", database_class(py, "return 3"))
                .expect("this should not happen");

            assert_eq!(PythonPermissionLevels.level(1234), 3);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn an_unknown_player_has_no_level(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let _restore_database =
                RestoredAttribute::capture(py.get_type::<Plugin>().as_any(), "database");
            py.get_type::<Plugin>()
                .setattr("database", database_class(py, "return None"))
                .expect("this should not happen");

            assert_eq!(PythonPermissionLevels.level(1234), 0);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_failing_database_leaves_the_player_without_a_level(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let _restore_database =
                RestoredAttribute::capture(py.get_type::<Plugin>().as_any(), "database");
            py.get_type::<Plugin>()
                .setattr("database", database_class(py, "raise RuntimeError('down')"))
                .expect("this should not happen");

            assert_eq!(PythonPermissionLevels.level(1234), 0);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn without_a_database_nobody_has_a_level(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let _restore_database =
                RestoredAttribute::capture(py.get_type::<Plugin>().as_any(), "database");
            py.get_type::<Plugin>()
                .setattr("database", py.None())
                .expect("this should not happen");

            assert_eq!(PythonPermissionLevels.level(1234), 0);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_owner_is_the_player_of_the_cvar_qlx_owner(_pyshinqlx_setup: ()) {
        let _cvars = composition::replace_cvars(MemoryCvars::default().with("qlx_owner", "1234"));

        assert!(PythonPermissionLevels.is_owner(1234));
        assert!(!PythonPermissionLevels.is_owner(4321));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn without_an_owner_nobody_is_the_owner(_pyshinqlx_setup: ()) {
        let _cvars = composition::replace_cvars(MemoryCvars::default());

        assert!(!PythonPermissionLevels.is_owner(1234));
    }
}
