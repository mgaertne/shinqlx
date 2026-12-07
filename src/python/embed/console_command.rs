use crate::{python, python::prelude::*};

/// Executes a command as if it was executed from the server console.
#[pyfunction]
#[pyo3(name = "console_command")]
pub(crate) fn pyshinqlx_console_command(py: Python<'_>, cmd: &str) -> PyResult<()> {
    py.detach(|| python::console_command(cmd))
}

#[cfg(test)]
mod console_command_tests {
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::{
        python::{embed::pyshinqlx_console_command, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn console_command_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_console_command(py, "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn console_command_with_main_engine_set(_pyshinqlx_setup: ()) {
        let _console = replace_console(MemoryConsole::default().expecting("asdf", 1));
        MockEngineBuilder::default().run(|| {
            let result = Python::attach(|py| pyshinqlx_console_command(py, "asdf"));
            assert!(result.is_ok());
        });
    }
}
