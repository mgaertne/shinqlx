use crate::composition;
use crate::python::prelude::*;

/// Prints text on the console.
#[pyfunction]
#[pyo3(name = "console_print")]
pub(crate) fn pyshinqlx_console_print(py: Python<'_>, text: &str) {
    py.detach(|| {
        let formatted_string = format!("{text}\n");
        let _ = composition::console().print_dispatched(&formatted_string);
    })
}

#[cfg(test)]
mod console_print_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_console_print;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn console_print_forwards_to_ql_engine(_pyshinqlx_setup: ()) {
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        Python::attach(|py| {
            pyshinqlx_console_print(py, "asdf");
        });

        assert_eq!(
            console.printed(),
            ["asdf
"]
        );
    }
}
