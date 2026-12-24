use crate::composition;
use crate::python::prelude::*;

/// Sets a cvar if no cvar is already set.
#[pyfunction]
#[pyo3(name = "set_cvar_once")]
#[pyo3(signature = (name, value, flags=0), text_signature = "(name, value, flags=0)")]
pub(crate) fn pyshinqlx_set_cvar_once(
    py: Python<'_>,
    name: &str,
    value: &Bound<'_, PyAny>,
    flags: i32,
) -> PyResult<bool> {
    set_cvar_once(py, name, &value.to_string(), flags)
}

/// Creates the cvar with the value unless it exists already.
pub(crate) fn set_cvar_once(py: Python<'_>, name: &str, value: &str, flags: i32) -> PyResult<bool> {
    py.detach(|| {
        let cvars = composition::cvars();
        if cvars.get(name)?.is_some() {
            return Ok(false);
        }

        cvars.create(name, value, Some(flags))?;
        Ok(true)
    })
}

#[cfg(test)]
mod set_cvar_once_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::{PyDict, PyInt, PyString};
    use pyo3::wrap_pyfunction;
    use rstest::rstest;

    use crate::composition;
    use crate::engine::types::cvar_flags;
    use crate::python::embed::pyshinqlx_set_cvar_once;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_once_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_cvar_once(
                py,
                "sv_maxclients",
                PyString::intern(py, "64").as_any(),
                0,
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_once_for_not_existing_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar_once(
                py,
                "sv_maxclients",
                PyInt::new(py, 64i32).as_any(),
                cvar_flags::CVAR_ROM as i32,
            )
        })
        .unwrap();

        assert_eq!(result, true);
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("64".into()))
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_once_takes_the_parameter_names_of_minqlx(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default());

        let result = Python::attach(|py| -> PyResult<bool> {
            let function = wrap_pyfunction!(pyshinqlx_set_cvar_once, py)?;
            let kwargs = PyDict::new(py);
            kwargs.set_item("name", "sv_maxclients")?;
            kwargs.set_item("value", "64")?;
            function.call((), Some(&kwargs))?.extract()
        });

        assert!(result.is_ok_and(|value| value));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_once_for_already_existing_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("sv_maxclients", "16"));

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar_once(
                py,
                "sv_maxclients",
                PyString::intern(py, "64").as_any(),
                cvar_flags::CVAR_ROM as i32,
            )
        })
        .unwrap();

        assert_eq!(result, false);
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("16".into()))
        );
    }
}
