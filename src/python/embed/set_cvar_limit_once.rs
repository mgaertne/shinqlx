use crate::composition;
use crate::python::prelude::*;

/// Sets a cvar with minimum and maximum values if no cvar is already set.
#[pyfunction]
#[pyo3(name = "set_cvar_limit_once")]
#[pyo3(
    signature = (name, value, minimum, maximum, flags=0),
    text_signature = "(name, value, minimum, maximum, flags=0)"
)]
pub(crate) fn pyshinqlx_set_cvar_limit_once(
    py: Python<'_>,
    name: &str,
    value: &str,
    minimum: &str,
    maximum: &str,
    flags: i32,
) -> PyResult<bool> {
    py.detach(|| {
        let cvars = composition::cvars();
        if cvars.get(name)?.is_some() {
            return Ok(false);
        }
        cvars.create_limited(name, value, minimum, maximum, Some(flags))?;

        Ok(true)
    })
}

#[cfg(test)]
mod set_cvar_limit_once_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use pyo3::types::PyDict;
    use pyo3::wrap_pyfunction;
    use rstest::rstest;

    use crate::composition;
    use crate::engine::types::cvar_flags;
    use crate::python::embed::pyshinqlx_set_cvar_limit_once;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_cvar_limit_once(py, "sv_maxclients", "64", "1", "64", 0);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_once_when_no_previous_value_is_set(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default();
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar_limit_once(
                py,
                "sv_maxclients",
                "64",
                "1",
                "64",
                cvar_flags::CVAR_CHEAT as i32,
            )
        });

        assert!(result.is_ok_and(|value| value));
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("64".into()))
        );
        assert_eq!(
            cvars.limits_of("sv_maxclients"),
            Some(("1".into(), "64".into()))
        );
        assert_eq!(
            cvars.flags_of("sv_maxclients"),
            Some(cvar_flags::CVAR_CHEAT as i32)
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_once_takes_the_parameter_names_of_minqlx(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default();
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| -> PyResult<bool> {
            let function = wrap_pyfunction!(pyshinqlx_set_cvar_limit_once, py)?;
            let kwargs = PyDict::new(py);
            kwargs.set_item("name", "sv_maxclients")?;
            kwargs.set_item("value", "64")?;
            kwargs.set_item("minimum", "1")?;
            kwargs.set_item("maximum", "64")?;
            function.call((), Some(&kwargs))?.extract()
        });

        assert!(result.is_ok_and(|value| value));
        assert_eq!(cvars.flags_of("sv_maxclients"), Some(0));
        assert_eq!(
            cvars.limits_of("sv_maxclients"),
            Some(("1".into(), "64".into()))
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_once_for_already_existing_cvar(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default().with("sv_maxclients", "16");
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar_limit_once(
                py,
                "sv_maxclients",
                "64",
                "1",
                "64",
                cvar_flags::CVAR_ROM as i32,
            )
        })
        .unwrap();

        assert_eq!(result, false);
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("16".into()))
        );
        assert_eq!(cvars.limits_of("sv_maxclients"), None);
    }
}
