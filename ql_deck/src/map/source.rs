//! Where map files come from.

use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use derive_more::Display;
use zip::ZipArchive;

use crate::map::textures::AssetSource;

/// Where the dedicated server and the game keep the Workshop items of Quake Live, below the game directory.
pub const WORKSHOP_DIRECTORY: &str = "steamapps/workshop/content/282440";
/// Far more than the largest map needs.
const LARGEST_MAP: u64 = 256 << 20;

/// The name of a map as in `maps/<name>.bsp`, safe to use as a file name.
#[derive(Debug, Display, Clone, PartialEq, Eq)]
pub struct MapName(String);

impl MapName {
    /// Takes over a name; maps are found whatever its case is.
    pub fn new(name: &str) -> Result<Self, MapError> {
        let plain = !name.is_empty()
            && !name.starts_with(['.', '-'])
            && name
                .chars()
                .all(|character| !"/\\:*?\"<>|".contains(character) && !character.is_control());
        if plain {
            Ok(Self(name.to_ascii_lowercase()))
        } else {
            Err(MapError::Name(name.into()))
        }
    }

    /// The name in lower case.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why there is no map file.
#[derive(Debug, Display)]
#[non_exhaustive]
pub enum MapError {
    /// The text cannot be the name of a map.
    #[display("{_0:?} is not the name of a map")]
    Name(String),
    /// None of the places holds the map.
    #[display("the map {_0} was not found")]
    Missing(MapName),
    /// A place cannot be read.
    #[display("cannot read {}: {_1}", _0.display())]
    Read(PathBuf, io::Error),
    /// The map file is absurdly large.
    #[display("the map file is too large")]
    TooLarge,
    /// Another kind of place failed.
    #[display("{_0}")]
    Other(String),
}

impl core::error::Error for MapError {}

/// A place that holds map files.
pub trait MapSource: Send + Sync {
    /// The content of the BSP file of a map.
    fn bsp(&self, map: &MapName) -> Result<Vec<u8>, MapError>;
}

/// A directory with the files of the game or of a server: Workshop items, `baseq3`, or plain `.pk3`
/// archives and a `maps` folder.
///
/// If several places hold a map, loose files come first, then the Workshop items from the highest number
/// down, then the archives in the reverse order of their names, like the later archive wins in the game.
#[derive(Debug, Clone)]
pub struct GameFolder {
    directory: PathBuf,
}

impl GameFolder {
    /// The maps below `directory`.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn game_directories(&self) -> [PathBuf; 2] {
        [self.directory.join("baseq3"), self.directory.clone()]
    }

    /// All archives in the order they are searched.
    fn archives(&self) -> Vec<PathBuf> {
        let mut items = entries(&self.directory.join(WORKSHOP_DIRECTORY));
        items.sort_by_key(|item| {
            let name = item.file_name().map(|name| name.to_string_lossy());
            name.and_then(|name| name.parse::<u64>().ok())
        });
        items
            .iter()
            .rev()
            .chain(&self.game_directories())
            .flat_map(|directory| {
                let mut archives: Vec<PathBuf> = entries(directory)
                    .into_iter()
                    .filter(|path| has_extension(path, "pk3") && path.is_file())
                    .collect();
                archives.sort_by_key(|path| path.to_string_lossy().to_ascii_lowercase());
                archives.into_iter().rev()
            })
            .collect()
    }
}

/// What a directory holds, nothing if it cannot be listed.
fn entries(directory: &Path) -> Vec<PathBuf> {
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

fn limited(source: impl Read, path: &Path) -> Result<Vec<u8>, MapError> {
    let mut content = Vec::new();
    source
        .take(LARGEST_MAP + 1)
        .read_to_end(&mut content)
        .map_err(|error| MapError::Read(path.into(), error))?;
    if content.len() as u64 > LARGEST_MAP {
        return Err(MapError::TooLarge);
    }
    Ok(content)
}

/// The map in an archive, `None` if it has none or cannot be read as an archive.
fn from_archive(path: &Path, wanted: &str) -> Result<Option<Vec<u8>>, MapError> {
    let unreadable = |error| MapError::Read(path.into(), error);
    let Ok(mut archive) = ZipArchive::new(File::open(path).map_err(unreadable)?) else {
        return Ok(None);
    };
    let Some(name) = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|name| name.eq_ignore_ascii_case(wanted))
        .map(Cow::into_owned)
    else {
        return Ok(None);
    };
    let entry = archive
        .by_name(&name)
        .map_err(|error| unreadable(io::Error::other(error)))?;
    limited(entry, path).map(Some)
}

/// What the name of a shader script looks like.
fn is_shader_script(name: &str) -> bool {
    name.starts_with("scripts/") && name.ends_with(".shader")
}

impl GameFolder {
    /// Takes over the files of an archive that `wanted` asks for and that are not found yet.
    fn take(
        path: &Path,
        wanted: impl Fn(&str) -> bool,
        found: &mut Vec<(String, Vec<u8>)>,
        known: &mut BTreeSet<String>,
    ) -> Result<(), MapError> {
        let Ok(file) = File::open(path) else {
            return Ok(());
        };
        let Ok(mut archive) = ZipArchive::new(file) else {
            return Ok(());
        };
        let names: Vec<(String, String)> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(|name| (name.to_ascii_lowercase(), name.into_owned()))
            .filter(|(lower, _)| wanted(lower) && !known.contains(lower))
            .collect();
        for (lower, name) in names {
            let Ok(entry) = archive.by_name(&name) else {
                continue;
            };
            let content = limited(entry, path)?;
            known.insert(lower.clone());
            found.push((lower, content));
        }
        Ok(())
    }
}

impl AssetSource for GameFolder {
    fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
        let mut found = Vec::new();
        let mut known = BTreeSet::new();
        for directory in self.game_directories() {
            for path in entries(&directory.join("scripts")) {
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let name = format!("scripts/{}", name.to_ascii_lowercase());
                if is_shader_script(&name) && !known.contains(&name) {
                    let file =
                        File::open(&path).map_err(|error| MapError::Read(path.clone(), error))?;
                    found.push((name.clone(), limited(file, &path)?));
                    known.insert(name);
                }
            }
        }
        for archive in self.archives() {
            Self::take(&archive, is_shader_script, &mut found, &mut known)?;
        }
        Ok(found.into_iter().map(|(_, content)| content).collect())
    }

    fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
        let wanted: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        let mut found = Vec::new();
        let mut known = BTreeSet::new();
        for directory in self.game_directories() {
            for &name in &wanted {
                let path = directory.join(name);
                if !known.contains(name) && path.is_file() {
                    let file =
                        File::open(&path).map_err(|error| MapError::Read(path.clone(), error))?;
                    found.push((name.into(), limited(file, &path)?));
                    known.insert(name.into());
                }
            }
        }
        for archive in self.archives() {
            Self::take(
                &archive,
                |name| wanted.contains(name),
                &mut found,
                &mut known,
            )?;
        }
        Ok(found.into_iter().collect())
    }
}

impl MapSource for GameFolder {
    fn bsp(&self, map: &MapName) -> Result<Vec<u8>, MapError> {
        let file_name = format!("{map}.bsp");
        let loose = self.game_directories().into_iter().find_map(|directory| {
            entries(&directory.join("maps")).into_iter().find(|path| {
                path.file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(&file_name))
            })
        });
        if let Some(path) = loose {
            let file = File::open(&path).map_err(|error| MapError::Read(path.clone(), error))?;
            return limited(file, &path);
        }
        let wanted = format!("maps/{file_name}");
        for archive in self.archives() {
            if let Some(content) = from_archive(&archive, &wanted)? {
                return Ok(content);
            }
        }
        Err(MapError::Missing(map.clone()))
    }
}

#[cfg(test)]
mod source_tests {
    use std::io::Write;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn archive(path: &Path, files: &[(&str, &str)]) {
        fs::create_dir_all(path.parent().expect("a directory")).expect("created");
        let mut writer = ZipWriter::new(File::create(path).expect("created"));
        for (name, content) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("started");
            writer.write_all(content.as_bytes()).expect("written");
        }
        writer.finish().expect("finished");
    }

    fn found(directory: &Path, map: &str) -> String {
        let folder = GameFolder::new(directory.into());
        let content = folder.bsp(&MapName::new(map).expect("a name"));
        match content {
            Ok(content) => String::from_utf8_lossy(&content).into_owned(),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn maps_are_found_in_the_game_and_in_workshop_items() {
        let game = tempfile::tempdir().expect("a directory");
        archive(
            &game.path().join("baseq3/pak00.pk3"),
            &[("maps/Arena.bsp", "from the game")],
        );
        archive(
            &game.path().join(WORKSHOP_DIRECTORY).join("1000/custom.pk3"),
            &[("maps/custom.bsp", "from the workshop")],
        );
        fs::write(game.path().join("baseq3/broken.pk3"), "no archive").expect("written");

        assert_eq!(found(game.path(), "arena"), "from the game");
        assert_eq!(found(game.path(), "CUSTOM"), "from the workshop");
        assert_eq!(found(game.path(), "other"), "the map other was not found");
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn the_later_place_wins() {
        let game = tempfile::tempdir().expect("a directory");
        let put = |place: &str, content: &str| {
            archive(&game.path().join(place), &[("maps/arena.bsp", content)]);
        };
        put("baseq3/pak00.pk3", "first archive");
        put("baseq3/pak01.pk3", "second archive");
        assert_eq!(found(game.path(), "arena"), "second archive");

        put("steamapps/workshop/content/282440/9/a.pk3", "older item");
        put("steamapps/workshop/content/282440/10/a.pk3", "newer item");
        assert_eq!(found(game.path(), "arena"), "newer item");

        fs::create_dir_all(game.path().join("baseq3/maps")).expect("created");
        fs::write(game.path().join("baseq3/maps/arena.bsp"), "loose").expect("written");
        assert_eq!(found(game.path(), "arena"), "loose");
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn a_folder_of_archives_is_enough() {
        let folder = tempfile::tempdir().expect("a directory");
        archive(
            &folder.path().join("maps.pk3"),
            &[("maps/arena.bsp", "plain")],
        );

        assert_eq!(found(folder.path(), "arena"), "plain");
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn textures_and_shader_scripts_come_from_all_places() {
        let game = tempfile::tempdir().expect("a directory");
        archive(
            &game.path().join("baseq3/pak00.pk3"),
            &[
                ("scripts/base.shader", "base"),
                ("textures/Test/wall.jpg", "old wall"),
                ("textures/test/floor.jpg", "floor"),
            ],
        );
        archive(
            &game.path().join("baseq3/pak01.pk3"),
            &[("textures/test/wall.jpg", "new wall")],
        );
        fs::create_dir_all(game.path().join("baseq3/scripts")).expect("created");
        fs::write(game.path().join("baseq3/scripts/own.shader"), "own").expect("written");
        let folder = GameFolder::new(game.path().into());
        let names = ["wall", "floor", "sky"].map(|name| format!("textures/test/{name}.jpg"));

        let scripts = folder.shader_scripts().expect("read");
        let files = folder.files(&names).expect("read");

        assert_eq!(scripts, [b"own".to_vec(), b"base".to_vec()]);
        assert_eq!(
            files.into_values().collect::<Vec<_>>(),
            [b"floor".to_vec(), b"new wall".to_vec()]
        );
    }

    #[rstest]
    #[case("")]
    #[case("../secret")]
    #[case("a/b")]
    #[case("-flag")]
    #[case("*")]
    fn names_that_are_no_file_names_are_refused(#[case] name: &str) {
        assert!(MapName::new(name).is_err());
    }
}
