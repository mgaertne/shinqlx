//! Writes a section of a recording as a video, beside the window.

pub(super) mod camera_crew;
mod ffmpeg;
mod finder;
mod mix;
mod plan;

use alloc::string::String;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU32, Ordering};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use derive_more::Display;
use eframe::egui;
use eframe::egui_wgpu::RenderState;
pub(super) use finder::{Finder, Finding, instructions};
pub(super) use plan::{Plan, Quality};
use tempfile::{NamedTempFile, TempPath};
use tokio_util::sync::CancellationToken;

use self::camera_crew::CameraCrew;
use self::ffmpeg::Encoder;
use self::mix::Mixer;
use super::audio::{Clock, Ears, Heard, Listener};
use super::load::Loaded;
use super::talk::Talk;
use super::viewer::Viewer;
use crate::task::{Progress, Task};

#[derive(Debug, Display)]
pub(super) enum ExportError {
    #[display("cannot start ffmpeg, which has to be installed: {_0}")]
    Start(io::Error),
    #[display("ffmpeg failed: {_0}")]
    Encoder(String),
    #[display("cannot write the video: {_0}")]
    Io(io::Error),
    #[display("the graphics card failed: {_0}")]
    Graphics(String),
    #[display("the export was cancelled")]
    Cancelled,
    #[display("writing the video failed")]
    Stopped,
}

impl core::error::Error for ExportError {}

/// Temporary files are private, but a video is to get the usual permissions.
#[cfg(unix)]
fn readable<'a, 'b>(file: &'a mut tempfile::Builder<'b, 'b>) -> &'a mut tempfile::Builder<'b, 'b> {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;
    file.permissions(Permissions::from_mode(0o666))
}

#[cfg(not(unix))]
fn readable<'a, 'b>(file: &'a mut tempfile::Builder<'b, 'b>) -> &'a mut tempfile::Builder<'b, 'b> {
    file
}

/// What a video shows: a section of a recording with the camera and the settings of a viewer.
pub(super) struct Script {
    pub(super) loaded: Arc<Loaded>,
    pub(super) viewer: Viewer,
    /// The messages of the server the picture holds, if any.
    pub(super) captions: Option<Talk>,
    pub(super) plan: Plan,
    pub(super) target: PathBuf,
    /// The `ffmpeg` that writes the video.
    pub(super) program: PathBuf,
}

impl Script {
    fn picture_count(&self) -> u32 {
        self.plan.pictures()
    }

    /// The viewer at the time of a picture.
    fn direct(&self, viewer: &mut Viewer, picture: u32) {
        viewer.playback.seek(self.plan.time(picture));
        let scene = self.loaded.replay.scene(viewer.playback.time);
        viewer.look_at(&scene, &self.loaded.replay);
    }

    /// The sound of the whole video as a wave file, `None` for a silent one.
    fn sound(&self, cancel: &CancellationToken) -> Result<Option<TempPath>, ExportError> {
        if !self.viewer.sound || self.loaded.sounds.is_empty() {
            return Ok(None);
        }
        let file = NamedTempFile::new().map_err(ExportError::Io)?;
        let (file, path) = file.into_parts();
        let per_picture = mix::RATE / self.plan.quality.rate;
        let length = self.picture_count().saturating_mul(per_picture);
        let mut mixer = Mixer::new(BufWriter::new(file), length).map_err(ExportError::Io)?;
        let mut viewer = self.viewer.clone();
        let mut ears = Ears::default();
        for picture in 0..self.picture_count() {
            if cancel.is_cancelled() {
                return Err(ExportError::Cancelled);
            }
            self.direct(&mut viewer, picture);
            let listener = Listener {
                view: viewer.view,
                companion: viewer.with(),
            };
            let clock = Clock {
                time: viewer.playback.time,
                playing: true,
                speed: self.plan.speed,
            };
            match ears.follow(self.loaded.score(viewer.announcer), listener, clock) {
                Heard::Silence => mixer.hum(&[], viewer.volume),
                Heard::Sounds { voices, hums } => {
                    for voice in &voices {
                        mixer.begin(voice, viewer.volume);
                    }
                    mixer.hum(&hums, viewer.volume);
                }
            }
            mixer.go_on(per_picture).map_err(ExportError::Io)?;
        }
        mixer.finish().map_err(ExportError::Io)?;
        Ok(Some(path))
    }

    fn film(
        &self,
        graphics: RenderState,
        cancel: &CancellationToken,
        written: impl Fn(u32),
    ) -> Result<(), ExportError> {
        let sound = self.sound(cancel)?;
        let folder = self.target.parent().unwrap_or_else(|| Path::new("."));
        // Removed again unless the video is complete.
        let unfinished = readable(
            tempfile::Builder::new()
                .prefix("unfinished-")
                .suffix(".mp4"),
        )
        .tempfile_in(folder)
        .map_err(ExportError::Io)?
        .into_temp_path();
        let quality = self.plan.quality;
        let mut encoder = Encoder::start(&self.program, quality, sound.as_deref(), &unfinished)?;
        let mut crew = CameraCrew::new(graphics, &self.loaded, quality.size);
        let mut viewer = self.viewer.clone();
        for picture in 0..self.picture_count() {
            if cancel.is_cancelled() {
                return Err(ExportError::Cancelled);
            }
            self.direct(&mut viewer, picture);
            encoder.picture(&crew.shoot(&self.loaded, &viewer, self.captions)?)?;
            written(picture + 1);
        }
        encoder.finish()?;
        unfinished
            .persist_noclobber(&self.target)
            .map_err(|error| ExportError::Io(error.error))
    }
}

/// A video being written. Dropping it gives up.
pub(super) struct Export {
    task: Task<Result<PathBuf, ExportError>>,
    cancel: CancellationToken,
    written: Arc<AtomicU32>,
    pictures: u32,
}

impl Export {
    pub(super) fn start(script: Script, graphics: RenderState, context: &egui::Context) -> Self {
        let cancel = CancellationToken::new();
        let written = Arc::new(AtomicU32::new(0));
        let pictures = script.picture_count();
        let task = {
            let (cancel, written) = (cancel.clone(), Arc::clone(&written));
            let repaint = context.clone();
            Task::spawn(context, move || {
                let progress = |count: u32| {
                    written.store(count, Ordering::Relaxed);
                    repaint.request_repaint();
                };
                script
                    .film(graphics, &cancel, progress)
                    .map(|()| script.target.clone())
            })
        };
        Self {
            task,
            cancel,
            written,
            pictures,
        }
    }

    /// From 0 to 1.
    pub(super) fn done_part(&self) -> f32 {
        self.written.load(Ordering::Relaxed) as f32 / self.pictures.max(1) as f32
    }

    pub(super) fn cancel(&self) {
        self.cancel.cancel();
    }

    /// The written file or why there is none, once the work has ended.
    pub(super) fn outcome(&self) -> Option<Result<PathBuf, ExportError>> {
        match self.task.progress() {
            Progress::Running => None,
            Progress::Done(result) => Some(result),
            Progress::Failed => Some(Err(ExportError::Stopped)),
        }
    }
}

impl Drop for Export {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
