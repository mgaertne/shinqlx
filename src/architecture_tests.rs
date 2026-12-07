//! Keeps the cores free of the layers around them: a module that names an adapter in its code breaks
//! the ports and adapters layout.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

const PYTHON: [&str; 3] = ["pyo3", "crate::python", "super::super::python"];
const ADAPTERS: [&str; 5] = [
    "pyo3",
    "crate::engine",
    "crate::python",
    "crate::hooks",
    "libc",
];

/// What the checked code may be made of.
#[derive(Clone, Copy)]
enum Scope {
    /// Everything before the first `#[cfg(test)]` of a file.
    ProductionCode,
    /// The whole file, so the fakes in the tests stay free of adapters as well.
    WholeFile,
}

fn sources_in(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut sources = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            sources.extend(sources_in(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            sources.push(path);
        }
    }
    Ok(sources)
}

fn violations(directory: &str, forbidden: &[&str], scope: Scope) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(directory);
    sources_in(&root)
        .expect("the module is in the source tree")
        .iter()
        .flat_map(|path| {
            let source = fs::read_to_string(path).expect("sources are readable");
            let checked = match scope {
                Scope::ProductionCode => source
                    .split("#[cfg(test)]")
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                Scope::WholeFile => source,
            };
            let file = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .display()
                .to_string();
            checked
                .lines()
                .enumerate()
                .filter(|(_, line)| !line.trim_start().starts_with("//"))
                .flat_map(|(number, line)| {
                    forbidden
                        .iter()
                        .filter(|word| line.contains(**word))
                        .map(|word| format!("{directory}/{file}:{}: {word}", number + 1))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
#[cfg_attr(miri, ignore)]
fn domain_does_not_depend_on_adapters() {
    let found = violations("domain", &ADAPTERS, Scope::WholeFile);

    assert!(found.is_empty(), "domain depends on adapters: {found:#?}");
}

#[test]
#[cfg_attr(miri, ignore)]
fn maps_know_nothing_about_python() {
    let found = violations("maps", &PYTHON, Scope::ProductionCode);

    assert!(found.is_empty(), "maps depend on python: {found:#?}");
}

#[test]
#[cfg_attr(miri, ignore)]
fn workshop_core_knows_nothing_about_python() {
    let found = violations("workshop", &PYTHON, Scope::ProductionCode);

    assert!(found.is_empty(), "workshop depends on python: {found:#?}");
}
