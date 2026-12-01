//! Looks for an `ffmpeg` that can write the videos, and tells how to get one.

use alloc::{format, string::String, vec::Vec};
use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use ql_zmq::servers::{read_document, write_private};
use toml_edit::value;

use crate::ssh::without_console;

const CHOSEN: &str = "ffmpeg";
const ENCODERS: [&str; 2] = ["libx264", "aac"];

/// What a search has brought up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Finding {
    /// A program that can write the videos.
    Fit(PathBuf),
    /// Only programs that lack an encoder, of which this is the first.
    Unfit(PathBuf),
    Missing,
}

/// How to install the program on one system.
pub(crate) struct Instructions {
    pub(crate) text: &'static str,
    /// Commands for a terminal, one of which does it.
    pub(crate) commands: &'static [&'static str],
}

/// The instructions for a system as `std::env::consts::OS` names it.
pub(crate) fn instructions(system: &str) -> Instructions {
    match system {
        "windows" => Instructions {
            text: "Install it with this command in a terminal and press \"Check again\". If it is \
                   still not found, restart QL Deck. Or download it from https://ffmpeg.org and \
                   choose ffmpeg.exe here.",
            commands: &["winget install --id Gyan.FFmpeg"],
        },
        "macos" => Instructions {
            text: "Install it with Homebrew (https://brew.sh) with this command in a terminal and \
                   press \"Check again\". Or download it from https://ffmpeg.org and choose the \
                   program here.",
            commands: &["brew install ffmpeg"],
        },
        _ => Instructions {
            text: "Install the package of your distribution and press \"Check again\". On Fedora \
                   the encoder libx264 comes with the ffmpeg of RPM Fusion.",
            commands: &["sudo apt install ffmpeg", "sudo pacman -S ffmpeg"],
        },
    }
}

/// Places beside `PATH` where installers put the program, which `PATH` may not name yet.
fn usual_places() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        // A program started from the Finder does not get the `PATH` of the shell.
        ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
            .map(|folder| Path::new(folder).join("ffmpeg"))
            .into()
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(|data| PathBuf::from(data).join(r"Microsoft\WinGet\Links\ffmpeg.exe"))
            .into_iter()
            .collect()
    } else {
        Vec::new()
    }
}

/// Whether the list of `ffmpeg -encoders` names all that is needed.
fn names_the_encoders(list: &str) -> bool {
    ENCODERS.iter().all(|&encoder| {
        list.lines()
            .any(|line| line.split_whitespace().nth(1) == Some(encoder))
    })
}

fn probe(program: &Path) -> Finding {
    let mut command = Command::new(program);
    command
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null());
    without_console(&mut command);
    match command.output() {
        Ok(output)
            if output.status.success()
                && names_the_encoders(&String::from_utf8_lossy(&output.stdout)) =>
        {
            Finding::Fit(program.into())
        }
        Ok(_) => Finding::Unfit(program.into()),
        Err(_) => Finding::Missing,
    }
}

/// The first fit program, else the first unfit one.
fn best(findings: impl Iterator<Item = Finding>) -> Finding {
    let mut unfit = Finding::Missing;
    for finding in findings {
        match finding {
            Finding::Fit(_) => return finding,
            Finding::Unfit(_) if unfit == Finding::Missing => unfit = finding,
            Finding::Unfit(_) | Finding::Missing => {}
        }
    }
    unfit
}

/// Where to look for the program.
#[derive(Debug, Clone, Default)]
pub(crate) struct Finder {
    /// The settings file of QL Deck, which remembers a chosen program.
    pub(crate) settings: Option<PathBuf>,
}

impl Finder {
    fn chosen(&self) -> Option<PathBuf> {
        let document = read_document(self.settings.as_deref()?).ok()?;
        document.get(CHOSEN)?.as_str().map(PathBuf::from)
    }

    /// Remembers a program the user has chosen.
    pub(crate) fn choose(&self, program: &Path) -> io::Result<()> {
        let settings = self.settings.as_deref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "there is no configuration directory",
            )
        })?;
        let mut document = read_document(settings)?;
        let program = program
            .to_str()
            .ok_or_else(|| io::Error::other(format!("{} is no text", program.display())))?;
        document[CHOSEN] = value(program);
        write_private(settings, &document.to_string())
    }

    /// The chosen program, then that of `PATH`, then those of the usual places.
    fn candidates(&self) -> impl Iterator<Item = PathBuf> {
        self.chosen()
            .into_iter()
            .chain([PathBuf::from("ffmpeg")])
            .chain(usual_places())
    }

    /// Runs the candidates until one is fit, which takes a moment.
    pub(crate) fn search(&self) -> Finding {
        best(self.candidates().map(|program| probe(&program)))
    }
}

#[cfg(test)]
mod finder_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use tempfile::tempdir;

    use super::*;

    #[rstest]
    #[case::both(" V....D libx264  H.264\n A....D aac  AAC\n", true)]
    #[case::no_video(" V....D libx264rgb  H.264\n A....D aac  AAC\n", false)]
    #[case::no_sound(" V....D libx264  H.264 and aac\n", false)]
    fn both_encoders_are_needed(#[case] list: &str, #[case] expected: bool) {
        assert_eq!(names_the_encoders(list), expected);
    }

    #[test]
    fn a_fit_program_wins_over_an_earlier_unfit_one() {
        let (fit, unfit) = (Finding::Fit("good".into()), Finding::Unfit("first".into()));
        let later = Finding::Unfit("second".into());

        assert_eq!(
            best([Finding::Missing, unfit.clone(), fit.clone()].into_iter()),
            fit
        );
        assert_eq!(best([unfit.clone(), later].into_iter()), unfit);
        assert_eq!(best([Finding::Missing].into_iter()), Finding::Missing);
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn the_chosen_program_is_remembered_and_tried_first() {
        let config = tempdir().expect("a directory");
        let finder = Finder {
            settings: Some(config.path().join("settings.toml")),
        };
        assert_eq!(finder.candidates().next(), Some("ffmpeg".into()));

        finder.choose(Path::new("/tools/ffmpeg")).expect("saved");

        assert_eq!(finder.candidates().next(), Some("/tools/ffmpeg".into()));
        assert_eq!(probe(Path::new("/tools/ffmpeg")), Finding::Missing);
    }

    #[rstest]
    #[case("windows", "winget")]
    #[case("macos", "brew")]
    #[case("linux", "sudo")]
    fn every_system_gets_its_own_command(#[case] system: &str, #[case] start: &str) {
        assert!(instructions(system).commands[0].starts_with(start));
    }
}
