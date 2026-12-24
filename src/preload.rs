//! Keeps the preload of this library from reaching the processes that the server starts.
//!
//! The server loads the library through `LD_PRELOAD`, and every child process inherits the variable. Each of them would
//! load the library and, with it, libpython again, although the library does nothing outside of the server.

use std::env;
use std::path::Path;

const PRELOAD: &str = "LD_PRELOAD";
const LIBRARY_PREFIXES: [&str; 2] = ["shinqlx", "libshinqlx"];

fn is_this_library(entry: &str) -> bool {
    Path::new(entry)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            LIBRARY_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
}

/// The entries of a `LD_PRELOAD` value without this library, or `None` if nothing is left.
///
/// The dynamic loader separates the entries by colons or white space; the result uses colons.
pub(crate) fn without_this_library(preload: &str) -> Option<String> {
    let remaining: Vec<&str> = preload
        .split([':', ' ', '\t'])
        .filter(|entry| !entry.is_empty() && !is_this_library(entry))
        .collect();
    (!remaining.is_empty()).then(|| remaining.join(":"))
}

/// Removes this library from the `LD_PRELOAD` of the process, so that its children do not load it.
///
/// Other libraries in the variable stay. A value that is no valid Unicode is left as it is.
pub(crate) fn drop_from_environment() {
    let Ok(preload) = env::var(PRELOAD) else {
        return;
    };
    // SAFETY: the loader runs the constructor of the library before `main`, before the engine has started any thread
    // of its own that could read the environment at the same time.
    unsafe {
        match without_this_library(&preload) {
            Some(remaining) => env::set_var(PRELOAD, remaining),
            None => env::remove_var(PRELOAD),
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::test_prelude::serial;

    #[rstest]
    #[case("/venv/lib/shinqlx/shinqlx.cpython-314-x86_64-linux-gnu.so", None)]
    #[case("/home/user/shinqlx/target/debug/libshinqlx.so", None)]
    #[case("libother.so:/a/shinqlx.so", Some("libother.so"))]
    #[case("/a/shinqlx.so:libother.so", Some("libother.so"))]
    #[case("/a/shinqlx.so libone.so\tlibtwo.so", Some("libone.so:libtwo.so"))]
    #[case("libone.so:libtwo.so", Some("libone.so:libtwo.so"))]
    #[case("", None)]
    #[case("::", None)]
    fn removes_only_this_library(#[case] preload: &str, #[case] expected: Option<&str>) {
        assert_eq!(without_this_library(preload).as_deref(), expected);
    }

    #[test]
    fn a_directory_named_like_the_library_does_not_hide_other_files() {
        assert_eq!(
            without_this_library("/opt/shinqlx/libother.so").as_deref(),
            Some("/opt/shinqlx/libother.so")
        );
    }

    #[test]
    #[serial]
    fn drops_this_library_from_the_environment_and_keeps_the_rest() {
        // SAFETY: the tests changing the environment run serially.
        unsafe {
            env::set_var(PRELOAD, "libother.so:/a/libshinqlx.so");
        }

        drop_from_environment();

        assert_eq!(env::var(PRELOAD).as_deref(), Ok("libother.so"));
    }

    #[test]
    #[serial]
    fn removes_the_variable_when_only_this_library_was_in_it() {
        // SAFETY: the tests changing the environment run serially.
        unsafe {
            env::set_var(PRELOAD, "/a/libshinqlx.so");
        }

        drop_from_environment();

        assert!(env::var_os(PRELOAD).is_none());
    }

    #[test]
    #[serial]
    fn leaves_a_missing_variable_alone() {
        // SAFETY: the tests changing the environment run serially.
        unsafe {
            env::remove_var(PRELOAD);
        }

        drop_from_environment();

        assert!(env::var_os(PRELOAD).is_none());
    }
}
