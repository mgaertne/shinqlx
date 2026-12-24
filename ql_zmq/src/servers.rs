//! The server files `servers/<name>.toml` of the config directory, which `ql_rcon` and `ql_stats` read.
//!
//! A file has one table per interface of the server: `[rcon]` and `[stats]`. Both take `host`, `port` and `password`;
//! without `host` the host of the other table is used with the own `port`, because the two ports and passwords usually
//! differ while the machine is the same. `[rcon]` also holds `identity` and `color`.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use directories::ProjectDirs;
use tempfile::NamedTempFile;
pub use toml_edit::DocumentMut;
use toml_edit::{Item, Table, TableLike, value};

const CONFIG_DIR_NAME: &str = "ql_zmq";

/// The config directory, `~/.config/ql_zmq/` on Linux.
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", CONFIG_DIR_NAME).map(|dirs| dirs.config_dir().to_path_buf())
}

/// A server name becomes a file name, so it may not contain path separators or start with a dot.
#[must_use]
pub fn is_server_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// The file `servers/<name>.toml` in the config directory.
#[must_use]
pub fn server_file(name: &str) -> Option<PathBuf> {
    config_dir().and_then(|dir| server_file_in(&dir, name))
}

/// The file `servers/<name>.toml` below `dir`, if `name` is a valid server name.
#[must_use]
pub fn server_file_in(dir: &Path, name: &str) -> Option<PathBuf> {
    is_server_name(name).then(|| dir.join("servers").join(format!("{name}.toml")))
}

/// `host` as a ZMQ URI, `tcp://` is assumed when it names no scheme.
#[must_use]
pub fn with_scheme(host: String) -> String {
    if host.contains("://") {
        host
    } else {
        format!("tcp://{host}")
    }
}

/// The path that was looked up for the server `name`, an error when there is none.
pub fn path_for(name: &str, path: Option<PathBuf>) -> io::Result<PathBuf> {
    path.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("'{name}' is not a valid server name or there is no config directory"),
        )
    })
}

/// `path` when the server file of `name` exists, otherwise an error that says how to create it.
pub fn existing(name: &str, path: PathBuf) -> io::Result<PathBuf> {
    if !path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "no server file {}; create it with --save-server {name} and the connection options",
                path.display()
            ),
        ));
    }

    Ok(path)
}

/// What to tell the user when other users can read a password in the file.
#[must_use]
pub fn exposure_warning(path: &Path) -> Option<String> {
    password_is_exposed(path).then(|| {
        format!(
            "Warning: {} holds a password and can be read by other users, \
            restrict it with chmod 600.",
            path.display()
        )
    })
}

/// The interface of a server, which has its own table in the server file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interface {
    /// The ZMQ rcon interface, table `[rcon]`.
    Rcon,
    /// The ZMQ stats interface, table `[stats]`.
    Stats,
}

impl Interface {
    const fn table(self) -> &'static str {
        match self {
            Self::Rcon => "rcon",
            Self::Stats => "stats",
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Rcon => Self::Stats,
            Self::Stats => Self::Rcon,
        }
    }
}

/// How to reach an interface of a server; what the file does not say stays `None`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The ZMQ URI of the interface.
    pub host: Option<String>,
    /// The password of the interface.
    pub password: Option<String>,
}

/// `endpoint` with its port replaced, `tcp://127.0.0.1:27961` and `27962` give `tcp://127.0.0.1:27962`.
#[must_use]
pub fn with_port(endpoint: &str, port: i64) -> String {
    let base = endpoint
        .rsplit_once(':')
        .filter(|(_, last)| last.chars().all(|c| c.is_ascii_digit()))
        .map_or(endpoint, |(base, _)| base);
    format!("{base}:{port}")
}

/// Reads the file; a file that does not exist is an empty document.
pub fn read_document(path: &Path) -> io::Result<DocumentMut> {
    match fs::read_to_string(path) {
        Ok(text) => text
            .parse::<DocumentMut>()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(err) => Err(err),
    }
}

fn table_of(document: &DocumentMut, interface: Interface) -> Option<&dyn TableLike> {
    document
        .get(interface.table())
        .and_then(Item::as_table_like)
}

/// The value `key` of the table of `interface`.
///
/// A value of another type than `convert` accepts is an error that names the table, the key and what is expected.
fn typed<T>(
    document: &DocumentMut,
    interface: Interface,
    key: &str,
    expected: &str,
    convert: impl Fn(&Item) -> Option<T>,
) -> io::Result<Option<T>> {
    table_of(document, interface)
        .and_then(|table| table.get(key))
        .map(|item| {
            convert(item).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("[{}] {key} must be {expected}", interface.table()),
                )
            })
        })
        .transpose()
}

/// The text `key` of the table of `interface`.
pub fn text(document: &DocumentMut, interface: Interface, key: &str) -> io::Result<Option<String>> {
    typed(document, interface, key, "a text", |item| {
        item.as_str().map(str::to_string)
    })
}

/// The switch `key` of the table of `interface`, `true` or `false`.
pub fn flag(document: &DocumentMut, interface: Interface, key: &str) -> io::Result<Option<bool>> {
    typed(document, interface, key, "true or false", Item::as_bool)
}

/// The list of texts `key` of the table of `interface`.
pub fn list(
    document: &DocumentMut,
    interface: Interface,
    key: &str,
) -> io::Result<Option<Vec<String>>> {
    typed(document, interface, key, "a list of texts", |item| {
        item.as_array()?
            .iter()
            .map(|entry| entry.as_str().map(str::to_string))
            .collect()
    })
}

/// The value `key` of the table of `interface` as one of the names of `T`, the case does not matter.
pub fn choice<T: ValueEnum>(
    document: &DocumentMut,
    interface: Interface,
    key: &str,
) -> io::Result<Option<T>> {
    text(document, interface, key)?
        .map(|text| {
            T::from_str(&text, true).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("unknown {key} '{text}' in [{}]", interface.table()),
                )
            })
        })
        .transpose()
}

fn number(document: &DocumentMut, interface: Interface, key: &str) -> io::Result<Option<i64>> {
    typed(document, interface, key, "a number", Item::as_integer)
}

/// The host and password of `interface`; without a `host` the one of the other interface with the own `port` is used.
pub fn endpoint(document: &DocumentMut, interface: Interface) -> io::Result<Endpoint> {
    let host = match text(document, interface, "host")? {
        Some(host) => Some(host),
        None => number(document, interface, "port")?
            .zip(text(document, interface.other(), "host")?)
            .map(|(port, other)| with_port(&other, port)),
    };

    Ok(Endpoint {
        host,
        password: text(document, interface, "password")?,
    })
}

/// The connection of `interface` in the file, see [`endpoint`].
pub fn read_endpoint(path: &Path, interface: Interface) -> io::Result<Endpoint> {
    endpoint(&read_document(path)?, interface)
}

/// Writes the settings that are `Some` into the table of `interface`, readable for the owner only.
///
/// Other content of the file stays.
pub fn save_settings(
    path: &Path,
    interface: Interface,
    settings: &[(&str, Option<&str>)],
) -> io::Result<()> {
    let mut document = read_document(path)?;

    if table_of(&document, interface).is_none() {
        document[interface.table()] = Item::Table(Table::new());
    }
    if let Some(table) = document[interface.table()].as_table_like_mut() {
        for (key, setting) in settings {
            if let Some(setting) = setting {
                table.insert(key, value(*setting));
            }
        }
    }

    write_private(path, &document.to_string())
}

/// Writes the host and password of `endpoint` into the table of `interface`, see [`save_settings`].
pub fn save_endpoint(path: &Path, interface: Interface, endpoint: &Endpoint) -> io::Result<()> {
    save_settings(
        path,
        interface,
        &[
            ("host", endpoint.host.as_deref()),
            ("password", endpoint.password.as_deref()),
        ],
    )
}

/// Replaces the file by one with `text` that only the owner can read, and creates its directory. A failure
/// leaves the file as it was.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    // A linked file is replaced where it lies, so that the link stays.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let directory = target
        .parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;

    // Temporary files can be read by their owner only.
    let mut file = NamedTempFile::new_in(directory)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(&target)?;
    Ok(())
}

/// `true` when other users can read a file that holds a password.
#[cfg(unix)]
#[must_use]
pub fn password_is_exposed(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    let has_password = read_document(path).is_ok_and(|document| {
        [Interface::Rcon, Interface::Stats]
            .into_iter()
            .filter_map(|interface| text(&document, interface, "password").ok().flatten())
            .any(|password| !password.is_empty())
    });
    has_password && fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o077 != 0)
}

/// Always `false`: only Unix file permissions can tell, and Windows keeps the file in the profile of the user.
#[cfg(not(unix))]
pub fn password_is_exposed(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod servers_tests {
    use std::fs;

    use super::{
        Endpoint, Interface, choice, existing, flag, is_server_name, list, password_is_exposed,
        path_for, read_endpoint, save_endpoint, server_file_in, text, with_port, with_scheme,
    };

    #[test]
    fn switches_and_lists_are_read_with_their_types() {
        let document = "[stats]\ntimestamp = true\ntypes = [\"A\", \"B\"]\n"
            .parse()
            .expect("the document is valid");

        assert_eq!(
            flag(&document, Interface::Stats, "timestamp").expect("a switch"),
            Some(true)
        );
        assert_eq!(
            list(&document, Interface::Stats, "types").expect("a list"),
            Some(vec!["A".to_string(), "B".to_string()])
        );
        assert_eq!(
            flag(&document, Interface::Stats, "missing").expect("nothing is set"),
            None
        );
        assert_eq!(
            flag(&document, Interface::Rcon, "timestamp").expect("the table is missing"),
            None
        );
    }

    #[test]
    fn a_choice_is_read_by_name_and_an_unknown_one_is_reported() {
        use crate::ColorChoice;

        let document = "[stats]\ncolor = \"Never\"\n[rcon]\ncolor = \"rainbow\"\n"
            .parse()
            .expect("the document is valid");

        assert_eq!(
            choice::<ColorChoice>(&document, Interface::Stats, "color").expect("a known name"),
            Some(ColorChoice::Never)
        );
        assert_eq!(
            choice::<ColorChoice>(&document, Interface::Stats, "missing").expect("nothing is set"),
            None
        );
        assert_eq!(
            choice::<ColorChoice>(&document, Interface::Rcon, "color")
                .expect_err("an unknown name")
                .to_string(),
            "unknown color 'rainbow' in [rcon]"
        );
    }

    #[test]
    fn a_value_of_the_wrong_type_names_the_table_and_the_key() {
        let document = "[stats]\ntimestamp = \"yes\"\ntypes = [1]\nhost = 3\nport = \"x\"\n"
            .parse()
            .expect("the document is valid");

        for message in [
            flag(&document, Interface::Stats, "timestamp")
                .expect_err("not a switch")
                .to_string(),
            list(&document, Interface::Stats, "types")
                .expect_err("not a list of texts")
                .to_string(),
            text(&document, Interface::Stats, "host")
                .expect_err("not a text")
                .to_string(),
            super::endpoint(&document, Interface::Stats)
                .expect_err("the host is not a text")
                .to_string(),
        ] {
            assert!(message.starts_with("[stats] "), "{message}");
        }
    }

    fn endpoint(host: Option<&str>, password: Option<&str>) -> Endpoint {
        Endpoint {
            host: host.map(str::to_string),
            password: password.map(str::to_string),
        }
    }

    #[test]
    fn server_names_are_plain_file_names() {
        assert!(is_server_name("crimson-arena_2.test"));
        assert!(!is_server_name(""));
        assert!(!is_server_name(".hidden"));
        assert!(!is_server_name("a/b"));
    }

    #[test]
    fn a_server_file_lies_in_the_servers_directory_below_the_given_one() {
        let dir = std::path::Path::new("/config");

        assert_eq!(
            server_file_in(dir, "crimson-arena"),
            Some(std::path::PathBuf::from(
                "/config/servers/crimson-arena.toml"
            ))
        );
        assert_eq!(server_file_in(dir, "../crimson-arena"), None);
    }

    #[test]
    fn with_scheme_assumes_tcp_only_without_a_scheme() {
        assert_eq!(
            with_scheme("192.0.2.1:27961".to_string()),
            "tcp://192.0.2.1:27961"
        );
        assert_eq!(
            with_scheme("ipc:///tmp/arena".to_string()),
            "ipc:///tmp/arena"
        );
    }

    #[test]
    fn a_name_without_a_path_is_reported() {
        let message = path_for("../crimson-arena", None)
            .expect_err("there is no path")
            .to_string();

        assert!(message.contains("not a valid server name"), "{message}");
    }

    #[test]
    fn a_missing_server_file_is_reported_with_the_way_to_create_it() {
        let path = std::path::Path::new("/nonexistent/crimson-arena.toml").to_path_buf();

        let message = existing("crimson-arena", path)
            .expect_err("the file does not exist")
            .to_string();

        assert!(message.contains("--save-server crimson-arena"), "{message}");
    }

    #[test]
    fn with_port_replaces_the_port_of_an_endpoint() {
        assert_eq!(
            with_port("tcp://192.0.2.1:27961", 27962),
            "tcp://192.0.2.1:27962"
        );
        assert_eq!(
            with_port("tcp://arena.invalid", 27962),
            "tcp://arena.invalid:27962"
        );
    }

    #[test]
    fn each_interface_reads_its_own_table() {
        let dir = tempdir("tables");
        let path = dir.join("arena.toml");
        fs::write(
            &path,
            "[rcon]\nhost = \"tcp://192.0.2.1:28960\"\npassword = \"rcon\"\n\
            [stats]\nhost = \"tcp://192.0.2.1:27961\"\npassword = \"stats\"\n",
        )
        .expect("the file can be written");

        assert_eq!(
            read_endpoint(&path, Interface::Rcon).expect("the file is valid"),
            endpoint(Some("tcp://192.0.2.1:28960"), Some("rcon"))
        );
        assert_eq!(
            read_endpoint(&path, Interface::Stats).expect("the file is valid"),
            endpoint(Some("tcp://192.0.2.1:27961"), Some("stats"))
        );
    }

    #[test]
    fn the_sample_server_file_is_valid_and_says_what_it_documents() {
        let dir = tempdir("sample");
        let path = dir.join("crimson-arena.toml");
        fs::write(&path, include_str!("../servers.example.toml")).expect("writable");

        assert_eq!(
            read_endpoint(&path, Interface::Rcon).expect("the sample is valid"),
            endpoint(Some("tcp://192.0.2.1:28960"), Some("change-me-rcon"))
        );
        assert_eq!(
            read_endpoint(&path, Interface::Stats).expect("the sample is valid"),
            endpoint(Some("tcp://192.0.2.1:27960"), Some("change-me-stats"))
        );
    }

    #[test]
    fn a_port_goes_with_the_host_of_the_other_interface() {
        let dir = tempdir("port");
        let path = dir.join("arena.toml");
        fs::write(
            &path,
            "[rcon]\nhost = \"tcp://192.0.2.1:28960\"\npassword = \"rcon\"\n\
            [stats]\nport = 27962\npassword = \"stats\"\n",
        )
        .expect("the file can be written");

        assert_eq!(
            read_endpoint(&path, Interface::Stats).expect("the file is valid"),
            endpoint(Some("tcp://192.0.2.1:27962"), Some("stats"))
        );

        fs::write(
            &path,
            "[stats]\nhost = \"tcp://192.0.2.1:27961\"\n[rcon]\nport = 28960\n",
        )
        .expect("the file can be written");

        assert_eq!(
            read_endpoint(&path, Interface::Rcon)
                .expect("the file is valid")
                .host
                .as_deref(),
            Some("tcp://192.0.2.1:28960")
        );
    }

    #[test]
    fn a_host_wins_over_the_port() {
        let dir = tempdir("host");
        let path = dir.join("arena.toml");
        fs::write(
            &path,
            "[rcon]\nhost = \"tcp://192.0.2.1:28960\"\n\
            [stats]\nhost = \"tcp://192.0.2.9:30000\"\nport = 27962\n",
        )
        .expect("the file can be written");

        let stats = read_endpoint(&path, Interface::Stats).expect("the file is valid");

        assert_eq!(stats.host.as_deref(), Some("tcp://192.0.2.9:30000"));
        assert_eq!(stats.password, None);
    }

    #[test]
    fn a_file_without_the_table_gives_nothing() {
        let dir = tempdir("none");
        let path = dir.join("arena.toml");
        fs::write(&path, "[rcon]\nhost = \"tcp://192.0.2.1:28960\"\n").expect("writable");

        assert_eq!(
            read_endpoint(&path, Interface::Stats).expect("the file is valid"),
            Endpoint::default()
        );
        assert_eq!(
            read_endpoint(&dir.join("missing.toml"), Interface::Rcon).expect("no file is fine"),
            Endpoint::default()
        );
    }

    #[test]
    fn saving_keeps_the_rest_of_the_file_and_is_private() {
        let dir = tempdir("save");
        let path = dir.join("arena.toml");
        fs::write(
            &path,
            "# my server\n[rcon]\nhost = \"tcp://192.0.2.1:28960\"\n",
        )
        .expect("writable");

        save_endpoint(
            &path,
            Interface::Stats,
            &endpoint(Some("tcp://192.0.2.1:27962"), Some("stats")),
        )
        .expect("the file can be saved");

        let text = fs::read_to_string(&path).expect("readable");
        assert!(text.contains("# my server"));
        assert!(text.contains("host = \"tcp://192.0.2.1:28960\""));
        assert!(text.contains("[stats]"));
        assert!(!password_is_exposed(&path));
        assert_eq!(
            read_endpoint(&path, Interface::Stats)
                .expect("the file is valid")
                .host
                .as_deref(),
            Some("tcp://192.0.2.1:27962")
        );
    }

    #[test]
    fn an_inline_table_is_read_and_keeps_its_other_values_when_saved() {
        let dir = tempdir("inline");
        let path = dir.join("arena.toml");
        fs::write(
            &path,
            "rcon = { host = \"tcp://192.0.2.1:28960\", identity = \"deck\" }\n",
        )
        .expect("writable");

        save_endpoint(&path, Interface::Rcon, &endpoint(None, Some("rcon")))
            .expect("the file can be saved");

        assert_eq!(
            read_endpoint(&path, Interface::Rcon).expect("the file is valid"),
            endpoint(Some("tcp://192.0.2.1:28960"), Some("rcon"))
        );
        let document = super::read_document(&path).expect("the file is valid");
        assert_eq!(
            text(&document, Interface::Rcon, "identity").expect("a text"),
            Some("deck".to_string())
        );
    }

    #[cfg(unix)]
    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn saving_replaces_the_file_a_link_points_to() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = tempdir("link");
        let (target, link) = (dir.join("kept.toml"), dir.join("arena.toml"));
        fs::write(&target, "").expect("writable");
        symlink(&target, &link).expect("linked");

        super::write_private(&link, "# new\n").expect("the file can be saved");

        assert_eq!(fs::read_to_string(&target).expect("readable"), "# new\n");
        assert!(fs::symlink_metadata(&link).expect("there").is_symlink());
        let mode = fs::metadata(&target).expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(fs::read_dir(&dir).expect("listed").count(), 2);
    }

    #[test]
    fn a_password_in_a_readable_file_is_exposed() {
        let dir = tempdir("exposed");
        for (name, text) in [
            ("stats.toml", "[stats]\npassword = \"stats\"\n"),
            ("rcon.toml", "[rcon]\npassword = \"rcon\"\n"),
        ] {
            let path = dir.join(name);
            fs::write(&path, text).expect("writable");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
                assert!(password_is_exposed(&path), "{name}");
            }
        }
    }

    fn tempdir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ql_zmq_servers_{name}_{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("a temp dir can be created");
        dir
    }
}
