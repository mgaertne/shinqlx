use crate::composition;
use crate::python::prelude::*;

/// Adds a console command that will be handled by Python code.
#[pyfunction]
#[pyo3(name = "add_console_command")]
pub(crate) fn pyshinqlx_add_console_command(py: Python<'_>, command: &str) -> PyResult<()> {
    py.detach(|| Ok(composition::console().add_python_command(command)?))
}

#[cfg(test)]
mod add_console_command_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_add_console_command;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn add_console_command_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_add_console_command(py, "slap");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn add_console_command_adds_py_command_to_main_engine(_pyshinqlx_setup: ()) {
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        let result = Python::attach(|py| pyshinqlx_add_console_command(py, "asdf"));

        assert!(result.is_ok());
        assert_eq!(console.python_commands(), ["asdf"]);
    }
}
