use core::ffi::CStr;

use pyo3::intern;
use rstest::rstest;

use super::{Essentials, create};
use crate::python::commands::CommandInvoker;
use crate::python::prelude::*;
use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
use crate::python::{COMMANDS, pyshinqlx_test_support};
use crate::test_prelude::*;

const KNOWN_CVARS: [(&str, &CStr); 1] = [("zmq_stats_enable", c"0")];

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn creating_the_plugin_registers_the_commands_that_run_in_python(_pyshinqlx_setup: ()) {
    pyshinqlx_test_support::with_cvars(pyshinqlx_test_support::memory_cvars(&KNOWN_CVARS), || {
        Python::attach(|py| {
            COMMANDS.store(Some(
                Py::new(py, CommandInvoker::py_new())
                    .expect("could not create the command invoker")
                    .into(),
            ));

            let plugin = create(py)
                .expect("could not create the plugin")
                .cast_into::<Essentials>()
                .expect("the plugin is not an Essentials plugin");

            let hooks = plugin
                .getattr(intern!(py, "hooks"))
                .and_then(|hooks| hooks.len())
                .expect("could not get the hooks");
            let commands = plugin
                .getattr(intern!(py, "commands"))
                .and_then(|commands| commands.len())
                .expect("could not get the commands");
            assert_eq!(hooks, 0);
            assert_eq!(commands, 2);
        });
    });
}
