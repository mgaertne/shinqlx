//! The servers the user can connect to: the own configuration, the server files of the ZMQ tools and the
//! hosts of OpenSSH.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use directories::{BaseDirs, ProjectDirs};
use ql_zmq::{
    console::{ServerFile, SessionFiles},
    servers::{self, Endpoint, Interface},
};
use toml_edit::{Item, Table};

use super::putty;

const TABLE: &str = "ssh";
const COMPLETIONS: &str = "completions";
const FILE_EXTENSION: &str = "toml";
const DEEPEST_INCLUDE: u8 = 8;
const PLINK: &str = "plink";

/// The program that connects to a server over SSH.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SshClient {
    /// `ssh` of OpenSSH, with its configuration.
    #[default]
    OpenSsh,
    /// `plink` of PuTTY, with its saved sessions and Pageant.
    Plink,
}

/// How to reach the recordings of a server over SSH.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshTarget {
    /// The program that connects.
    pub client: SshClient,
    /// A host name, an address, a host of the OpenSSH configuration or, for `plink`, a saved session.
    pub host: String,
    /// The user, if the OpenSSH configuration does not decide it.
    pub user: Option<String>,
    /// The port, if the OpenSSH configuration does not decide it.
    pub port: Option<u16>,
    /// The file with the private key, if the OpenSSH configuration does not decide it.
    pub identity: Option<PathBuf>,
    /// The directory with the recordings, absolute or relative to the home directory on the server.
    pub recordings: String,
    /// The directory of the game on the server, where maps are; empty for `qlds`.
    pub game: String,
}

/// How to reach the rcon or stats interface of a server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ZmqTarget {
    /// The ZMQ URI of the interface.
    pub host: String,
    /// The password, empty for a server without one.
    pub password: String,
}

impl core::fmt::Debug for ZmqTarget {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("ZmqTarget")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// What a connection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The recordings, over SSH.
    Recordings,
    /// The rcon console.
    Rcon,
    /// The stats messages.
    Stats,
}

/// Where to connect to, by what the connection is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The recordings, over SSH.
    Recordings(SshTarget),
    /// The rcon console.
    Rcon(ZmqTarget),
    /// The stats messages.
    Stats(ZmqTarget),
}

/// Whose configuration a server belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// QL Deck, which saves and deletes it.
    Own,
    /// `ql_rcon` and `ql_stats`; only read here.
    ZmqTools,
}

/// Where an rcon console finds and keeps what a server reports, for the completion.
#[derive(Debug, Clone, Default)]
pub(crate) struct CompletionFiles {
    /// The files of the ZMQ tools, which are only read.
    pub(crate) of_zmq_tools: Option<SessionFiles>,
    /// The files of QL Deck.
    pub(crate) keep: SessionFiles,
    /// Whether to ask the server for its lists once connected.
    pub(crate) fetch: bool,
    /// The file that keeps the commands typed to the server, none to keep them for this start only.
    pub(crate) history: Option<PathBuf>,
}

impl CompletionFiles {
    /// All files to complete from, those that win last.
    pub(crate) fn sources(&self) -> impl Iterator<Item = &SessionFiles> {
        self.of_zmq_tools.iter().chain([&self.keep])
    }
}

/// Where the connections of the user are found.
#[derive(Debug, Clone, Default)]
pub struct Connections {
    /// The directory with one file per saved server.
    pub servers: Option<PathBuf>,
    /// The directory with the server files of `ql_rcon` and `ql_stats`.
    pub zmq_servers: Option<PathBuf>,
    /// The configuration file of OpenSSH.
    pub ssh_config: Option<PathBuf>,
    /// The program that reads the registry of Windows, where PuTTY keeps its sessions.
    pub registry: Option<PathBuf>,
    /// The home directory, where the commands typed to a server are kept; none keeps them for one start only.
    pub home: Option<PathBuf>,
}

impl Connections {
    /// The places of the current user.
    pub fn of_user() -> Self {
        Self {
            servers: ProjectDirs::from("", "", "ql_deck")
                .map(|directories| directories.config_dir().join("servers")),
            zmq_servers: servers::config_dir().map(|directory| directory.join("servers")),
            ssh_config: BaseDirs::new()
                .map(|directories| directories.home_dir().join(".ssh").join("config")),
            registry: cfg!(windows).then(|| "reg".into()),
            home: BaseDirs::new().map(|directories| directories.home_dir().to_path_buf()),
        }
    }

    /// The names of the servers of a configuration that say how to reach them for `kind`, in alphabetical
    /// order.
    pub fn saved(&self, origin: Origin, kind: Kind) -> Vec<String> {
        let Some(entries) = self
            .directory(origin)
            .and_then(|directory| fs::read_dir(directory).ok())
        else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == FILE_EXTENSION))
            .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
            .filter(|name| self.load(origin, name, kind).is_ok())
            .collect();
        names.sort();
        names
    }

    /// The hosts the OpenSSH configuration names, without patterns.
    pub fn ssh_hosts(&self) -> Vec<String> {
        let mut hosts = Vec::new();
        if let Some(config) = &self.ssh_config
            && let Some(directory) = config.parent()
        {
            collect_hosts(config, directory, 0, &mut hosts);
        }
        hosts
    }

    /// The saved sessions of PuTTY.
    pub fn putty_sessions(&self) -> Vec<String> {
        self.registry
            .as_deref()
            .map(putty::saved_sessions)
            .unwrap_or_default()
    }

    /// The completion files of the rcon console of `target`. The server file of the ZMQ tools called `name`
    /// counts if it names the same host.
    pub(crate) fn completion_files(&self, name: &str, target: &ZmqTarget) -> CompletionFiles {
        let zmq_file = matches!(
            self.load(Origin::ZmqTools, name, Kind::Rcon),
            Ok(Target::Rcon(saved)) if saved.host == target.host
        )
        .then(|| self.file(Origin::ZmqTools, name).ok())
        .flatten();
        let fetch = zmq_file.as_ref().is_some_and(|path| {
            ServerFile::new(path.clone())
                .connection()
                .is_ok_and(|connection| connection.fetch_completions == Some(true))
        });
        let host = &target.host;
        let of_zmq_tools = self
            .zmq_servers
            .as_deref()
            .and_then(Path::parent)
            .map(|directory| {
                let profile = zmq_file.is_some().then(|| name.to_string());
                SessionFiles::new(host.clone(), profile, Some(directory.to_path_buf()))
            });
        let directory = self
            .servers
            .as_deref()
            .and_then(Path::parent)
            .map(|directory| directory.join(COMPLETIONS));
        let slug = SessionFiles::new(host.clone(), None, None).host_slug();
        let history = self
            .home
            .as_deref()
            .map(|home| SessionFiles::new(host.clone(), None, None).history_file_in(home));
        CompletionFiles {
            of_zmq_tools,
            keep: SessionFiles::new(host.clone(), slug, directory),
            fetch,
            history,
        }
    }

    /// Reads how to reach a server; fails if its file does not say that for `kind`.
    pub fn load(&self, origin: Origin, name: &str, kind: Kind) -> io::Result<Target> {
        let path = self.file(origin, name)?;
        if !path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "there is no such server",
            ));
        }
        match kind {
            Kind::Recordings => load_ssh(&path).map(Target::Recordings),
            Kind::Rcon => load_zmq(&path, Interface::Rcon).map(Target::Rcon),
            Kind::Stats => load_zmq(&path, Interface::Stats).map(Target::Stats),
        }
    }

    /// Saves how to reach a server under a name of the own configuration, keeping everything else its file
    /// holds. The file can only be read by its owner, because it may hold passwords.
    pub fn save(&self, name: &str, target: &Target) -> io::Result<()> {
        let path = self.file(Origin::Own, name)?;
        match target {
            Target::Recordings(ssh) => save_ssh(&path, ssh),
            Target::Rcon(zmq) => save_zmq(&path, Interface::Rcon, zmq),
            Target::Stats(zmq) => save_zmq(&path, Interface::Stats, zmq),
        }
    }

    /// Removes a server of the own configuration with everything its file holds.
    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.file(Origin::Own, name)?)
    }

    fn directory(&self, origin: Origin) -> Option<&PathBuf> {
        match origin {
            Origin::Own => self.servers.as_ref(),
            Origin::ZmqTools => self.zmq_servers.as_ref(),
        }
    }

    fn file(&self, origin: Origin, name: &str) -> io::Result<PathBuf> {
        if !is_server_name(name) {
            return Err(invalid(
                "a name consists of letters, digits, spaces, '-', '_' and '.', and does not start with '.'",
            ));
        }
        self.directory(origin)
            .map(|directory| directory.join(alloc::format!("{name}.{FILE_EXTENSION}")))
            .ok_or_else(|| invalid("there is no configuration directory"))
    }
}

fn is_server_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.trim() == name
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || " -_.".contains(character))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn load_ssh(path: &Path) -> io::Result<SshTarget> {
    let document = servers::read_document(path)?;
    let table = document
        .get(TABLE)
        .and_then(Item::as_table_like)
        .ok_or_else(|| invalid("the file has no [ssh] table"))?;
    let text = |key: &str| {
        table
            .get(key)
            .and_then(Item::as_str)
            .map(ToString::to_string)
    };
    let port = table
        .get("port")
        .map(|port| {
            port.as_integer()
                .and_then(|port| u16::try_from(port).ok())
                .ok_or_else(|| invalid("the port is not a port number"))
        })
        .transpose()?;
    let client = match table.get("client").map(Item::as_str) {
        None => SshClient::OpenSsh,
        Some(Some(PLINK)) => SshClient::Plink,
        Some(_) => return Err(invalid("the SSH client is unknown")),
    };
    Ok(SshTarget {
        client,
        host: text("host").unwrap_or_default(),
        user: text("user"),
        port,
        identity: text("identity").map(PathBuf::from),
        recordings: text("recordings").unwrap_or_default(),
        game: text("game").unwrap_or_default(),
    })
}

fn load_zmq(path: &Path, interface: Interface) -> io::Result<ZmqTarget> {
    let endpoint = servers::read_endpoint(path, interface)?;
    let host = endpoint
        .host
        .ok_or_else(|| invalid("the file does not name a host for this interface"))?;
    Ok(ZmqTarget {
        host: servers::with_scheme(host),
        password: endpoint.password.unwrap_or_default(),
    })
}

fn save_ssh(path: &Path, target: &SshTarget) -> io::Result<()> {
    let mut document = servers::read_document(path)?;
    let mut table = Table::new();
    if target.client == SshClient::Plink {
        table.insert("client", toml_edit::value(PLINK));
    }
    table.insert("host", toml_edit::value(&target.host));
    if let Some(user) = &target.user {
        table.insert("user", toml_edit::value(user));
    }
    if let Some(port) = target.port {
        table.insert("port", toml_edit::value(i64::from(port)));
    }
    if let Some(identity) = &target.identity {
        table.insert(
            "identity",
            toml_edit::value(identity.to_string_lossy().as_ref()),
        );
    }
    table.insert("recordings", toml_edit::value(&target.recordings));
    if !target.game.is_empty() {
        table.insert("game", toml_edit::value(&target.game));
    }
    document.insert(TABLE, Item::Table(table));
    servers::write_private(path, &document.to_string())
}

fn save_zmq(path: &Path, interface: Interface, target: &ZmqTarget) -> io::Result<()> {
    let endpoint = Endpoint {
        host: Some(target.host.clone()),
        password: Some(target.password.clone()),
    };
    servers::save_endpoint(path, interface, &endpoint)
}

fn collect_hosts(file: &Path, ssh_directory: &Path, depth: u8, hosts: &mut Vec<String>) {
    let Ok(content) = fs::read_to_string(file) else {
        return;
    };
    for line in content.lines() {
        let Some((keyword, arguments)) = line
            .trim()
            .split_once(|character: char| character.is_whitespace() || character == '=')
        else {
            continue;
        };
        let arguments = arguments
            .trim_start_matches(|character: char| character.is_whitespace() || character == '=')
            .split_whitespace()
            .map(|argument| argument.trim_matches('"'))
            .take_while(|argument| !argument.starts_with('#'));
        if keyword.eq_ignore_ascii_case("host") {
            for host in arguments.filter(|host| !host.contains(['*', '?', '!'])) {
                if !hosts.iter().any(|known| known == host) {
                    hosts.push(host.into());
                }
            }
        } else if keyword.eq_ignore_ascii_case("include") && depth < DEEPEST_INCLUDE {
            for included in arguments.flat_map(|pattern| matching(pattern, ssh_directory)) {
                collect_hosts(&included, ssh_directory, depth + 1, hosts);
            }
        }
    }
}

/// The files an `Include` means; relative patterns start in the directory of the configuration.
fn matching(pattern: &str, ssh_directory: &Path) -> Vec<PathBuf> {
    let path = match (pattern.strip_prefix("~/"), BaseDirs::new()) {
        (Some(rest), Some(directories)) => directories.home_dir().join(rest),
        _ => ssh_directory.join(pattern),
    };
    path.to_str()
        .and_then(|pattern| glob::glob(pattern).ok())
        .map(|paths| paths.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod connections_tests {
    use alloc::format;

    use pretty_assertions::assert_eq;
    use ql_zmq::console::{CompletionStore, Fetched, Knowledge};
    use rstest::rstest;
    use tempfile::TempDir;

    use super::*;

    fn connections() -> (TempDir, Connections) {
        let directory = tempfile::tempdir().expect("a directory");
        let connections = Connections {
            servers: Some(directory.path().join("servers")),
            zmq_servers: Some(directory.path().join("zmq")),
            ssh_config: Some(directory.path().join("config")),
            registry: None,
            home: None,
        };
        (directory, connections)
    }

    fn ssh() -> Target {
        Target::Recordings(SshTarget {
            client: SshClient::OpenSsh,
            host: "crimson.example.invalid".into(),
            user: Some("quake".into()),
            port: Some(2222),
            identity: Some("/keys/arena".into()),
            recordings: "demos".into(),
            game: "servers/arena".into(),
        })
    }

    fn zmq(port: u16) -> ZmqTarget {
        ZmqTarget {
            host: format!("tcp://192.0.2.1:{port}"),
            password: "secret".into(),
        }
    }

    #[rstest]
    #[case::everything(ssh(), Kind::Recordings)]
    #[case::bare(
        Target::Recordings(SshTarget { host: "arena".into(), recordings: "demos".into(), ..SshTarget::default() }),
        Kind::Recordings,
    )]
    #[case::plink(
        Target::Recordings(SshTarget {
            client: SshClient::Plink,
            host: "crimson arena".into(),
            recordings: "demos".into(),
            ..SshTarget::default()
        }),
        Kind::Recordings,
    )]
    #[case::rcon(Target::Rcon(zmq(28960)), Kind::Rcon)]
    #[case::stats(Target::Stats(zmq(27960)), Kind::Stats)]
    fn a_saved_server_is_read_back(#[case] target: Target, #[case] kind: Kind) {
        let (_directory, connections) = connections();

        connections.save("crimson-arena", &target).expect("saved");

        assert_eq!(connections.saved(Origin::Own, kind), ["crimson-arena"]);
        let read = connections.load(Origin::Own, "crimson-arena", kind);
        assert_eq!(read.expect("read"), target);
    }

    #[test]
    fn one_file_holds_all_connections_of_a_server() {
        let (_directory, connections) = connections();
        let targets = [
            (Kind::Recordings, ssh()),
            (Kind::Rcon, Target::Rcon(zmq(28960))),
            (Kind::Stats, Target::Stats(zmq(27960))),
        ];

        for (_, target) in &targets {
            connections.save("arena", target).expect("saved");
        }
        connections.save("arena", &ssh()).expect("saved again");

        for (kind, target) in targets {
            let read = connections.load(Origin::Own, "arena", kind);
            assert_eq!(read.expect("read"), target);
        }
    }

    #[rstest]
    #[case::unknown("client = \"telnet\"")]
    #[case::no_text("client = 7")]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn an_unknown_ssh_client_is_an_error(#[case] client: &str) {
        let (directory, connections) = connections();
        let servers = directory.path().join("servers");
        fs::create_dir_all(&servers).expect("created");
        fs::write(
            servers.join("arena.toml"),
            format!("[ssh]\nhost = \"arena\"\n{client}\n"),
        )
        .expect("written");

        let error = connections
            .load(Origin::Own, "arena", Kind::Recordings)
            .expect_err("refused");

        assert_eq!(error.to_string(), "the SSH client is unknown");
    }

    #[test]
    fn a_server_is_only_listed_for_what_its_file_tells() {
        let (_directory, connections) = connections();

        connections
            .save("arena", &Target::Rcon(zmq(28960)))
            .expect("saved");

        for kind in [Kind::Recordings, Kind::Stats] {
            assert_eq!(connections.saved(Origin::Own, kind), Vec::<String>::new());
        }
    }

    #[test]
    fn the_server_files_of_the_zmq_tools_are_read() {
        let (directory, connections) = connections();
        fs::create_dir(directory.path().join("zmq")).expect("created");
        fs::write(
            directory.path().join("zmq/duel.toml"),
            "[rcon]\nhost = \"192.0.2.1:28960\"\npassword = \"secret\"\n[stats]\nport = 27960\n",
        )
        .expect("written");

        let rcon = connections.load(Origin::ZmqTools, "duel", Kind::Rcon);

        assert_eq!(connections.saved(Origin::ZmqTools, Kind::Rcon), ["duel"]);
        assert_eq!(rcon.expect("read"), Target::Rcon(zmq(28960)));
    }

    fn maps_offered(files: &CompletionFiles) -> Vec<String> {
        let sources: Vec<SessionFiles> = files.sources().cloned().collect();
        Knowledge::load(&sources)
            .complete("map zz", [].into_iter())
            .suggestions
            .into_iter()
            .map(|suggestion| suggestion.value)
            .collect()
    }

    fn fetched(map: &str) -> Fetched {
        let mut fetched = Fetched::default();
        fetched.maps.push(map.into());
        fetched
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn completions_come_from_both_configurations_and_stay_in_the_own_one() {
        let directory = tempfile::tempdir().expect("a directory");
        let tools = directory.path().join("ql_zmq");
        let connections = Connections {
            servers: Some(directory.path().join("ql_deck/servers")),
            zmq_servers: Some(tools.join("servers")),
            ssh_config: None,
            registry: None,
            home: None,
        };
        fs::create_dir_all(tools.join("servers")).expect("created");
        let server_file = tools.join("servers/duel.toml");
        fs::write(
            &server_file,
            "[rcon]\nhost = \"192.0.2.1:28960\"\nfetch_completions = true\n",
        )
        .expect("written");
        let host = zmq(28960).host;
        SessionFiles::new(host, Some("duel".into()), Some(tools))
            .save_completions(&fetched("zzshared"))
            .expect("saved");
        let before = fs::read_to_string(&server_file).expect("read");

        let files = connections.completion_files("duel", &zmq(28960));
        let kept = files
            .keep
            .save_completions(&fetched("zzown"))
            .expect("saved");

        assert!(files.fetch);
        assert_eq!(maps_offered(&files), ["zzshared", "zzown"]);
        assert!(kept.starts_with(directory.path().join("ql_deck/completions")));
        assert_eq!(fs::read_to_string(&server_file).expect("read"), before);
        assert!(!fs::read_to_string(kept).expect("read").contains("secret"));
    }

    #[test]
    fn the_history_is_the_file_of_ql_rcon_in_the_home_directory() {
        let home = PathBuf::from("/home/someone");
        let with_home = Connections {
            home: Some(home.clone()),
            ..Connections::default()
        };

        let files = with_home.completion_files("duel", &zmq(28960));

        assert_eq!(
            files.history,
            Some(home.join(".ql_zmq_rcon-192_0_2_1_28960.history"))
        );
        assert_eq!(
            Connections::default()
                .completion_files("duel", &zmq(28960))
                .history,
            None
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn a_server_file_of_another_host_does_not_count() {
        let directory = tempfile::tempdir().expect("a directory");
        let tools = directory.path().join("ql_zmq");
        let connections = Connections {
            zmq_servers: Some(tools.join("servers")),
            ..Connections::default()
        };
        fs::create_dir_all(tools.join("servers")).expect("created");
        fs::write(
            tools.join("servers/duel.toml"),
            "[rcon]\nhost = \"192.0.2.1:28960\"\nfetch_completions = true\n\
",
        )
        .expect("written");
        SessionFiles::new(zmq(28960).host, Some("duel".into()), Some(tools))
            .save_completions(&fetched("zzshared"))
            .expect("saved");

        let files = connections.completion_files("duel", &zmq(28961));

        assert!(!files.fetch);
        assert_eq!(maps_offered(&files), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn only_the_owner_can_read_a_saved_server() {
        use std::os::unix::fs::PermissionsExt;

        let (directory, connections) = connections();
        connections.save("arena", &ssh()).expect("saved");

        let metadata = fs::metadata(directory.path().join("servers/arena.toml")).expect("there");

        assert_eq!(metadata.permissions().mode() & 0o077, 0);
    }

    #[test]
    fn a_password_is_not_printed_for_debugging() {
        assert!(!format!("{:?}", zmq(28960)).contains("secret"));
    }

    #[test]
    fn a_deleted_server_is_gone_and_the_others_stay() {
        let (_directory, connections) = connections();
        for name in ["arena", "duel"] {
            connections.save(name, &ssh()).expect("saved");
        }

        connections.delete("arena").expect("deleted");

        assert_eq!(connections.saved(Origin::Own, Kind::Recordings), ["duel"]);
        assert!(connections.delete("arena").is_err());
    }

    #[test]
    fn saving_keeps_comments_of_the_other_tables() {
        let (directory, connections) = connections();
        connections.save("arena", &ssh()).expect("saved");
        let path = directory.path().join("servers/arena.toml");
        let mut content = fs::read_to_string(&path).expect("read");
        content.push_str("\n[rcon]\nhost = \"tcp://192.0.2.1:28960\" # note\n");
        fs::write(&path, content).expect("written");

        connections.save("arena", &ssh()).expect("saved again");

        let content = fs::read_to_string(path).expect("read");
        assert!(
            content.contains("tcp://192.0.2.1:28960\" # note"),
            "{content}"
        );
    }

    #[rstest]
    #[case::empty("")]
    #[case::outside("../arena")]
    #[case::hidden(".arena")]
    #[case::padded("arena ")]
    fn unusable_names_are_refused(#[case] name: &str) {
        let (_directory, connections) = connections();

        assert!(connections.save(name, &ssh()).is_err());
    }

    #[test]
    fn an_impossible_port_is_an_error() {
        let (directory, connections) = connections();
        fs::create_dir(directory.path().join("servers")).expect("created");
        fs::write(
            directory.path().join("servers/arena.toml"),
            "[ssh]\nport = 70000\n",
        )
        .expect("written");

        assert!(
            connections
                .load(Origin::Own, "arena", Kind::Recordings)
                .is_err()
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn hosts_are_taken_from_the_configuration_and_its_includes() {
        let (directory, connections) = connections();
        fs::create_dir(directory.path().join("more")).expect("created");
        fs::write(
            directory.path().join("config"),
            "# Host commented\nInclude more/*\nHost arena \"duel\" *.example.invalid !not # trailing\n  \
             HostName 192.0.2.1\n  User quake\nhost=ffa arena\nHost *\n",
        )
        .expect("written");
        fs::write(directory.path().join("more/a"), "Host included\n").expect("written");

        assert_eq!(
            connections.ssh_hosts(),
            ["included", "arena", "duel", "ffa"]
        );
    }

    #[test]
    fn without_files_there_are_no_connections() {
        let (_directory, connections) = connections();

        assert_eq!(
            connections.saved(Origin::Own, Kind::Rcon),
            Vec::<String>::new()
        );
        assert_eq!(connections.ssh_hosts(), Vec::<String>::new());
    }
}
