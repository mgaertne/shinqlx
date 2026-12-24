//! Running commands on a server.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use derive_more::Display;

use super::connections::{SshClient, SshTarget};

/// Why a command on a server gave no result.
#[derive(Debug, Display)]
pub enum RemoteError {
    /// The SSH client cannot be started.
    #[display("cannot start the SSH client: {_0}")]
    Start(io::Error),
    /// The connection or the command failed, with what was said about it.
    #[display("ssh: {_0}")]
    Failed(String),
    /// The result cannot be taken over.
    #[display("cannot take over the result: {_0}")]
    Output(io::Error),
}

impl core::error::Error for RemoteError {}

/// A server that runs commands of a POSIX shell.
pub trait Remote: Send + Sync {
    /// A short text that tells the user which server this is.
    fn label(&self) -> String;

    /// Runs a command and writes what it prints to `output`.
    fn run(&self, command: &str, output: &mut dyn Write) -> Result<(), RemoteError>;
}

impl Remote for Box<dyn Remote> {
    fn label(&self) -> String {
        self.as_ref().label()
    }

    fn run(&self, command: &str, output: &mut dyn Write) -> Result<(), RemoteError> {
        self.as_ref().run(command, output)
    }
}

/// The server of `target`, reached with the program it names.
pub fn remote(target: SshTarget) -> Box<dyn Remote> {
    match target.client {
        SshClient::OpenSsh => Box::new(OpenSsh::new(target)),
        SshClient::Plink => Box::new(Plink::new(target)),
    }
}

/// A short text that tells the user which server `target` is.
fn label_of(target: &SshTarget) -> String {
    let SshTarget {
        host, port, user, ..
    } = target;
    let user = user
        .as_ref()
        .map_or_else(String::new, |user| format!("{user}@"));
    let port = port.map_or_else(String::new, |port| format!(":{port}"));
    format!("{user}{host}{port}")
}

/// The command line client of PuTTY. It never asks for anything, so the host key must be known to PuTTY
/// and keys must be usable without input, such as with Pageant.
#[derive(Debug, Clone)]
pub struct Plink {
    target: SshTarget,
}

impl Plink {
    /// Connects to the host or saved session of `target` with every command.
    pub fn new(target: SshTarget) -> Self {
        Self { target }
    }

    fn command(&self, remote_command: &str) -> Command {
        let mut command = Command::new(plink_program());
        command.args(["-batch", "-T"]);
        if let Some(port) = self.target.port {
            command.arg("-P").arg(port.to_string());
        }
        if let Some(user) = &self.target.user {
            command.arg("-l").arg(user);
        }
        if let Some(identity) = &self.target.identity {
            command.arg("-i").arg(identity);
        }
        // `plink` knows no `--`; a host cannot start with `-`, and neither do the commands.
        command.arg(&self.target.host).arg(remote_command);
        without_console(&mut command);
        command
    }
}

/// `plink` where the installer of PuTTY puts it, else the one found in the `PATH`.
fn plink_program() -> PathBuf {
    std::env::var_os("ProgramFiles")
        .map(|programs| PathBuf::from(programs).join("PuTTY").join("plink.exe"))
        .filter(|program| cfg!(windows) && program.is_file())
        .unwrap_or_else(|| "plink".into())
}

impl Remote for Plink {
    fn label(&self) -> String {
        label_of(&self.target)
    }

    fn run(&self, command: &str, output: &mut dyn Write) -> Result<(), RemoteError> {
        run(self.command(command), output)
    }
}

/// A word of a shell command, taken literally.
pub fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The OpenSSH client of this machine. It never asks for anything, so keys must be usable without input.
#[derive(Debug, Clone)]
pub struct OpenSsh {
    target: SshTarget,
}

impl OpenSsh {
    /// Connects to the host of `target` with every command.
    pub fn new(target: SshTarget) -> Self {
        Self { target }
    }

    fn command(&self, remote_command: &str) -> Command {
        let mut command = Command::new("ssh");
        command.args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]);
        command.args(["-o", "ServerAliveInterval=15"]);
        if let Some(port) = self.target.port {
            command.arg("-p").arg(port.to_string());
        }
        if let Some(user) = &self.target.user {
            command.arg("-l").arg(user);
        }
        if let Some(identity) = &self.target.identity {
            command.arg("-i").arg(identity);
        }
        command.arg("--").arg(&self.target.host).arg(remote_command);
        without_console(&mut command);
        command
    }
}

#[cfg(windows)]
pub(crate) fn without_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn without_console(_command: &mut Command) {}

impl Remote for OpenSsh {
    fn label(&self) -> String {
        label_of(&self.target)
    }

    fn run(&self, command: &str, output: &mut dyn Write) -> Result<(), RemoteError> {
        run(self.command(command), output)
    }
}

/// Runs a program, passing on what it prints and keeping its complaints for the error.
pub(crate) fn run(mut command: Command, output: &mut dyn Write) -> Result<(), RemoteError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(RemoteError::Start)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (copied, complaints) = thread::scope(|scope| {
        let complaints = scope.spawn(|| {
            let mut complaints = Vec::new();
            if let Some(mut stderr) = stderr {
                // Whatever could be read is better than nothing for an error message.
                drop(stderr.read_to_end(&mut complaints));
            }
            String::from_utf8_lossy(&complaints).trim().to_string()
        });
        let copied = stdout.map_or(Ok(0), |mut stdout| io::copy(&mut stdout, output));
        if copied.is_err() {
            // It may have ended already.
            drop(child.kill());
        }
        (copied, complaints.join().unwrap_or_default())
    });
    let status = child.wait().map_err(RemoteError::Start)?;
    copied.map_err(RemoteError::Output)?;
    if status.success() {
        Ok(())
    } else if complaints.is_empty() {
        Err(RemoteError::Failed(status.to_string()))
    } else {
        Err(RemoteError::Failed(complaints))
    }
}

#[cfg(test)]
mod ssh_tests {
    use std::ffi::OsStr;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn arguments(target: SshTarget) -> Vec<String> {
        OpenSsh::new(target)
            .command("true")
            .get_args()
            .map(OsStr::to_string_lossy)
            .map(Into::into)
            .skip(7)
            .collect()
    }

    #[test]
    fn plink_gets_what_is_given_and_leaves_the_rest_to_the_session() {
        let session = SshTarget {
            client: SshClient::Plink,
            host: "crimson arena".into(),
            ..SshTarget::default()
        };
        let everything = SshTarget {
            user: Some("quake".into()),
            port: Some(2222),
            identity: Some("/keys/arena.ppk".into()),
            ..session.clone()
        };
        let arguments = |target| -> Vec<String> {
            Plink::new(target)
                .command("true")
                .get_args()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect()
        };

        assert_eq!(
            arguments(session.clone()),
            ["-batch", "-T", "crimson arena", "true"]
        );
        assert_eq!(
            arguments(everything.clone()),
            [
                "-batch",
                "-T",
                "-P",
                "2222",
                "-l",
                "quake",
                "-i",
                "/keys/arena.ppk",
                "crimson arena",
                "true"
            ]
        );
        assert_eq!(remote(everything).label(), "quake@crimson arena:2222");
        assert_eq!(remote(session).label(), "crimson arena");
    }

    #[rstest]
    #[case::alias(SshTarget { host: "arena".into(), ..SshTarget::default() }, &["--", "arena", "true"])]
    #[case::everything(
        SshTarget {
            host: "192.0.2.1".into(),
            user: Some("quake".into()),
            port: Some(2222),
            identity: Some("/keys/arena".into()),
            recordings: "demos".into(),
            ..SshTarget::default()
        },
        &["-p", "2222", "-l", "quake", "-i", "/keys/arena", "--", "192.0.2.1", "true"],
    )]
    fn the_configuration_decides_what_is_not_given(
        #[case] target: SshTarget,
        #[case] expected: &[&str],
    ) {
        assert_eq!(arguments(target), expected);
    }

    #[cfg(unix)]
    #[rstest]
    #[case("plain")]
    #[case("with 'quotes' and $(substitution); \\ *")]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn quoted_words_reach_the_shell_unchanged(#[case] word: &str) {
        let mut command = Command::new("sh");
        command.arg("-c").arg(format!("printf %s {}", quoted(word)));
        let mut output = Vec::new();

        run(command, &mut output).expect("run");

        assert_eq!(String::from_utf8_lossy(&output), word);
    }

    #[cfg(unix)]
    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_failing_command_reports_its_complaints() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("echo denied >&2; exit 255");

        let error = run(command, &mut io::sink()).expect_err("failed");

        assert_eq!(error.to_string(), "ssh: denied");
    }
}
