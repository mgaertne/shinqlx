use crate::python;
use crate::python::prelude::*;

/// Sets a cvar.
#[pyfunction]
#[pyo3(name = "set_cvar")]
#[pyo3(signature = (cvar, value, flags=None), text_signature = "(cvar, value, flags=None)")]
pub(crate) fn pyshinqlx_set_cvar(
    py: Python<'_>,
    cvar: &str,
    value: &str,
    flags: Option<i32>,
) -> PyResult<bool> {
    py.detach(|| python::set_cvar(cvar, value, flags))
}

#[cfg(test)]
mod set_cvar_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::composition;
    use crate::engine::types::cvar_flags;
    use crate::python::embed::pyshinqlx_set_cvar;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_cvar(py, "sv_maxclients", "64", None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_for_not_existing_cvar(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default();
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar(py, "sv_maxclients", "64", Some(cvar_flags::CVAR_ROM as i32))
        });

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("64".into()))
        );
        assert_eq!(
            cvars.flags_of("sv_maxclients"),
            Some(cvar_flags::CVAR_ROM as i32)
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_for_already_existing_cvar(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default().with("sv_maxclients", "16");
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| {
            pyshinqlx_set_cvar(py, "sv_maxclients", "64", Some(cvar_flags::CVAR_ROM as i32))
        });

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(
            composition::cvars().get("sv_maxclients"),
            Ok(Some("64".into()))
        );
        assert_eq!(cvars.was_forced("sv_maxclients"), Some(false));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_with_flags_minus_one_forces_the_value(_pyshinqlx_setup: ()) {
        let cvars = MemoryCvars::default().with("sv_maxclients", "16");
        let _guard = replace_cvars(cvars.clone());

        let result = Python::attach(|py| pyshinqlx_set_cvar(py, "sv_maxclients", "64", Some(-1)));

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(cvars.was_forced("sv_maxclients"), Some(true));
    }
}
