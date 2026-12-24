//! Finds the archives of all workshop items on the disk, whether the engine has mounted them or not.
//!
//! The scan of the installed maps only sees what the engine's search path lists. A server that mounts workshop items
//! on demand needs to know which map lives in which item before it mounts it; this module supplies the archives for
//! that.

use alloc::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use zip::ZipArchive;

use super::filesystem;
use super::sources::SearchEntry;

/// The Steam app id of Quake Live, which names the directory of the workshop items.
pub(crate) const WORKSHOP_APP_ID: &str = "282440";

/// The archives of every workshop item below `content_root` (the directory that holds one directory per item id),
/// the highest item id first and within an item later archive names first, as the engine searches the archives of one
/// item. Between items the engine goes by the order of mounting, which the catalog cannot know in advance. Items and
/// archives that cannot be read are named in the second value.
pub(crate) fn item_archives(content_root: &Path) -> (Vec<SearchEntry>, Vec<String>) {
    let mut problems = Vec::new();
    let Ok(directory) = std::fs::read_dir(content_root) else {
        return (Vec::new(), problems);
    };
    let mut items = directory
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.parse::<u64>().ok()?;
            entry.path().is_dir().then_some((id, entry.path()))
        })
        .collect::<Vec<_>>();
    items.sort_by(|(first, _), (second, _)| second.cmp(first));

    let mut entries = Vec::new();
    for (id, path) in items {
        let Ok(files) = std::fs::read_dir(&path) else {
            problems.push(format!("{}: cannot be listed", path.display()));
            continue;
        };
        let mut archives = files
            .filter_map(Result::ok)
            .filter(|file| {
                file.file_name()
                    .to_str()
                    .is_some_and(|name| filesystem::has_extension(name, ".pk3"))
            })
            .map(|file| file.path())
            .collect::<Vec<_>>();
        archives.sort_by(|first, second| second.cmp(first));
        for archive in archives {
            match read_archive(&archive) {
                Ok(entry) => entries.push(entry),
                Err(problem) => problems.push(format!("item {id}: {problem}")),
            }
        }
    }
    (entries, problems)
}

fn read_archive(path: &Path) -> Result<SearchEntry, String> {
    let shown = path.to_string_lossy().into_owned();
    let file = File::open(path).map_err(|error| format!("{shown}: {error}"))?;
    let zip = ZipArchive::new(file).map_err(|error| format!("{shown}: {error}"))?;
    let names = zip
        .file_names()
        .filter_map(Result::ok)
        .map(|name| (name.to_ascii_lowercase(), name.into_owned()))
        .collect::<BTreeMap<_, _>>();
    Ok(SearchEntry::Pack { path: shown, names })
}

/// The directory that holds the workshop items, derived from the path of any archive or directory of an item.
pub(crate) fn content_root_of(path: &str) -> Option<String> {
    let mut parts = path.split('/').collect::<Vec<_>>();
    let app = parts.iter().position(|part| *part == WORKSHOP_APP_ID)?;
    parts.truncate(app + 1);
    Some(parts.join("/"))
}

/// The directory that holds the workshop items below the base path of the server.
pub(crate) fn content_root_below(basepath: &str) -> String {
    format!(
        "{}/steamapps/workshop/content/{WORKSHOP_APP_ID}",
        basepath.trim_end_matches('/')
    )
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use pretty_assertions::assert_eq;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn write_pack(path: &Path, names: &[&str]) {
        let mut writer = ZipWriter::new(File::create(path).expect("pack can be created"));
        for name in names {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("entry can start");
            writer.write_all(b"x").expect("entry can be written");
        }
        writer.finish().expect("pack can be finished");
    }

    fn pack_path(entry: &SearchEntry) -> &str {
        match entry {
            SearchEntry::Pack { path, .. } => path,
            SearchEntry::Directory { path, .. } => path,
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads real files")]
    fn the_archives_of_all_items_come_with_the_highest_id_first() {
        let root = tempfile::tempdir().expect("temp dir");
        for (id, archives) in [("100", &["a.pk3"][..]), ("200", &["b.pk3", "c.PK3"])] {
            let item = root.path().join(id);
            std::fs::create_dir_all(&item).expect("item dir");
            for archive in archives {
                write_pack(&item.join(archive), &["Maps/Sample.bsp"]);
            }
        }

        let (entries, problems) = item_archives(root.path());

        assert_eq!(problems, Vec::<String>::new());
        let names = entries
            .iter()
            .map(|entry| {
                pack_path(entry)
                    .rsplit('/')
                    .take(2)
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .collect::<Vec<_>>();
        assert_eq!(names, ["c.PK3/200", "b.pk3/200", "a.pk3/100"]);
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads real files")]
    fn the_names_of_an_archive_are_kept_by_lowercase_name() {
        let root = tempfile::tempdir().expect("temp dir");
        let item = root.path().join("7");
        std::fs::create_dir_all(&item).expect("item dir");
        write_pack(&item.join("m.pk3"), &["Maps/Sample.bsp"]);

        let (entries, _) = item_archives(root.path());

        let [SearchEntry::Pack { names, .. }] = entries.as_slice() else {
            panic!("one archive expected, got {entries:?}");
        };
        assert_eq!(names["maps/sample.bsp"], "Maps/Sample.bsp");
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads real files")]
    fn directories_that_are_no_item_ids_and_files_that_are_no_archives_are_ignored() {
        let root = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(root.path().join("cold")).expect("dir");
        std::fs::write(root.path().join("cold/m.pk3"), b"x").expect("file");
        std::fs::create_dir_all(root.path().join("5")).expect("item dir");
        std::fs::write(root.path().join("5/readme.txt"), b"x").expect("file");
        std::fs::write(root.path().join("6"), b"x").expect("file");

        let (entries, problems) = item_archives(root.path());

        assert_eq!((entries, problems), (Vec::new(), Vec::new()));
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads real files")]
    fn a_broken_archive_is_named_and_the_others_are_kept() {
        let root = tempfile::tempdir().expect("temp dir");
        let item = root.path().join("9");
        std::fs::create_dir_all(&item).expect("item dir");
        std::fs::write(item.join("broken.pk3"), b"not a zip").expect("file");
        write_pack(&item.join("good.pk3"), &["maps/ok.bsp"]);

        let (entries, problems) = item_archives(root.path());

        assert_eq!(entries.len(), 1);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("item 9: "), "{problems:?}");
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads real files")]
    fn a_missing_content_directory_gives_nothing() {
        let (entries, problems) = item_archives(Path::new("/nowhere/at/all"));

        assert_eq!((entries, problems), (Vec::new(), Vec::new()));
    }

    #[test]
    fn the_content_root_is_found_from_the_path_of_an_item() {
        assert_eq!(
            content_root_of("/srv/qlds/steamapps/workshop/content/282440/957375836/map.pk3"),
            Some("/srv/qlds/steamapps/workshop/content/282440".to_owned())
        );
        assert_eq!(content_root_of("/srv/qlds/baseq3/pak00.pk3"), None);
    }

    #[test]
    fn the_content_root_below_the_base_path_follows_the_steam_layout() {
        assert_eq!(
            content_root_below("/srv/qlds/"),
            "/srv/qlds/steamapps/workshop/content/282440"
        );
    }
}
