//! The `qlx_` cvars in the code and the help texts of the console of `ql_rcon` and QL Deck must match.

extern crate alloc;

use alloc::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const QLX_CVARS: &str = include_str!("../ql_zmq/src/console/qlx_cvars.txt");
const CVAR_VALUES: &str = include_str!("../ql_zmq/src/console/cvar_values.txt");

/// Names that only illustrate decorators and permissions in the documentation strings and tests.
const EXAMPLE_NAMES: [&str; 6] = [
    "qlx_base",
    "qlx_ccmd_perm_cmd_name",
    "qlx_count",
    "qlx_delay",
    "qlx_perm_cmd_name",
    "qlx_value",
];

fn source_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            source_files(&path, files);
        } else if path
            .extension()
            .is_some_and(|ext| ext == "rs" || ext == "py")
        {
            files.push(path);
        }
    }
}

fn cvars_in_the_code() -> BTreeSet<String> {
    let mut files = Vec::new();
    for dir in [
        "src",
        "python",
        "shinqlx_chat_log/src",
        "shinqlx_motd/src",
        "shinqlx_names/src",
    ] {
        source_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir), &mut files);
    }
    files
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok())
        .flat_map(|text| {
            text.split('"')
                .skip(1)
                .step_by(2)
                .filter(|literal| {
                    literal.starts_with("qlx_")
                        && literal
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|name| !EXAMPLE_NAMES.contains(&name.as_str()))
        .collect()
}

fn names_in(table: &str) -> BTreeSet<String> {
    table
        .lines()
        .filter_map(|line| line.split('\t').next())
        .filter(|name| name.starts_with("qlx_"))
        .map(str::to_owned)
        .collect()
}

#[test]
#[cfg_attr(
    miri,
    ignore = "reads the source tree, which the isolation of Miri forbids"
)]
fn every_qlx_cvar_of_the_code_has_a_help_text_in_the_console() {
    let missing: Vec<_> = cvars_in_the_code()
        .difference(&names_in(QLX_CVARS))
        .cloned()
        .collect();

    assert!(
        missing.is_empty(),
        "add these to ql_zmq/src/console/qlx_cvars.txt: {missing:?}"
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "reads the source tree, which the isolation of Miri forbids"
)]
fn every_help_text_of_the_console_names_a_qlx_cvar_of_the_code() {
    let stale: Vec<_> = names_in(QLX_CVARS)
        .difference(&cvars_in_the_code())
        .cloned()
        .collect();

    assert!(
        stale.is_empty(),
        "these are not in the code any more, remove them from ql_zmq/src/console/qlx_cvars.txt: {stale:?}"
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "reads the source tree, which the isolation of Miri forbids"
)]
fn every_value_suggestion_of_the_console_belongs_to_a_documented_cvar() {
    let unknown: Vec<_> = names_in(CVAR_VALUES)
        .difference(&names_in(QLX_CVARS))
        .cloned()
        .collect();

    assert!(
        unknown.is_empty(),
        "these have value suggestions but no help text: {unknown:?}"
    );
}
