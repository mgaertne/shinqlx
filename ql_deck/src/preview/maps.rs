//! Maps of a server, kept on this machine.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::hash::{Hash, Hasher};
use std::fs;
use std::hash::DefaultHasher;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::map::{AssetSource, MapError, MapName, MapSource};
use crate::ssh::{self, Remote};

/// The directory of the server that is meant if none is given.
pub(crate) const DEFAULT_GAME_DIRECTORY: &str = "qlds";

/// Prints `same` if the map is the one named by the third argument, else `new <name>` and the map. It
/// searches in the same order as [`crate::map::GameFolder`].
const SCRIPT: &str = r#"
import os, sys, zipfile, zlib
root, name, known = os.path.expanduser(sys.argv[1]), sys.argv[2], sys.argv[3]
def listing(path):
    try:
        return [os.path.join(path, entry) for entry in os.listdir(path)]
    except OSError:
        return []
def answer(identity, content):
    if identity == known:
        sys.stdout.buffer.write(b"same\n")
    else:
        sys.stdout.buffer.write(("new %s\n" % identity).encode() + content())
    sys.exit(0)
games = [os.path.join(root, "baseq3"), root]
for game in games:
    for path in listing(os.path.join(game, "maps")):
        if os.path.basename(path).lower() == name + ".bsp":
            with open(path, "rb") as loose:
                content = loose.read()
            answer("%08x-%d" % (zlib.crc32(content), len(content)), lambda: content)
workshop = listing(os.path.join(root, "steamapps/workshop/content/282440"))
items = sorted((item for item in workshop if os.path.basename(item).isdigit()),
               key=lambda item: int(os.path.basename(item)), reverse=True)
for directory in items + games:
    for path in sorted(listing(directory), key=str.lower, reverse=True):
        if not path.lower().endswith(".pk3") or not zipfile.is_zipfile(path):
            continue
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if entry.filename.lower() == "maps/%s.bsp" % name:
                    answer("%08x-%d" % (entry.CRC, entry.file_size), lambda: archive.read(entry))
sys.exit("the map %s was not found below %s" % (name, root))
"#;

/// Prints `same` if the files are those named by the second argument, else `new <name>` and each file as its
/// path, its size and its content. The third argument lists the paths in lower case; `scripts/*.shader` stands
/// for all shader scripts. It searches in the same order as [`crate::map::GameFolder`].
const ASSET_SCRIPT: &str = r#"
import os, sys, zipfile, zlib
root, known, wanted = os.path.expanduser(sys.argv[1]), sys.argv[2], set(sys.argv[3].split("\n"))
scripts = "scripts/*.shader" in wanted
def asked(name):
    return name in wanted or (scripts and name.startswith("scripts/") and name.endswith(".shader"))
def listing(path):
    try:
        return [os.path.join(path, entry) for entry in os.listdir(path)]
    except OSError:
        return []
found = {}
def read(path):
    with open(path, "rb") as loose:
        return loose.read()
def take(name, crc, size, content):
    if asked(name) and name not in found:
        found[name] = (crc, size, content)
def loose(name, path):
    if asked(name) and os.path.isfile(path):
        content = read(path)
        take(name, zlib.crc32(content), len(content), lambda content=content: content)
games = [os.path.join(root, "baseq3"), root]
for game in games:
    if scripts:
        for path in listing(os.path.join(game, "scripts")):
            loose("scripts/" + os.path.basename(path).lower(), path)
    for name in sorted(wanted):
        loose(name, os.path.join(game, name))
workshop = listing(os.path.join(root, "steamapps/workshop/content/282440"))
items = sorted((item for item in workshop if os.path.basename(item).isdigit()),
               key=lambda item: int(os.path.basename(item)), reverse=True)
for directory in items + games:
    for path in sorted(listing(directory), key=str.lower, reverse=True):
        if not path.lower().endswith(".pk3") or not zipfile.is_zipfile(path):
            continue
        archive = zipfile.ZipFile(path)
        for entry in archive.infolist():
            take(entry.filename.lower(), entry.CRC, entry.file_size,
                 lambda archive=archive, entry=entry: archive.read(entry))
summary = "".join("%s %08x %d\n" % (name, crc, size) for name, (crc, size, _) in found.items())
identity = "%08x-%d" % (zlib.crc32(summary.encode()), len(found))
if identity == known:
    sys.stdout.buffer.write(b"same\n")
else:
    sys.stdout.buffer.write(("new %s\n" % identity).encode())
    for name, (_, _, content) in found.items():
        data = content()
        sys.stdout.buffer.write(("%s\n%d\n" % (name, len(data))).encode() + data)
"#;

/// How long the list of paths of one command may be; Windows allows 32767 characters for a command line.
const LONGEST_LIST: usize = 16_000;

/// The maps of a game directory of a server. Every request asks the server whether the kept copy is still the
/// current one.
pub(crate) struct ServerMaps<R> {
    remote: R,
    directory: String,
    kept: Option<PathBuf>,
}

impl<R: Remote> ServerMaps<R> {
    /// The maps below `directory`, absolute or relative to the home directory; copies go into `kept`.
    pub(crate) fn new(remote: R, directory: &str, kept: Option<PathBuf>) -> Self {
        let directory = match directory.trim() {
            "" => DEFAULT_GAME_DIRECTORY,
            directory => directory,
        };
        Self {
            remote,
            directory: directory.to_string(),
            kept,
        }
    }
}

impl<R: Remote> MapSource for ServerMaps<R> {
    fn bsp(&self, map: &MapName) -> Result<Vec<u8>, MapError> {
        self.kept_or_fetched(&format!("{map}.bsp"), |known| {
            format!(
                "python3 -I -c {} {} {} {}",
                ssh::quoted(SCRIPT),
                ssh::quoted(&self.directory),
                ssh::quoted(map.as_str()),
                ssh::quoted(known),
            )
        })
    }
}

impl<R: Remote> ServerMaps<R> {
    /// The answer of the command, which can say that the copy kept under `name` is still current.
    fn kept_or_fetched(
        &self,
        name: &str,
        command: impl FnOnce(&str) -> String,
    ) -> Result<Vec<u8>, MapError> {
        let path = self.kept.as_ref().map(|directory| directory.join(name));
        let known = path.as_deref().and_then(read_copy);
        let command = command(known.as_ref().map_or("-", |(identity, _)| identity));
        let mut output = Vec::new();
        self.remote
            .run(&command, &mut output)
            .map_err(|error| MapError::Other(error.to_string()))?;
        let garbled = || MapError::Other("the answer of the server cannot be understood".into());
        let end = output
            .iter()
            .position(|&byte| byte == b'\n')
            .ok_or_else(garbled)?;
        let content = output.split_off(end + 1);
        match (core::str::from_utf8(&output[..end]), known) {
            (Ok("same"), Some((_, kept))) => Ok(kept),
            (Ok(answer), _) => {
                let identity = answer.strip_prefix("new ").ok_or_else(garbled)?;
                if let Some(path) = &path {
                    // Without the copy the map is only fetched again next time.
                    drop(keep_copy(path, identity, &content));
                }
                Ok(content)
            }
            (Err(_), _) => Err(garbled()),
        }
    }
}

/// The identity and the content of a kept copy, which are one file so that they cannot disagree.
fn read_copy(path: &Path) -> Option<(String, Vec<u8>)> {
    let mut copy = fs::read(path).ok()?;
    let end = copy.iter().position(|&byte| byte == b'\n')?;
    let content = copy.split_off(end + 1);
    copy.pop();
    Some((String::from_utf8(copy).ok()?, content))
}

fn keep_copy(path: &Path, identity: &str, content: &[u8]) -> io::Result<()> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(directory)?;
    let mut copy = NamedTempFile::new_in(directory)?;
    writeln!(copy, "{identity}")?;
    copy.write_all(content)?;
    copy.persist(path)?;
    Ok(())
}

/// The files of a bundle, as the server prints them.
fn unbundled(mut bundle: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    while !bundle.is_empty() {
        let mut line = || {
            let end = bundle.iter().position(|&byte| byte == b'\n')?;
            let (line, rest) = bundle.split_at(end);
            bundle = &rest[1..];
            core::str::from_utf8(line).ok()
        };
        let name = line()?.to_string();
        let size = line()?.parse().ok()?;
        let (content, rest) = bundle.split_at_checked(size)?;
        files.push((name, content.to_vec()));
        bundle = rest;
    }
    Some(files)
}

/// The names in lists that fit into a command.
fn lists(names: &[String]) -> Vec<String> {
    let mut lists = Vec::<String>::new();
    for name in names {
        match lists.last_mut() {
            Some(list) if list.len() + name.len() < LONGEST_LIST => {
                list.push('\n');
                list.push_str(name);
            }
            _ => lists.push(name.clone()),
        }
    }
    lists
}

impl<R: Remote> ServerMaps<R> {
    /// The files of one list, found in the order the server searches them.
    fn bundle(&self, list: &str) -> Result<Vec<(String, Vec<u8>)>, MapError> {
        let mut hasher = DefaultHasher::new();
        list.hash(&mut hasher);
        let name = format!("assets-{:016x}", hasher.finish());
        let bundle = self.kept_or_fetched(&format!("{name}.bundle"), |known| {
            format!(
                "python3 -I -c {} {} {} {}",
                ssh::quoted(ASSET_SCRIPT),
                ssh::quoted(&self.directory),
                ssh::quoted(known),
                ssh::quoted(list),
            )
        })?;
        unbundled(&bundle)
            .ok_or_else(|| MapError::Other("the files of the server are cut off".into()))
    }
}

impl<R: Remote> AssetSource for ServerMaps<R> {
    fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
        let scripts = self.bundle("scripts/*.shader")?;
        Ok(scripts.into_iter().map(|(_, content)| content).collect())
    }

    fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
        let mut found = BTreeMap::new();
        for list in lists(names) {
            found.extend(self.bundle(&list)?);
        }
        Ok(found)
    }
}

/// A place that has maps and what they look like.
pub(crate) trait Place: MapSource + AssetSource {}

impl<T: MapSource + AssetSource> Place for T {}

/// Asks one place after the other.
pub(crate) struct Places(pub(crate) Vec<Box<dyn Place>>);

impl AssetSource for Places {
    /// The scripts of all places; a place that fails is left out as long as another one answers.
    fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
        let mut scripts = Vec::new();
        let mut failure = None;
        for place in &self.0 {
            match place.shader_scripts() {
                Ok(found) => scripts.extend(found),
                Err(error) => failure = Some(error),
            }
        }
        match failure {
            Some(error) if scripts.is_empty() => Err(error),
            _ => Ok(scripts),
        }
    }

    fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
        let mut found = BTreeMap::new();
        let mut missing = names.to_vec();
        let mut failure = None;
        for place in &self.0 {
            if missing.is_empty() {
                break;
            }
            match place.files(&missing) {
                Ok(files) => found.extend(files),
                Err(error) => failure = Some(error),
            }
            missing.retain(|name| !found.contains_key(name));
        }
        match failure {
            Some(error) if found.is_empty() => Err(error),
            _ => Ok(found),
        }
    }
}

impl MapSource for Places {
    fn bsp(&self, map: &MapName) -> Result<Vec<u8>, MapError> {
        let mut failures = Vec::new();
        for place in &self.0 {
            match place.bsp(map) {
                Ok(content) => return Ok(content),
                Err(error) => failures.push(error.to_string()),
            }
        }
        Err(if failures.is_empty() {
            MapError::Missing(map.clone())
        } else {
            MapError::Other(failures.join("; "))
        })
    }
}

#[cfg(all(test, unix))]
mod maps_tests {
    use alloc::sync::Arc;
    use std::process::Command;
    use std::sync::Mutex;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::map::GameFolder;
    use crate::ssh::{RemoteError, run};

    /// Runs the commands in a shell of this machine and notes how much they print.
    #[derive(Clone)]
    struct Here(PathBuf, Arc<Mutex<Vec<usize>>>);

    impl Remote for Here {
        fn label(&self) -> String {
            "here".into()
        }

        fn run(&self, command: &str, output: &mut dyn Write) -> Result<(), RemoteError> {
            let mut shell = Command::new("sh");
            shell.arg("-c").arg(command).current_dir(&self.0);
            let mut printed = Vec::new();
            run(shell, &mut printed)?;
            self.1.lock().expect("noted").push(printed.len());
            output.write_all(&printed).map_err(RemoteError::Output)
        }
    }

    fn archive(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().expect("a directory")).expect("created");
        let mut writer = ZipWriter::new(fs::File::create(path).expect("created"));
        writer
            .start_file("maps/Arena.bsp", SimpleFileOptions::default())
            .expect("started");
        writer.write_all(content).expect("written");
        writer.finish().expect("finished");
    }

    fn name(map: &str) -> MapName {
        MapName::new(map).expect("a name")
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_map_is_fetched_once_and_again_after_a_change() -> io::Result<()> {
        let server = tempfile::tempdir()?;
        let kept = tempfile::tempdir()?;
        let game = server.path().join("qlds");
        archive(&game.join("baseq3/pak00.pk3"), b"first version\n\0");
        let here = Here(server.path().into(), Arc::default());
        let maps = ServerMaps::new(here.clone(), "", Some(kept.path().join("maps")));
        let fetch = || maps.bsp(&name("arena")).expect("found");

        assert_eq!(fetch(), b"first version\n\0");
        assert_eq!(fetch(), b"first version\n\0");
        let workshop = game.join(crate::map::WORKSHOP_DIRECTORY).join("7/new.pk3");
        archive(&workshop, b"workshop");
        assert_eq!(fetch(), b"workshop");
        assert_eq!(
            GameFolder::new(game).bsp(&name("arena")).expect("found"),
            b"workshop"
        );

        let printed = here.1.lock().expect("noted").clone();
        assert_eq!(printed[1], "same\n".len());
        Ok(())
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn textures_of_a_server_are_fetched_once_and_found_like_in_a_folder() -> io::Result<()> {
        let server = tempfile::tempdir()?;
        let kept = tempfile::tempdir()?;
        let game = server.path().join("qlds");
        let put = |place: &str, name: &str, content: &[u8]| {
            let path = game.join(place);
            fs::create_dir_all(path.parent().expect("a directory")).expect("created");
            let mut writer = ZipWriter::new(fs::File::create(path).expect("created"));
            writer
                .start_file(name, SimpleFileOptions::default())
                .expect("started");
            writer.write_all(content).expect("written");
            writer.finish().expect("finished");
        };
        put("baseq3/pak00.pk3", "textures/Test/wall.jpg", b"old\n\0");
        put("baseq3/pak01.pk3", "textures/test/wall.jpg", b"new\n\0");
        put("baseq3/pak02.pk3", "scripts/base.shader", b"base");
        let here = Here(server.path().into(), Arc::default());
        let maps = ServerMaps::new(here.clone(), "", Some(kept.path().join("maps")));
        let names = ["wall", "sky"].map(|name| format!("textures/test/{name}.jpg"));

        let fetch = || maps.files(&names).expect("fetched");
        let first = fetch();

        assert_eq!(first, fetch());
        assert_eq!(
            first,
            GameFolder::new(game.clone()).files(&names).expect("read")
        );
        assert_eq!(
            first.into_values().collect::<Vec<_>>(),
            [b"new\n\0".to_vec()]
        );
        assert_eq!(maps.shader_scripts().expect("fetched"), [b"base".to_vec()]);
        let printed = here.1.lock().expect("noted").clone();
        assert_eq!(printed[1], "same\n".len());
        Ok(())
    }

    #[rstest]
    #[case::no_line(b"cut off".as_slice())]
    #[case::empty(b"".as_slice())]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_damaged_copy_is_fetched_again(#[case] damage: &[u8]) -> io::Result<()> {
        let server = tempfile::tempdir()?;
        let kept = tempfile::tempdir()?;
        archive(&server.path().join("qlds/baseq3/pak00.pk3"), b"content");
        let here = Here(server.path().into(), Arc::default());
        let maps = ServerMaps::new(here, "", Some(kept.path().into()));
        maps.bsp(&name("arena")).expect("found");

        fs::write(kept.path().join("arena.bsp"), damage)?;

        assert_eq!(maps.bsp(&name("arena")).expect("found"), b"content");
        assert_eq!(fs::read_dir(kept.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn long_lists_of_files_are_split() {
        let names: Vec<String> = (0..1000)
            .map(|number| format!("textures/a/rather/long/name/number{number}.jpg"))
            .collect();

        let lists = lists(&names);

        assert!(lists.len() > 1);
        assert!(lists.iter().all(|list| list.len() <= LONGEST_LIST));
        assert_eq!(lists.join("\n"), names.join("\n"));
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_missing_map_is_explained() {
        let server = tempfile::tempdir().expect("a directory");
        let maps = ServerMaps::new(Here(server.path().into(), Arc::default()), "game's", None);

        let places = Places(Vec::from([Box::new(maps) as Box<dyn Place>]));
        let error = places.bsp(&name("arena")).expect_err("missing");

        assert_eq!(
            error.to_string(),
            "ssh: the map arena was not found below game's"
        );
        assert_eq!(
            Places(Vec::new())
                .bsp(&name("arena"))
                .expect_err("nowhere")
                .to_string(),
            "the map arena was not found"
        );
    }
}
