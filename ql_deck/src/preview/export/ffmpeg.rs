//! Encodes pictures and sound with the program `ffmpeg`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use super::ExportError;
use super::plan::Quality;
use crate::ssh;

fn arguments(quality: Quality, sound: Option<&Path>, target: &Path) -> Vec<OsString> {
    let size = format!("{}x{}", quality.size[0], quality.size[1]);
    let rate = format!("{}", quality.rate);
    let mut arguments: Vec<OsString> = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        &size,
        "-framerate",
        &rate,
        "-i",
        "pipe:0",
    ]
    .map(OsString::from)
    .into();
    if let Some(sound) = sound {
        arguments.extend([OsString::from("-i"), sound.into()]);
        arguments.extend(["-c:a", "aac", "-b:a", "192k"].map(OsString::from));
    }
    arguments.extend(
        [
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ]
        .map(OsString::from),
    );
    arguments.push(target.into());
    arguments
}

/// A running `ffmpeg` that takes one picture after the other. Dropping it ends the program.
pub(super) struct Encoder {
    process: Child,
    pictures: Option<ChildStdin>,
    /// What the program complains about.
    complaints: File,
}

impl Encoder {
    pub(super) fn start(
        program: &Path,
        quality: Quality,
        sound: Option<&Path>,
        target: &Path,
    ) -> Result<Self, ExportError> {
        let complaints = tempfile::tempfile().map_err(ExportError::Io)?;
        let mut command = Command::new(program);
        command
            .args(arguments(quality, sound, target))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(complaints.try_clone().map_err(ExportError::Io)?);
        ssh::without_console(&mut command);
        let mut process = command.spawn().map_err(ExportError::Start)?;
        Ok(Self {
            pictures: process.stdin.take(),
            process,
            complaints,
        })
    }

    pub(super) fn picture(&mut self, pixels: &[u8]) -> Result<(), ExportError> {
        let written = match &mut self.pictures {
            Some(pictures) => pictures.write_all(pixels),
            None => Err(io::ErrorKind::BrokenPipe.into()),
        };
        // A program that gave up has said why.
        written.or_else(|error| {
            self.ended()?;
            Err(ExportError::Io(error))
        })
    }

    /// Waits until the video is written.
    pub(super) fn finish(mut self) -> Result<(), ExportError> {
        self.ended()
    }

    fn ended(&mut self) -> Result<(), ExportError> {
        self.pictures = None;
        let status = self.process.wait().map_err(ExportError::Io)?;
        if status.success() {
            return Ok(());
        }
        let mut said = String::new();
        // Without the text the status alone has to do.
        if self.complaints.rewind().is_ok() {
            drop((&self.complaints).take(2000).read_to_string(&mut said));
        }
        let said = said.trim();
        Err(ExportError::Encoder(if said.is_empty() {
            format!("{status}")
        } else {
            said.into()
        }))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // Both fail for a program that has ended already.
        drop(self.process.kill());
        drop(self.process.wait());
    }
}

#[cfg(test)]
mod ffmpeg_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_sound_is_only_asked_for_when_there_is_some() {
        let target = Path::new("/videos/match.mp4");
        let text = |sound: Option<&Path>| {
            arguments(Quality::default(), sound, target)
                .join(" ".as_ref())
                .into_string()
                .expect("text")
        };

        let silent = text(None);
        let heard = text(Some(Path::new("/tmp/sound.wav")));

        assert!(silent.contains("-video_size 1280x720 -framerate 30 -i pipe:0 -c:v libx264"));
        assert!(heard.contains("-i pipe:0 -i /tmp/sound.wav -c:a aac"));
        assert!(heard.ends_with("-f mp4 /videos/match.mp4"));
    }

    #[test]
    #[cfg_attr(miri, ignore = "runs a program, which Miri cannot do")]
    fn a_missing_program_is_named() {
        let target = Path::new("never.mp4");

        let started = Encoder::start(
            Path::new("/nowhere/ffmpeg"),
            Quality::default(),
            None,
            target,
        );

        let error = started.err().expect("not started");
        assert_eq!(
            error.to_string().split(':').next(),
            Some("cannot start ffmpeg, which has to be installed")
        );
    }
}
