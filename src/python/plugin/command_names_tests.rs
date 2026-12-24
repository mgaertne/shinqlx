use alloc::ffi::CString;
use core::ffi::CStr;

use pyo3::types::PyDict;
use rstest::rstest;

use crate::python::prelude::*;
use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
use crate::python::pyshinqlx_test_support::ReplacedGlobal;
use crate::python::{COMMANDS, Command, CommandInvoker, pyshinqlx_test_support};
use crate::test_prelude::*;

/// Runs `code` with `Command`, a plugin instance `plugin` and a command handler `handler`.
fn run_with_plugin(code: &CStr) {
    Python::attach(|py| {
        let _commands = ReplacedGlobal::new(
            &COMMANDS,
            Some(Py::new(py, CommandInvoker::py_new()).expect("could not create the invoker")),
        );
        let globals = PyDict::new(py);
        globals
            .set_item("Command", py.get_type::<Command>())
            .expect("Command was not set");
        globals
            .set_item(
                "plugin",
                pyshinqlx_test_support::test_plugin(py)
                    .call0()
                    .expect("could not create the plugin"),
            )
            .expect("plugin was not set");
        globals
            .set_item(
                "handler",
                pyshinqlx_test_support::python_function_returning(py, &py.None()),
            )
            .expect("handler was not set");
        if let Err(error) = py.run(code, Some(&globals), None) {
            panic!("{error}");
        }
    });
}

#[rstest]
#[case("'Foo'", "['foo']")]
#[case("['Foo', 'BAR']", "['foo', 'bar']")]
#[case("('A', 'b')", "['a', 'b']")]
#[case("[]", "[]")]
#[case("42", "[]")]
#[case("None", "[]")]
#[case("{'set'}", "[]")]
#[case("iter(['it'])", "[]")]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_command_reads_its_names(_pyshinqlx_setup: (), #[case] name: &str, #[case] names: &str) {
    let code = format!(
        "command = Command(plugin, {}, handler, 0, None, None, False, 0, True, '')\n\
         assert command.name == {}, command.name",
        name, names
    );
    run_with_plugin(&CString::new(code).expect("the code has no NUL"));
}

#[rstest]
#[case("'Foo'", "['foo']")]
#[case("42", "[]")]
#[cfg_attr(miri, ignore)]
#[serial]
fn add_command_reads_the_names_like_command(
    _pyshinqlx_setup: (),
    #[case] name: &str,
    #[case] names: &str,
) {
    let code = format!(
        "plugin.add_command({}, handler)\n\
         assert [command.name for command in plugin.commands] == [{}]",
        name, names
    );
    run_with_plugin(&CString::new(code).expect("the code has no NUL"));
}

#[rstest]
#[case("['BAR', 'Foo']", 0)]
#[case("('foo', 'bar')", 0)]
#[case("'foo'", 1)]
#[case("['foo', 'bar', 'baz']", 1)]
#[case("42", 1)]
#[cfg_attr(miri, ignore)]
#[serial]
fn remove_command_matches_all_names_in_any_order(
    _pyshinqlx_setup: (),
    #[case] name: &str,
    #[case] left: usize,
) {
    let code = format!(
        "plugin.add_command(['foo', 'bar'], handler)\n\
         plugin.remove_command({}, handler)\n\
         assert len(plugin.commands) == {left}",
        name
    );
    run_with_plugin(&CString::new(code).expect("the code has no NUL"));
}

#[rstest]
#[case("['foo', 'foo']", "['foo', 'bar']", 1)]
#[case("['foo', 'bar']", "['foo', 'foo']", 1)]
#[case("['foo', 'foo']", "['foo', 'foo']", 0)]
#[cfg_attr(miri, ignore)]
#[serial]
fn remove_command_counts_repeated_names(
    _pyshinqlx_setup: (),
    #[case] added: &str,
    #[case] removed: &str,
    #[case] left: usize,
) {
    let code = format!(
        "plugin.add_command({added}, handler)\n\
         plugin.remove_command({removed}, handler)\n\
         assert len(plugin.commands) == {left}",
    );
    run_with_plugin(&CString::new(code).expect("the code has no NUL"));
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_refused_duplicate_is_not_kept_by_the_plugin(_pyshinqlx_setup: ()) {
    run_with_plugin(
        c"plugin.add_command(['foo', 'bar'], handler)
try:
    plugin.add_command(('Bar', 'foo'), handler)
except ValueError:
    pass
else:
    raise AssertionError('accepted')
assert [command.name for command in plugin.commands] == [['foo', 'bar']]",
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_command_with_other_repeated_names_is_no_duplicate(_pyshinqlx_setup: ()) {
    run_with_plugin(
        c"plugin.add_command(['foo', 'foo'], handler)
plugin.add_command(['foo', 'bar'], handler)
assert [command.name for command in plugin.commands] == [['foo', 'foo'], ['foo', 'bar']]",
    );
}

#[rstest]
#[case(
    "",
    "Command(plugin, ['ok', 3], handler, 0, None, None, False, 0, True, '')",
    0
)]
#[case("", "plugin.add_command(('Foo', 'bar', 7), handler)", 0)]
#[case(
    "plugin.add_command(['foo', 'bar'], handler)",
    "plugin.remove_command(['foo', 'bar', 3], handler)",
    1
)]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_name_in_a_list_or_tuple_that_is_no_text_is_refused(
    _pyshinqlx_setup: (),
    #[case] before: &str,
    #[case] call: &str,
    #[case] left: usize,
) {
    let code = format!(
        "{before}\ntry:\n    {call}\nexcept ValueError:\n    pass\nelse:\n    \
         raise AssertionError('accepted')\nassert len(plugin.commands) == {left}",
    );
    run_with_plugin(&CString::new(code).expect("the code has no NUL"));
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn remove_command_of_a_command_without_names_matches_a_name_that_is_no_text(_pyshinqlx_setup: ()) {
    run_with_plugin(
        c"plugin.add_command(42, handler)
plugin.remove_command(None, handler)
assert plugin.commands == []",
    );
}
