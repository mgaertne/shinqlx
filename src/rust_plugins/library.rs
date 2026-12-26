//! Loads the plugins that are built as libraries of their own.
//!
//! The cvar `qlx_rustPlugins` names the libraries, separated by commas or spaces, and
//! `qlx_rustPluginsPath` the folder they are in. A name is the name of a file in that folder, with or
//! without the ending of a library. Nothing is loaded unless the server names it.

use alloc::sync::Arc;
use core::fmt;
use std::path::{Path, PathBuf};

use libloading::Library;
use log::{debug, error, info, warn};
use shinqlx_plugin_api as api;
use shinqlx_plugin_api::abi::host::{self, ConnectError, EntryFn};
use shinqlx_plugin_api::abi::{ENTRY_SYMBOL, level};

use super::PluginHost;
use crate::composition;

pub(super) const PLUGINS_CVAR: &str = "qlx_rustPlugins";
pub(super) const PATH_CVAR: &str = "qlx_rustPluginsPath";
const DEFAULT_PATH: &str = "shinqlx-rust-plugins";

/// Makes the cvars known to the server, with nothing to load.
pub(super) fn create_cvars() {
    let cvars = composition::cvars();
    for (name, default) in [(PLUGINS_CVAR, ""), (PATH_CVAR, DEFAULT_PATH)] {
        if cvars.create(name, default, None).is_err() {
            warn!(target: "shinqlx", "The cvar {name} could not be created.");
        }
    }
}

/// The libraries that the server names, ready to be loaded; a library that cannot be loaded is
/// logged and left out.
pub(super) fn configured_plugins() -> Vec<Arc<dyn api::Plugin>> {
    let cvars = composition::cvars();
    let names = cvars.get(PLUGINS_CVAR).ok().flatten().unwrap_or_default();
    let folder = cvars
        .get(PATH_CVAR)
        .ok()
        .flatten()
        .filter(|folder| !folder.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PATH.to_owned());

    names_in(&names)
        .into_iter()
        .filter_map(|name| {
            let loaded = locate(Path::new(&folder), name).and_then(|path| load(&path));
            match loaded {
                Ok(plugin) => Some(plugin),
                Err(error) => {
                    error!(
                        target: "shinqlx",
                        "The Rust plugin '{name}' from {PLUGINS_CVAR} was not loaded: {error}"
                    );
                    None
                }
            }
        })
        .collect()
}

fn names_in(list: &str) -> Vec<&str> {
    list.split([',', ' ', '\t', ';'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

/// Why a library was not loaded.
#[derive(Debug)]
enum LoadError {
    /// The name is not the name of a file: it holds a path or other characters.
    BadName,
    /// There is no such file in the folder.
    NotFound(PathBuf),
    /// The system could not load the file, or it has no entry point of a plugin.
    Library(libloading::Error),
    /// The library speaks another version of the interface, or its entry point failed.
    Connect(ConnectError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName => f.write_str("the name is not the name of a file in the folder"),
            Self::NotFound(path) => write!(f, "there is no file {}", path.display()),
            Self::Library(error) => write!(f, "{error}"),
            Self::Connect(error) => write!(f, "{error}"),
        }
    }
}

/// The file of the library, which has to be in the folder: a name with a path in it is refused.
fn locate(folder: &Path, name: &str) -> Result<PathBuf, LoadError> {
    let plain = !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !plain {
        return Err(LoadError::BadName);
    }

    let suffix = std::env::consts::DLL_SUFFIX;
    let prefix = std::env::consts::DLL_PREFIX;
    let candidates = [
        name.to_owned(),
        format!("{name}{suffix}"),
        format!("{prefix}{name}{suffix}"),
    ];
    candidates
        .iter()
        .map(|file| folder.join(file))
        .find(|path| path.is_file())
        .ok_or_else(|| LoadError::NotFound(folder.join(&candidates[1])))
}

fn load(path: &Path) -> Result<Arc<dyn api::Plugin>, LoadError> {
    // SAFETY: loading a library runs its initializers. The server names the library in a cvar,
    // the way it names the Python plugins that run their code as well.
    let library = unsafe { Library::new(path.as_os_str()) }.map_err(LoadError::Library)?;
    // SAFETY: the symbol has the type that `export_plugin!` gives it.
    let entry: EntryFn =
        *unsafe { library.get::<EntryFn>(entry_name().as_bytes()) }.map_err(LoadError::Library)?;
    // SAFETY: the library is never unloaded, see below, and its entry point comes from
    // `export_plugin!`, which keeps the contract.
    let plugin = unsafe { host::connect(entry, Arc::new(PluginHost), log_line) }
        .map_err(LoadError::Connect)?;
    // The plugin and its commands run code of the library for as long as the server lives.
    core::mem::forget(library);
    info!(target: "shinqlx", "Loaded the Rust plugin {} from {}.", api::Plugin::name(&plugin), path.display());
    Ok(Arc::new(plugin))
}

fn entry_name() -> String {
    format!("{ENTRY_SYMBOL}\0")
}

fn log_line(level_code: i32, text: &str) {
    match level_code {
        level::ERROR => error!(target: "shinqlx", "{text}"),
        level::WARN => warn!(target: "shinqlx", "{text}"),
        level::INFO => info!(target: "shinqlx", "{text}"),
        _ => debug!(target: "shinqlx", "{text}"),
    }
}

#[cfg(test)]
mod library_tests {
    use std::fs;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use serial_test::serial;

    use super::{
        LoadError, PATH_CVAR, PLUGINS_CVAR, configured_plugins, create_cvars, load, locate,
        log_line, names_in,
    };
    use crate::composition;
    use crate::domain::cvar::CvarStore;
    use crate::domain::cvar::memory::MemoryCvars;

    #[rstest]
    #[case("", &[])]
    #[case("  ", &[])]
    #[case("filter", &["filter"])]
    #[case("a, b ,c;d\te", &["a", "b", "c", "d", "e"])]
    #[case(",,a,,", &["a"])]
    fn the_names_are_split_at_commas_and_blanks(#[case] list: &str, #[case] expected: &[&str]) {
        assert_eq!(names_in(list), expected);
    }

    #[rstest]
    #[case("../escape")]
    #[case("sub/dir")]
    #[case("back\\slash")]
    #[case(".hidden")]
    #[case("..")]
    #[case("white space")]
    #[case("ünicode")]
    fn a_name_with_a_path_in_it_is_refused(#[case] name: &str) {
        let folder = std::env::temp_dir();

        assert!(matches!(locate(&folder, name), Err(LoadError::BadName)));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn a_library_is_found_with_and_without_the_ending() {
        let folder = std::env::temp_dir().join(format!("shinqlx_locate_{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test folder should be made");
        let suffix = std::env::consts::DLL_SUFFIX;
        let prefix = std::env::consts::DLL_PREFIX;
        fs::write(folder.join(format!("{prefix}plain{suffix}")), b"x").expect("a file");
        fs::write(folder.join(format!("full{suffix}")), b"x").expect("a file");
        fs::write(folder.join("exact"), b"x").expect("a file");

        let by_prefix = locate(&folder, "plain").expect("plain should be found");
        let by_suffix = locate(&folder, "full").expect("full should be found");
        let exact = locate(&folder, "exact").expect("exact should be found");
        let missing = locate(&folder, "missing");
        fs::remove_dir_all(&folder).expect("the test folder should be removed");

        assert_eq!(
            by_prefix.file_name().and_then(|n| n.to_str()),
            Some(format!("{prefix}plain{suffix}").as_str())
        );
        assert_eq!(
            by_suffix.file_name().and_then(|n| n.to_str()),
            Some(format!("full{suffix}").as_str())
        );
        assert_eq!(exact.file_name().and_then(|n| n.to_str()), Some("exact"));
        match missing {
            Err(error @ LoadError::NotFound(_)) => {
                assert!(error.to_string().contains(&format!("missing{suffix}")));
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn a_file_that_is_no_library_is_not_loaded() {
        let folder = std::env::temp_dir().join(format!("shinqlx_load_{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test folder should be made");
        let file = folder.join("empty.so");
        fs::write(&file, b"not a library").expect("a file");

        let result = load(&file);
        fs::remove_dir_all(&folder).expect("the test folder should be removed");

        assert!(matches!(result, Err(LoadError::Library(_))));
    }

    #[test]
    fn the_errors_say_what_went_wrong() {
        assert!(LoadError::BadName.to_string().contains("name of a file"));
        assert!(
            LoadError::NotFound("x.so".into())
                .to_string()
                .contains("x.so")
        );
    }

    #[test]
    #[serial]
    fn the_cvars_are_created_with_nothing_to_load() {
        let cvars = MemoryCvars::default();
        let _reset = composition::replace_cvars(cvars.clone());

        create_cvars();

        assert_eq!(cvars.get(PLUGINS_CVAR), Ok(Some(String::new())));
        assert_eq!(
            cvars.get(PATH_CVAR),
            Ok(Some("shinqlx-rust-plugins".to_owned()))
        );
        assert!(configured_plugins().is_empty());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn a_library_that_cannot_be_loaded_is_skipped() {
        let folder =
            std::env::temp_dir().join(format!("shinqlx_configured_{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test folder should be made");
        fs::write(folder.join("broken.so"), b"not a library").expect("a file");
        let cvars = MemoryCvars::default()
            .with(PLUGINS_CVAR, "broken, missing ../escape")
            .with(PATH_CVAR, folder.to_str().expect("a UTF-8 folder"));
        let _reset = composition::replace_cvars(cvars);

        let plugins = configured_plugins();
        fs::remove_dir_all(&folder).expect("the test folder should be removed");

        assert!(plugins.is_empty());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn without_a_folder_the_default_one_is_used() {
        let cvars = MemoryCvars::default()
            .with(PLUGINS_CVAR, "nothing_here")
            .with(PATH_CVAR, "   ");
        let _reset = composition::replace_cvars(cvars);

        assert!(configured_plugins().is_empty());
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(2)]
    #[case(3)]
    #[case(9)]
    fn every_level_has_a_log_line(#[case] level: i32) {
        log_line(level, "a line of a library");
    }
}
