//! The files of a console session: what the user wrote down and what a server reported.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use directories::UserDirs;

use crate::console::completion::{Knowledge, LearnedCvar};
use crate::console::fetch::Fetched;
use crate::console::learn::Learned;
use crate::console::profile::ServerFile;
use crate::console::sorted_unique;
use crate::servers::{config_dir, server_file_in};

/// What names the files of a session: the server it talks to, its server file, if it has one, and the config directory
/// that holds them.
#[derive(Debug, Clone, Default)]
pub struct SessionFiles {
    host: String,
    profile: Option<String>,
    config: Option<PathBuf>,
}

impl SessionFiles {
    /// The files of a session with the server at `host`. `profile` is the name of its server file below
    /// `config`; without one, what the server reports goes into text files named after the host.
    #[must_use]
    pub fn new(host: String, profile: Option<String>, config: Option<PathBuf>) -> Self {
        Self {
            host,
            profile,
            config,
        }
    }

    /// The files of a session that uses the config directory of the ZMQ tools.
    #[must_use]
    pub fn of_zmq_tools(host: String, profile: Option<String>) -> Self {
        Self::new(host, profile, config_dir())
    }

    /// The host as part of a file name, none for another transport than TCP.
    #[must_use]
    pub fn host_slug(&self) -> Option<String> {
        self.host
            .strip_prefix("tcp://")
            .map(|hostname| hostname.replace(".", "_").replace(":", "_"))
    }

    /// The file in the home directory that keeps the commands typed to the server, one per line. `ql_rcon` and QL
    /// Deck share it, so each finds what the other sent.
    #[must_use]
    pub fn history_file(&self) -> Option<PathBuf> {
        UserDirs::new().map(|user_dirs| self.history_file_in(user_dirs.home_dir()))
    }

    /// The history file of the server for a home directory other than the one of the current user.
    #[must_use]
    pub fn history_file_in(&self, home: &Path) -> PathBuf {
        match self.host_slug() {
            None => home.join(".ql_zmq_rcon.history"),
            Some(slug) => home.join(format!(".ql_zmq_rcon-{slug}.history")),
        }
    }
}

/// Names from a user file: one per line, empty lines and lines starting with `#` are skipped.
fn parse_user_names(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// The server file of the session, if it was started with one.
fn profile_file(session: &SessionFiles) -> Option<ServerFile> {
    let name = session.profile.as_deref()?;
    let dir = session.config.as_deref()?;
    server_file_in(dir, name).map(ServerFile::new)
}

/// The file that `--fetch-completions` keeps for the connected server: `completions-<host>.txt` for the names and
/// `completions-maps-<host>.txt` for the maps.
fn fetched_file(session: &SessionFiles, kind: &str) -> Option<PathBuf> {
    let slug = session.host_slug()?;
    let dir = session.config.as_deref()?;
    Some(dir.join(format!("{kind}-{slug}.txt")))
}

fn write_lines(file: &Path, lines: &[String]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, lines.join("\n") + "\n")
}

/// A list the user typed covers only one kind of names, so it is added to what the file already holds.
fn merged(file: &Path, found: &[String]) -> Vec<String> {
    let mut names = load_lines(&[file.to_path_buf()]);
    names.extend_from_slice(found);
    sorted_unique(names)
}

/// Keeps what the server reported for the next completion and returns the file with the names.
pub(crate) fn save_completions(session: &SessionFiles, fetched: &Fetched) -> io::Result<PathBuf> {
    if let Some(file) = profile_file(session) {
        file.merge_fetched(fetched)?;
        return Ok(file.path().to_path_buf());
    }

    let missing = || {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no config directory or no tcp host",
        )
    };
    let names_file = fetched_file(session, "completions").ok_or_else(missing)?;
    let maps_file = fetched_file(session, "completions-maps").ok_or_else(missing)?;
    let plugins_file = fetched_file(session, "completions-plugins").ok_or_else(missing)?;
    save_lists(&names_file, &maps_file, &plugins_file, fetched)?;

    Ok(names_file)
}

fn save_lists(
    names_file: &Path,
    maps_file: &Path,
    plugins_file: &Path,
    fetched: &Fetched,
) -> io::Result<()> {
    write_lines(names_file, &merged(names_file, &fetched.names))?;
    write_lines(maps_file, &merged(maps_file, &fetched.maps))?;
    if !fetched.plugin_commands.is_empty() {
        write_lines(
            plugins_file,
            &merged(plugins_file, &fetched.plugin_commands),
        )?;
    }
    Ok(())
}

/// `<stem>.txt` for all servers, `<stem>-<host>.txt` and the fetched `<fetched>-<host>.txt` for the connected one, all
/// in the config directory.
fn list_files(session: &SessionFiles, stem: &str, fetched: &str) -> Vec<PathBuf> {
    let Some(dir) = session.config.as_deref() else {
        return Vec::new();
    };

    [Some(format!("{stem}.txt"))]
        .into_iter()
        .chain([session.host_slug().map(|slug| format!("{stem}-{slug}.txt"))])
        .flatten()
        .map(|file_name| dir.join(file_name))
        .chain(fetched_file(session, fetched))
        .collect()
}

fn user_names_files(session: &SessionFiles) -> Vec<PathBuf> {
    list_files(session, "commands", "completions")
}

fn load_lines(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .flat_map(|text| {
            parse_user_names(&text)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// One line per usage (`usage<TAB>command<TAB>text`) or cvar (`cvar<TAB>name<TAB>default<TAB>minimum<TAB>maximum`).
fn learned_line(learned: &Learned) -> (String, String) {
    match learned {
        Learned::Usage { command, text } => (
            format!("usage\t{command}\t"),
            format!("usage\t{command}\t{text}"),
        ),
        Learned::Factories(factories) => (
            "factories\t".to_string(),
            format!("factories\t{}", factories.join("\t")),
        ),
        Learned::Latched(name) | Learned::ReadOnly(name) => {
            let kind = if matches!(learned, Learned::Latched(_)) {
                "latched"
            } else {
                "readonly"
            };
            let name = name.to_lowercase();
            (format!("{kind}\t{name}\t"), format!("{kind}\t{name}"))
        }
        Learned::Cvar {
            name,
            default,
            minimum,
            maximum,
        } => {
            let name = name.to_lowercase();
            (
                format!("cvar\t{name}\t"),
                format!("cvar\t{name}\t{default}\t{minimum}\t{maximum}"),
            )
        }
    }
}

/// Keeps what the server reported in `learned-<host>.txt`; a newer report replaces the older one of the same entry.
pub(crate) fn remember(session: &SessionFiles, learned: &Learned) -> io::Result<()> {
    if let Some(file) = profile_file(session) {
        return file.remember(learned);
    }

    match fetched_file(session, "learned") {
        Some(file) => remember_in(&file, learned),
        None => Ok(()),
    }
}

fn remember_in(file: &Path, learned: &Learned) -> io::Result<()> {
    let (key, line) = learned_line(learned);
    let existing = std::fs::read_to_string(file).unwrap_or_default();
    if existing.lines().any(|known| known == line) {
        return Ok(());
    }

    let mut lines: Vec<String> = existing
        .lines()
        .filter(|known| !known.starts_with(&key))
        .map(str::to_string)
        .collect();
    lines.push(line);
    write_lines(file, &lines)
}

fn load_learned(session: &SessionFiles, user: &mut Knowledge) {
    let text = fetched_file(session, "learned")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .unwrap_or_default();
    apply_learned(&text, user);
}

fn apply_learned(text: &str, user: &mut Knowledge) {
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["factories", factories @ ..] => {
                user.factories = factories.iter().map(|name| name.to_string()).collect();
            }
            ["latched", name] => {
                user.latched.insert(name.to_string());
            }
            ["readonly", name] => {
                user.read_only.insert(name.to_string());
            }
            ["usage", command, text] => {
                user.usages.insert(command.to_string(), text.to_string());
            }
            ["cvar", name, default, minimum, maximum] => {
                user.cvars.insert(
                    name.to_string(),
                    LearnedCvar {
                        default: default.to_string(),
                        minimum: minimum.to_string(),
                        maximum: maximum.to_string(),
                    },
                );
            }
            _ => (),
        }
    }
}

fn load_profile(file: &ServerFile, user: &mut Knowledge) {
    user.names.extend(file.names());
    user.maps.extend(file.maps());
    user.plugin_commands.extend(file.plugin_commands());
    user.factories = file.factories();
    user.latched.extend(file.latched());
    user.read_only.extend(file.read_only());
    user.usages.extend(file.usages());
    user.cvar_flags.extend(file.cvar_flags());
    user.cvars.extend(file.cvars());
}

/// Lines `cvar<TAB>value<TAB>meaning` of `values.txt` and `values-<host>.txt`.
pub(super) fn parse_labels(lines: &[String]) -> HashMap<String, Vec<(String, String)>> {
    let mut labels: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for line in lines {
        if let Some((cvar, value, label)) = line.split_once('\t').and_then(|(cvar, rest)| {
            rest.split_once('\t')
                .map(|(value, label)| (cvar, value, label))
        }) {
            labels
                .entry(cvar.trim().to_lowercase())
                .or_default()
                .push((value.trim().to_string(), label.trim().to_string()));
        }
    }
    labels
}

fn load_user_lists(session: &SessionFiles) -> Knowledge {
    let mut user = Knowledge {
        names: load_lines(&user_names_files(session)),
        maps: load_lines(&list_files(session, "maps", "completions-maps")),
        plugin_commands: load_lines(&list_files(
            session,
            "plugin-commands",
            "completions-plugins",
        )),
        labels: parse_labels(&load_lines(&list_files(
            session,
            "values",
            "completions-values",
        ))),
        ..Knowledge::default()
    };
    load_learned(session, &mut user);
    if let Some(file) = profile_file(session) {
        load_profile(&file, &mut user);
    }
    let queried: Vec<String> = user.cvars.keys().cloned().collect();
    user.names.extend(queried);
    user
}

impl Knowledge {
    /// Reads what the files of the sessions hold.
    pub fn load(sessions: &[SessionFiles]) -> Self {
        sessions
            .iter()
            .map(load_user_lists)
            .fold(Self::default(), Self::and)
    }

    fn and(mut self, other: Self) -> Self {
        self.names.extend(other.names);
        self.maps.extend(other.maps);
        self.plugin_commands.extend(other.plugin_commands);
        self.usages.extend(other.usages);
        if !other.factories.is_empty() {
            self.factories = other.factories;
        }
        self.labels.extend(other.labels);
        self.cvars.extend(other.cvars);
        self.latched.extend(other.latched);
        self.read_only.extend(other.read_only);
        self.cvar_flags.extend(other.cvar_flags);
        self
    }
}

#[cfg(test)]
mod session_files_tests {
    use std::path::{Path, PathBuf};
    use std::{fs, io};

    use super::*;
    use crate::console::completion::Suggestion;

    fn temp_dir(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ql_console_session_{test}_{}", std::process::id()))
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn user_files_skip_comments_and_empty_lines() {
        let names =
            parse_user_names("# my server\n\n  !mycmd \nqlx_a\n  # indented\n").collect::<Vec<_>>();

        assert_eq!(names, ["!mycmd", "qlx_a"]);
    }

    #[test]
    fn knowledge_of_several_places_is_put_together() {
        let first = temp_dir("merge_first");
        let second = temp_dir("merge_second");
        for (dir, name) in [(&first, "railgun"), (&second, "quad")] {
            write_lines(&dir.join("commands.txt"), &strings(&[name]))
                .expect("could not write the file");
        }

        let knowledge = Knowledge::load(&[session_in(&first, None), session_in(&second, None)]);

        assert_eq!(knowledge.names, ["railgun", "quad"]);
        let _ = fs::remove_dir_all(first);
        let _ = fs::remove_dir_all(second);
    }

    #[test]
    fn learned_lines_name_their_entry_and_carry_the_values() {
        let pair = |key: &str, line: &str| (key.to_string(), line.to_string());

        assert_eq!(
            learned_line(&Learned::Usage {
                command: "map".to_string(),
                text: "map <name>".to_string()
            }),
            pair("usage\tmap\t", "usage\tmap\tmap <name>")
        );
        assert_eq!(
            learned_line(&Learned::Factories(strings(&["ca", "ffa"]))),
            pair("factories\t", "factories\tca\tffa")
        );
        assert_eq!(
            learned_line(&Learned::Latched("G_Gametype".to_string())),
            pair("latched\tg_gametype\t", "latched\tg_gametype")
        );
        assert_eq!(
            learned_line(&Learned::ReadOnly("Sv_Fps".to_string())),
            pair("readonly\tsv_fps\t", "readonly\tsv_fps")
        );
        assert_eq!(
            learned_line(&Learned::Cvar {
                name: "G_Gravity".to_string(),
                default: "800".to_string(),
                minimum: "0".to_string(),
                maximum: "1000".to_string()
            }),
            pair("cvar\tg_gravity\t", "cvar\tg_gravity\t800\t0\t1000")
        );
    }

    #[test]
    fn writing_lines_creates_the_directory_and_ends_the_file_with_a_newline() {
        let dir = temp_dir("write");
        let file = dir.join("nested").join("names.txt");

        write_lines(&file, &strings(&["a", "b"])).expect("could not write the file");

        assert_eq!(
            fs::read_to_string(&file).expect("could not read the file"),
            "a\nb\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn merged_names_are_sorted_and_not_repeated_regardless_of_the_case() {
        let dir = temp_dir("merged");
        let file = dir.join("names.txt");
        write_lines(&file, &strings(&["Zebra", "apple"])).expect("could not write the file");

        let names = merged(&file, &strings(&["APPLE", "mango"]));

        let lowercase: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
        assert_eq!(lowercase, ["apple", "mango", "zebra"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_list_file_adds_nothing_when_merged() {
        let file = temp_dir("merged_missing").join("missing.txt");

        assert_eq!(merged(&file, &strings(&["b", "a"])), ["a", "b"]);
    }

    #[test]
    fn saved_lists_are_merged_into_the_names_and_the_maps_file() {
        let dir = temp_dir("lists");
        let names_file = dir.join("completions-host.txt");
        let maps_file = dir.join("completions-maps-host.txt");
        write_lines(&names_file, &strings(&["railgun"])).expect("could not write the file");
        let fetched = fetched(&["quad"], &["campgrounds"]);

        save_lists(
            &names_file,
            &maps_file,
            &dir.join("completions-plugins-host.txt"),
            &fetched,
        )
        .expect("could not save the lists");

        assert_eq!(
            fs::read_to_string(&names_file).expect("could not read the names"),
            "quad\nrailgun\n"
        );
        assert_eq!(
            fs::read_to_string(&maps_file).expect("could not read the maps"),
            "campgrounds\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_newer_report_replaces_the_older_one_of_the_same_entry() {
        let dir = temp_dir("remember");
        let file = dir.join("learned.txt");
        let usage = |text: &str| Learned::Usage {
            command: "map".to_string(),
            text: text.to_string(),
        };

        remember_in(&file, &usage("map <old>")).expect("could not remember the usage");
        remember_in(&file, &Learned::Latched("G_Gametype".to_string()))
            .expect("could not remember the cvar");
        remember_in(&file, &usage("map <name>")).expect("could not remember the usage");

        assert_eq!(
            fs::read_to_string(&file).expect("could not read the file"),
            "latched\tg_gametype\nusage\tmap\tmap <name>\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_same_report_is_not_written_twice() {
        let dir = temp_dir("remember_twice");
        let file = dir.join("learned.txt");
        let learned = Learned::ReadOnly("sv_fps".to_string());

        remember_in(&file, &learned).expect("could not remember the cvar");
        remember_in(&file, &learned).expect("could not remember the cvar");

        assert_eq!(
            fs::read_to_string(&file).expect("could not read the file"),
            "readonly\tsv_fps\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn learned_lines_fill_the_lists_of_the_user() {
        let mut user = Knowledge::default();

        apply_learned(
            "factories\tca\tffa\nlatched\tg_gametype\nreadonly\tsv_fps\nusage\tmap\tmap <name>\n\
             cvar\tg_gravity\t800\t0\t1000\nunknown\tentry\n\nusage\tbroken\n",
            &mut user,
        );

        assert_eq!(user.factories, ["ca", "ffa"]);
        assert!(user.latched.contains("g_gametype"));
        assert!(user.read_only.contains("sv_fps"));
        assert_eq!(user.usages.len(), 1);
        assert_eq!(
            user.usages.get("map").map(String::as_str),
            Some("map <name>")
        );
        let cvar = user.cvars.get("g_gravity").expect("the cvar was learned");
        assert_eq!(
            (
                cvar.default.as_str(),
                cvar.minimum.as_str(),
                cvar.maximum.as_str()
            ),
            ("800", "0", "1000")
        );
    }

    #[test]
    fn the_server_file_fills_the_lists_of_the_user() {
        let dir = temp_dir("profile");
        let file = ServerFile::new(dir.join("crimson-arena.toml"));
        file.merge_fetched(&Fetched {
            names: strings(&["quad"]),
            maps: strings(&["campgrounds"]),
            plugin_commands: Vec::new(),
            flags: vec![("g_gravity".to_string(), "A".to_string())],
        })
        .expect("could not save the fetched lists");
        for learned in [
            Learned::Factories(strings(&["ca"])),
            Learned::Latched("g_gametype".to_string()),
            Learned::ReadOnly("sv_fps".to_string()),
            Learned::Usage {
                command: "map".to_string(),
                text: "map <name>".to_string(),
            },
            Learned::Cvar {
                name: "g_gravity".to_string(),
                default: "800".to_string(),
                minimum: "0".to_string(),
                maximum: "1000".to_string(),
            },
        ] {
            file.remember(&learned)
                .expect("could not save the learned entry");
        }
        let mut user = Knowledge::default();

        load_profile(&file, &mut user);

        assert_eq!(user.names, ["quad"]);
        assert_eq!(user.maps, ["campgrounds"]);
        assert_eq!(user.factories, ["ca"]);
        assert!(user.latched.contains("g_gametype"));
        assert!(user.read_only.contains("sv_fps"));
        assert_eq!(
            user.usages.get("map").map(String::as_str),
            Some("map <name>")
        );
        assert_eq!(
            user.cvar_flags.get("g_gravity").map(String::as_str),
            Some("A")
        );
        assert!(user.cvars.contains_key("g_gravity"));
        let _ = fs::remove_dir_all(dir);
    }

    fn session_in(dir: &Path, profile: Option<&str>) -> SessionFiles {
        SessionFiles {
            host: "tcp://192.0.2.1:27961".to_string(),
            profile: profile.map(str::to_string),
            config: Some(dir.to_path_buf()),
        }
    }

    fn fetched(names: &[&str], maps: &[&str]) -> Fetched {
        Fetched {
            names: strings(names),
            maps: strings(maps),
            plugin_commands: Vec::new(),
            flags: Vec::new(),
        }
    }

    #[test]
    fn user_files_are_named_after_the_host() {
        let session = SessionFiles::of_zmq_tools("tcp://10.0.0.1:27961".to_string(), None);

        let files = user_names_files(&session);

        assert!(files.len() <= 3);
        assert!(files.iter().all(|file| file.ends_with("commands.txt")
            || file.ends_with("commands-10_0_0_1_27961.txt")
            || file.ends_with("completions-10_0_0_1_27961.txt")));
    }

    #[test]
    fn fetched_completions_are_saved_for_the_host_of_the_session() {
        let dir = temp_dir("session_save");

        let file = save_completions(
            &session_in(&dir, None),
            &fetched(&["quad"], &["campgrounds"]),
        )
        .expect("could not save the completions");

        assert_eq!(file, dir.join("completions-192_0_2_1_27961.txt"));
        assert_eq!(fs::read_to_string(&file).expect("no names file"), "quad\n");
        assert_eq!(
            fs::read_to_string(dir.join("completions-maps-192_0_2_1_27961.txt"))
                .expect("no maps file"),
            "campgrounds\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn completions_are_not_saved_without_a_tcp_host() {
        let dir = temp_dir("session_ipc");
        let session = SessionFiles {
            host: "ipc:///tmp/ql".to_string(),
            ..session_in(&dir, None)
        };

        let error = save_completions(&session, &fetched(&["quad"], &[]))
            .expect_err("there is no host to name the file");

        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn completions_of_a_session_with_a_server_file_go_into_that_file() {
        let dir = temp_dir("session_profile");
        let session = session_in(&dir, Some("crimson-arena"));

        let file = save_completions(&session, &fetched(&["quad"], &["campgrounds"]))
            .expect("could not save the completions");

        assert_eq!(file, dir.join("servers").join("crimson-arena.toml"));
        assert_eq!(ServerFile::new(file).names(), ["quad"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn what_the_server_reports_is_remembered_for_its_host() {
        let dir = temp_dir("session_remember");
        let session = session_in(&dir, None);

        remember(&session, &Learned::Latched("G_Gametype".to_string()))
            .expect("could not remember the cvar");

        assert_eq!(
            fs::read_to_string(dir.join("learned-192_0_2_1_27961.txt")).expect("no learned file"),
            "latched\tg_gametype\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn what_the_server_reports_is_remembered_in_the_server_file() {
        let dir = temp_dir("session_remember_profile");
        let session = session_in(&dir, Some("crimson-arena"));

        remember(&session, &Learned::ReadOnly("sv_fps".to_string()))
            .expect("could not remember the cvar");

        let file = ServerFile::new(dir.join("servers").join("crimson-arena.toml"));
        assert!(file.read_only().iter().any(|name| name == "sv_fps"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_is_remembered_without_a_config_directory() {
        let learned = Learned::Latched("g_gametype".to_string());

        assert!(remember(&SessionFiles::default(), &learned).is_ok());
        assert!(list_files(&SessionFiles::default(), "commands", "completions").is_empty());
    }

    #[test]
    fn the_lists_of_the_user_come_from_all_files_of_the_session() {
        let dir = temp_dir("session_load");
        let session = session_in(&dir, Some("crimson-arena"));
        for (file, text) in [
            ("commands.txt", "quad\n# not a name\n\n"),
            ("commands-192_0_2_1_27961.txt", "regeneration\n"),
            ("maps.txt", "campgrounds\n"),
            ("values.txt", "g_gametype\t4\tmy clan arena\n"),
            (
                "learned-192_0_2_1_27961.txt",
                "cvar\tg_gravity\t800\t0\t1000\nlatched\tg_gametype\n",
            ),
        ] {
            write_lines(&dir.join(file), &[text.trim_end().to_string()])
                .expect("could not write the file");
        }
        ServerFile::new(dir.join("servers").join("crimson-arena.toml"))
            .merge_fetched(&fetched(&["railgun"], &[]))
            .expect("could not save the server file");

        let user = load_user_lists(&session);

        assert!(
            ["quad", "regeneration", "railgun", "g_gravity"]
                .iter()
                .all(|name| user.names.iter().any(|known| known == name))
        );
        assert_eq!(user.maps, ["campgrounds"]);
        assert!(user.labels.contains_key("g_gametype"));
        assert!(user.latched.contains("g_gametype"));
        assert!(user.cvars.contains_key("g_gravity"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_command_without_matches_shows_the_usage_the_server_reported() {
        let dir = temp_dir("session_usage");
        write_lines(
            &dir.join("learned-192_0_2_1_27961.txt"),
            &strings(&["usage\tmycmd\tmycmd <text>"]),
        )
        .expect("could not write the file");
        let knowledge = Knowledge::load(&[session_in(&dir, None)]);

        let completion = knowledge.complete("mycmd zz", [].into_iter());

        assert_eq!(
            completion.suggestions,
            [Suggestion {
                value: "zz".to_string(),
                display: Some("mycmd <text>".to_string()),
                description: Some("reported by this server".to_string()),
            }]
        );
        let _ = fs::remove_dir_all(dir);
    }
}
