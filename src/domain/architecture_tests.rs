use std::{fs, path::Path};

/// The domain must not reach into its adapters; this file lists them and is not scanned itself.
const ADAPTERS: [&str; 5] = [
    "pyo3",
    "crate::engine",
    "crate::python",
    "crate::hooks",
    "libc",
];

#[test]
#[cfg_attr(miri, ignore)]
fn domain_does_not_depend_on_adapters() {
    let domain_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/domain");

    let violations: Vec<String> = fs::read_dir(&domain_dir)
        .expect("src/domain exists in the source tree")
        .map(|entry| entry.expect("directory entries are readable").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name != "architecture_tests.rs")
        })
        .flat_map(|path| {
            let source = fs::read_to_string(&path).expect("sources are readable");
            source
                .lines()
                .enumerate()
                .filter(|(_, line)| !line.trim_start().starts_with("//"))
                .flat_map(|(number, line)| {
                    ADAPTERS
                        .iter()
                        .filter(|adapter| line.contains(**adapter))
                        .map(|adapter| format!("{}:{}: {adapter}", path.display(), number + 1))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect();

    assert!(
        violations.is_empty(),
        "domain depends on adapters: {violations:#?}"
    );
}
