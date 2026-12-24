use crate::python;
use crate::python::prelude::*;

/// Gets a cvar.
#[pyfunction]
#[pyo3(name = "get_cvar")]
pub(crate) fn pyshinqlx_get_cvar(_py: Python<'_>, cvar: &str) -> PyResult<Option<String>> {
    python::get_cvar(cvar)
}

#[cfg(test)]
mod get_cvar_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_get_cvar;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_cvar_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_cvar(py, "sv_maxclients");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_cvar_when_cvar_not_found(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default());

        let result =
            Python::attach(|py| pyshinqlx_get_cvar(py, "asdf")).expect("result was not OK");
        assert!(result.is_none());
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_cvar_when_cvar_is_found(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("sv_maxclients", "16"));

        let result = Python::attach(|py| pyshinqlx_get_cvar(py, "sv_maxclients"))
            .expect("result was not OK");
        assert!(result.as_ref().is_some_and(|cvar| cvar == "16"));
    }
}
