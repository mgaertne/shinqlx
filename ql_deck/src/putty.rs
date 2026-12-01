//! The saved sessions of PuTTY, which Windows keeps in its registry.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use std::{path::Path, process::Command};

use super::ssh::{run, without_console};

const SESSIONS: &str = r"HKCU\Software\SimonTatham\PuTTY\Sessions";
const BELOW: &str = r"\PuTTY\Sessions\";
const DEFAULTS: &str = "Default Settings";

/// The sessions that `registry`, the program `reg` of Windows, tells of; none if it cannot be asked.
pub(crate) fn saved_sessions(registry: &Path) -> Vec<String> {
    let mut command = Command::new(registry);
    command.args(["query", SESSIONS, "/s"]);
    without_console(&mut command);
    let mut listing = Vec::new();
    match run(command, &mut listing) {
        Ok(()) => sessions(&String::from_utf8_lossy(&listing)),
        Err(_) => Vec::new(),
    }
}

/// The names of the sessions in a listing of `reg query` that reach a host over SSH.
fn sessions(listing: &str) -> Vec<String> {
    let mut found: Vec<(String, bool, bool)> = Vec::new();
    for line in listing.lines() {
        if line.starts_with("HKEY_") {
            let name = line
                .split_once(BELOW)
                .map(|(_, key)| key.trim_end())
                .filter(|key| !key.contains('\\'))
                .map(decoded)
                .unwrap_or_default();
            found.push((name, false, true));
            continue;
        }
        let Some((_, host, ssh)) = found.last_mut() else {
            continue;
        };
        let mut words = line.split_whitespace();
        match (words.next(), words.next(), words.next()) {
            (Some("HostName"), Some("REG_SZ"), data) => *host = data.is_some(),
            (Some("Protocol"), Some("REG_SZ"), data) => *ssh = data == Some("ssh"),
            _ => {}
        }
    }
    let mut names: Vec<String> = found
        .into_iter()
        .filter(|(name, host, ssh)| !name.is_empty() && name != DEFAULTS && *host && *ssh)
        .map(|(name, _, _)| name)
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// A session name as PuTTY shows it; in the registry some bytes are written as `%` and two digits.
fn decoded(key: &str) -> String {
    let mut parts = key.split('%');
    let mut name = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let byte = part
            .get(..2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match byte {
            // Bytes above ASCII are those of the code page of Windows, which agrees on the letters.
            Some(byte) => {
                name.push(char::from(byte));
                name.push_str(&part[2..]);
            }
            None => {
                name.push('%');
                name.push_str(part);
            }
        }
    }
    name
}

#[cfg(test)]
pub(crate) mod putty_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    /// What `reg query` prints for sessions made up for the tests.
    pub(crate) const LISTING: &str = "\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\r
\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\\Default%20Settings\r
    HostName    REG_SZ    \r
    Protocol    REG_SZ    ssh\r
\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\\crimson%20arena\r
    Present    REG_DWORD    0x1\r
    HostName    REG_SZ    quake@192.0.2.1\r
    PortNumber    REG_DWORD    0x16\r
    Protocol    REG_SZ    ssh\r
\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\\Blue-base\r
    HostName    REG_SZ    base.invalid\r
\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\\serial%20line\r
    HostName    REG_SZ    port.invalid\r
    Protocol    REG_SZ    serial\r
\r
HKEY_CURRENT_USER\\Software\\SimonTatham\\PuTTY\\Sessions\\no%20host\r
    HostName    REG_SZ    \r
    Protocol    REG_SZ    ssh\r
";

    #[test]
    fn sessions_with_a_host_over_ssh_are_offered() {
        assert_eq!(sessions(LISTING), ["Blue-base", "crimson arena"]);
    }

    #[rstest]
    #[case::plain("arena", "arena")]
    #[case::space("my%20arena", "my arena")]
    #[case::percent("100%25", "100%")]
    #[case::umlaut("m%FCnchen", "münchen")]
    #[case::no_digits("50%", "50%")]
    #[case::no_number("a%zzb", "a%zzb")]
    fn names_are_decoded(#[case] key: &str, #[case] name: &str) {
        assert_eq!(decoded(key), name);
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_registry_that_cannot_be_asked_has_no_sessions() {
        assert!(saved_sessions(Path::new("/no/such/program")).is_empty());
    }
}
