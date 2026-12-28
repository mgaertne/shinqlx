mod ban;
mod rust_entry;
mod silence;
#[cfg(test)]
mod test_support;
mod timed_entries;

use alloc::sync::Arc;
use core::sync::atomic::AtomicBool;

use pyo3::intern;
use shinqlx_plugin_api as api;

use super::plugin::{Plugin, cvar_flag, cvar_float, cvar_int};
use crate::native_plugins::chat_log::ChatLog;
use crate::native_plugins::clan::Clan;
use crate::native_plugins::demos::Demos;
use crate::native_plugins::essentials::Essentials;
use crate::native_plugins::mapnames::MapNames;
use crate::native_plugins::motd::Motd;
use crate::native_plugins::names::ColoredNames;
use crate::native_plugins::permission::Permission;
use crate::native_plugins::plugin_manager::PluginManager;
use crate::native_plugins::workshop::Workshop;
use crate::python::prelude::*;

type Constructor = for<'py> fn(Python<'py>) -> PyResult<Bound<'py, Plugin>>;

enum Entry {
    /// A plugin that is written in Rust and has nothing on the Python side but its entry in the list
    /// of the plugins, which only starts it.
    Rust {
        started: AtomicBool,
        plugin: fn() -> Arc<dyn api::Plugin>,
    },
    /// A plugin whose Python side other plugins call into.
    Shell(Constructor),
}

struct NativePlugin {
    name: &'static str,
    entry: Entry,
}

const fn rust(name: &'static str, plugin: fn() -> Arc<dyn api::Plugin>) -> NativePlugin {
    NativePlugin {
        name,
        entry: Entry::Rust {
            started: AtomicBool::new(false),
            plugin,
        },
    }
}

const fn shell(name: &'static str, constructor: Constructor) -> NativePlugin {
    NativePlugin {
        name,
        entry: Entry::Shell(constructor),
    }
}

static NATIVE_PLUGINS: [NativePlugin; 12] = [
    shell("ban", ban::create),
    rust("clan", || Arc::new(Clan)),
    rust("demos", || Arc::new(Demos)),
    rust("essentials", || Arc::new(Essentials::default())),
    rust("log", || Arc::new(ChatLog::default())),
    rust("mapnames", || Arc::new(MapNames)),
    rust("motd", || Arc::new(Motd::default())),
    rust("names", || Arc::new(ColoredNames::default())),
    rust("permission", || Arc::new(Permission::default())),
    rust("plugin_manager", || Arc::new(PluginManager::default())),
    shell("silence", silence::create),
    rust("workshop", || Arc::new(Workshop::default())),
];

pub(super) fn has_native_plugin(name: &str) -> bool {
    NATIVE_PLUGINS.iter().any(|plugin| plugin.name == name)
}

pub(super) fn create_native_plugin<'py>(
    py: Python<'py>,
    name: &str,
) -> Option<PyResult<Bound<'py, Plugin>>> {
    let native = NATIVE_PLUGINS.iter().find(|plugin| plugin.name == name)?;
    Some(match &native.entry {
        Entry::Rust { started, plugin } => {
            rust_entry::rust_plugin_entry(py, native.name, started, plugin)
        }
        Entry::Shell(constructor) => constructor(py),
    })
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
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{create_native_plugin, has_native_plugin};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;

    #[rstest]
    #[case("ban", true)]
    #[case("clan", true)]
    #[case("demos", true)]
    #[case("essentials", true)]
    #[case("log", true)]
    #[case("mapnames", true)]
    #[case("motd", true)]
    #[case("names", true)]
    #[case("permission", true)]
    #[case("plugin_manager", true)]
    #[case("silence", true)]
    #[case("workshop", true)]
    #[case("balance", false)]
    #[case("r!workshop", false)]
    #[case("", false)]
    fn has_native_plugin_knows_the_builtin_plugins(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(has_native_plugin(name), expected);
    }

    #[rstest]
    #[case("clan")]
    #[case("demos")]
    #[case("essentials")]
    #[case("log")]
    #[case("mapnames")]
    #[case("motd")]
    #[case("names")]
    #[case("permission")]
    #[case("plugin_manager")]
    #[case("workshop")]
    #[cfg_attr(miri, ignore)]
    fn the_entry_of_a_plugin_in_rust_has_its_name_and_no_hooks(
        _pyshinqlx_setup: (),
        #[case] name: &str,
    ) {
        Python::attach(|py| {
            let plugin = create_native_plugin(py, name)
                .expect("the plugin should be a native plugin")
                .expect("the entry should be made");

            assert_eq!(
                plugin
                    .getattr("name")
                    .and_then(|name| name.extract::<String>())
                    .expect("could not read the name"),
                name
            );
            assert_eq!(
                plugin
                    .getattr("hooks")
                    .and_then(|hooks| hooks.len())
                    .expect("could not read the hooks"),
                0
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    fn create_native_plugin_of_unknown_name_is_none(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(create_native_plugin(py, "balance").is_none());
        });
    }
}
