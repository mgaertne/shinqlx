use crate::{python, python::prelude::*};

/// Gets a configstring.
#[pyfunction]
#[pyo3(name = "get_configstring")]
pub(crate) fn pyshinqlx_get_configstring(_py: Python<'_>, config_id: u16) -> PyResult<String> {
    python::get_configstring(config_id)
}

#[cfg(test)]
mod get_configstring_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        engine::types::MAX_CONFIGSTRINGS,
        python::{embed::pyshinqlx_get_configstring, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_configstring_for_too_large_configstring_id(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_configstring(py, MAX_CONFIGSTRINGS as u16 + 1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_configstring_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_configstring(py, 666);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_configstring_forwards_call_to_engine(_pyshinqlx_setup: ()) {
        let _configstrings =
            replace_configstrings(MemoryConfigstrings::default().with(666, "asdf".to_string()));
        MockEngineBuilder::default().run(|| {
            let result = Python::attach(|py| pyshinqlx_get_configstring(py, 666));
            assert_eq!(result.expect("result was not OK"), "asdf");
        });
    }
}
