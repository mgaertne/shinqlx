mod ban;
mod chat_log;
mod clan;
mod demos;
mod essentials;
mod mapnames;
mod motd;
mod names;
mod permission;
mod plugin_manager;
mod rust_entry;
mod silence;
#[cfg(test)]
mod test_support;
mod timed_entries;
mod workshop;

use pyo3::intern;

use super::plugin::{Plugin, cvar_flag, cvar_float, cvar_int};
use crate::python::prelude::*;

type Constructor = for<'py> fn(Python<'py>) -> PyResult<Bound<'py, Plugin>>;

static NATIVE_PLUGINS: [(&str, Constructor); 12] = [
    ("ban", ban::create),
    ("clan", clan::create),
    ("demos", demos::create),
    ("essentials", essentials::create),
    ("log", chat_log::create),
    ("mapnames", mapnames::create),
    ("motd", motd::create),
    ("names", names::create),
    ("permission", permission::create),
    ("plugin_manager", plugin_manager::create),
    ("silence", silence::create),
    ("workshop", workshop::create),
];

pub(super) fn has_native_plugin(name: &str) -> bool {
    NATIVE_PLUGINS.iter().any(|(plugin, _)| *plugin == name)
}

pub(super) fn create_native_plugin<'py>(
    py: Python<'py>,
    name: &str,
) -> Option<PyResult<Bound<'py, Plugin>>> {
    NATIVE_PLUGINS
        .iter()
        .find(|(plugin, _)| *plugin == name)
        .map(|(_, constructor)| constructor(py))
}

pub(super) fn is_native_plugin(plugin: &Bound<'_, PyAny>) -> bool {
    plugin
        .get_type()
        .getattr(intern!(plugin.py(), "__module__"))
        .and_then(|module| module.extract::<String>())
        .is_ok_and(|module| module == "shinqlx")
}

#[cfg(test)]
mod native_plugins_tests {
    use rstest::rstest;

    use super::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[rstest]
    #[case("workshop", true)]
    #[case("log", true)]
    #[case("motd", true)]
    #[case("names", true)]
    #[case("clan", true)]
    #[case("demos", true)]
    #[case("silence", true)]
    #[case("permission", true)]
    #[case("balance", false)]
    #[case("r!workshop", false)]
    #[case("", false)]
    fn has_native_plugin_knows_the_builtin_plugins(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(has_native_plugin(name), expected);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn create_native_plugin_of_unknown_name_is_none(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(create_native_plugin(py, "balance").is_none());
        });
    }
}
