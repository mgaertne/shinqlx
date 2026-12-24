use crate::composition;
use crate::python::prelude::*;

/// Sets a cvar with minimum and maximum values.
#[pyfunction]
#[pyo3(name = "set_cvar_limit")]
#[pyo3(signature = (cvar, value, min, max, flags=None), text_signature = "(cvar, value, min, max, flags=None)")]
pub(crate) fn pyshinqlx_set_cvar_limit(
    py: Python<'_>,
    cvar: &str,
    value: &str,
    min: &str,
    max: &str,
    flags: Option<i32>,
) -> PyResult<()> {
    py.detach(|| Ok(composition::cvars().create_limited(cvar, value, min, max, flags)?))
}

#[cfg(test)]
mod set_cvar_limit_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::composition;
    use crate::engine::types::cvar_flags;
    use crate::python::embed::pyshinqlx_set_cvar_limit;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_cvar_limit(py, "sv_maxclients", "64", "1", "64", None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_forwards_parameters_to_the_cvar_store(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default();
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar_limit(
                py,
                "sv_maxclients",
                "64",
                "1",
                "64",
                Some(cvar_flags::CVAR_CHEAT as i32),
            )
        });

        assert!(result.is_ok());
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
}
