use crate::python;
use crate::python::prelude::*;

/// Sets a configstring and sends it to all the players on the server.
#[pyfunction]
#[pyo3(name = "set_configstring")]
pub(crate) fn pyshinqlx_set_configstring(
    py: Python<'_>,
    config_id: u16,
    value: &str,
) -> PyResult<()> {
    py.detach(|| python::set_configstring(config_id, value))
}

#[cfg(test)]
mod set_configstring_tests {
    use pyo3::exceptions::PyValueError;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_set_configstring;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_configstring_with_index_out_of_bounds(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_configstring(py, 2048, "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_configstring_with_proper_index(_pyshinqlx_setup: ()) {
        let configstrings = MemoryConfigstrings::default();
        let _configstrings = replace_configstrings(configstrings.clone());

        let result = Python::attach(|py| pyshinqlx_set_configstring(py, 666, "asdf"));

        assert!(result.is_ok());
        assert_eq!(configstrings.get(666), Ok("asdf".to_string()));
    }
}
