//! The row below the time line that marks a section and exports it as a video or as demos.

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::time::Duration;
use std::io;
use std::path::PathBuf;

use derive_more::Display;
use eframe::egui;
use eframe::egui_wgpu::RenderState;
use ql_sqx::DemoFiles;
use ql_sqx::sidecar::PlayerEntry;

use super::export::{Export, ExportError, Finder, Finding, Plan, Quality, Script};
use super::export_dialog::{self, Answer, Draft, Format};
use super::load::{Loaded, PreviewRequest};
use super::talk::Talk;
use super::viewer::Viewer;
use super::{playback, timeline};
use crate::demos::{self, Conversion, ConversionError, Recording};
use crate::dialogs::FolderPicker;
use crate::shortcuts::{self, Action};
use crate::task::{Progress, Task};

/// A search for the program, which is run beside the window.
enum Search {
    Looking(Task<Finding>),
    Done(Finding),
}

impl Search {
    fn start(finder: &Finder, context: &egui::Context) -> Self {
        let finder = finder.clone();
        Self::Looking(Task::spawn(context, move || finder.search()))
    }

    /// What has been found, once the search has ended.
    fn finding(&mut self) -> Option<&Finding> {
        if let Self::Looking(task) = self {
            match task.progress() {
                Progress::Running => {}
                Progress::Done(finding) => *self = Self::Done(finding),
                Progress::Failed => *self = Self::Done(Finding::Missing),
            }
        }
        match self {
            Self::Looking(_) => None,
            Self::Done(finding) => Some(finding),
        }
    }
}

/// What was written, in short and file by file.
struct Saved {
    summary: String,
    files: String,
}

fn saved_demos(demos: &DemoFiles) -> Saved {
    let (written, kept) = (demos.written.len(), demos.kept.len());
    let mut summary = format!("Saved demos: {written}");
    if kept > 0 {
        summary.push_str(&format!(", kept existing ones: {kept}"));
    }
    Saved {
        summary,
        files: demos::report(demos).join("\n"),
    }
}

/// Why nothing was saved.
#[derive(Debug, Display)]
enum Failure {
    #[display("{_0}")]
    Video(ExportError),
    #[display("{_0}")]
    Demos(ConversionError),
    #[display("writing the demos failed")]
    DemosStopped,
    #[display("cannot remember the program: {_0}")]
    Program(io::Error),
}

/// What is being written beside the window.
enum Running {
    Video(Export),
    Demos(Task<Result<DemoFiles, ConversionError>>),
}

impl Running {
    /// How it ended, once it has.
    fn outcome(&self) -> Option<Result<Saved, Failure>> {
        match self {
            Self::Video(export) => export.outcome().map(|outcome| {
                outcome.map_err(Failure::Video).map(|path| {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    Saved {
                        summary: format!("Saved {name}"),
                        files: path.display().to_string(),
                    }
                })
            }),
            Self::Demos(task) => match task.progress() {
                Progress::Running => None,
                Progress::Done(result) => Some(
                    result
                        .map(|demos| saved_demos(&demos))
                        .map_err(Failure::Demos),
                ),
                Progress::Failed => Some(Err(Failure::DemosStopped)),
            },
        }
    }

    fn show(&self, ui: &mut egui::Ui) {
        match self {
            Self::Video(export) => {
                let bar = egui::ProgressBar::new(export.done_part())
                    .desired_width(200.0)
                    .show_percentage();
                ui.add(bar);
                if ui.button("Cancel").clicked() {
                    export.cancel();
                }
            }
            Self::Demos(_) => {
                ui.spinner();
                ui.label("Writing demos…");
            }
        }
    }
}

/// What is exported from one preview.
pub(super) struct ExportBar {
    request: PreviewRequest,
    graphics: Option<RenderState>,
    picker: Rc<dyn FolderPicker>,
    /// The settings shown before something is written.
    draft: Option<Box<Draft>>,
    finder: Finder,
    /// The search for the program that writes videos.
    program: Option<Search>,
    /// Quality and messages of the last video.
    last: Option<(Quality, bool, Talk)>,
    /// What was exported the last time.
    format: Format,
    /// Where the last export went.
    folder: Option<PathBuf>,
    running: Option<Running>,
    /// How the last export ended.
    outcome: Option<Result<Saved, Failure>>,
}

impl ExportBar {
    pub(super) fn new(
        request: PreviewRequest,
        graphics: Option<RenderState>,
        picker: Rc<dyn FolderPicker>,
        finder: Finder,
    ) -> Self {
        let format = if graphics.is_some() {
            Format::Video
        } else {
            Format::Demos
        };
        Self {
            request,
            graphics,
            picker,
            draft: None,
            finder,
            program: None,
            last: None,
            format,
            folder: None,
            running: None,
            outcome: None,
        }
    }

    /// Whether the window with the settings is open, which then has the keyboard.
    pub(super) fn is_asking(&self) -> bool {
        self.draft.is_some()
    }

    fn listed(&self) -> &[PlayerEntry] {
        listed(&self.request.recording)
    }

    /// Opens the settings of an export of the marked section, as the viewer shows it now.
    pub(super) fn ask(&mut self, viewer: &mut Viewer, context: &egui::Context) {
        if self.running.is_some() {
            return;
        }
        viewer.playback.playing = false;
        self.program = Some(Search::start(&self.finder, context));
        let players = self.listed().len();
        self.draft = Some(Box::new(Draft::new(
            viewer,
            self.last,
            self.format,
            players,
        )));
    }

    /// Asks for a folder and begins to write. Giving up the choice keeps the settings open.
    fn begin(&mut self, loaded: &Arc<Loaded>, context: &egui::Context) {
        let Some(format) = self.draft.as_ref().map(|draft| draft.format) else {
            return;
        };
        let running = match format {
            Format::Video => self.begin_video(loaded, context),
            Format::Demos => self.begin_demos(loaded.replay.length(), context),
        };
        if let Some(running) = running {
            self.format = format;
            self.outcome = None;
            self.running = Some(running);
        }
    }

    fn pick(&mut self, title: &str) -> Option<PathBuf> {
        let folder = self.picker.pick(title, self.folder.as_deref())?;
        self.folder = Some(folder.clone());
        Some(folder)
    }

    fn begin_video(&mut self, loaded: &Arc<Loaded>, context: &egui::Context) -> Option<Running> {
        let graphics = self.graphics.clone()?;
        let Finding::Fit(program) = self.program.as_mut().and_then(Search::finding)? else {
            return None;
        };
        let program = program.clone();
        let folder = self.pick("Folder for the video")?;
        let draft = self.draft.take()?;
        let left_out = if draft.viewer.skip_pauses {
            let pauses = loaded.replay.pauses().iter();
            pauses.filter_map(playback::left_out).collect()
        } else {
            Vec::new()
        };
        let plan = Plan {
            left_out,
            from: draft.from,
            to: draft.to,
            speed: draft.viewer.playback.speed,
            quality: draft.quality,
        };
        self.last = Some((draft.quality, draft.messages, draft.talk));
        let script = Script {
            loaded: Arc::clone(loaded),
            captions: draft.messages.then_some(draft.talk),
            viewer: draft.viewer,
            target: plan.target(&folder, &self.request.recording.name),
            plan,
            program,
        };
        Some(Running::Video(Export::start(script, graphics, context)))
    }

    fn begin_demos(&mut self, length: Duration, context: &egui::Context) -> Option<Running> {
        let choice = self.draft.as_ref()?.players.choice(self.listed())?;
        let directory = self.pick("Folder for the demos")?;
        let draft = self.draft.take()?;
        let conversion = Conversion {
            recording: self.request.recording.name.clone(),
            choice,
            private_messages: draft.private_messages,
            section: draft.section(length),
            directory,
        };
        let source = Arc::clone(&self.request.source);
        Some(Running::Demos(Task::spawn(context, move || {
            demos::convert(source.as_ref(), &conversion)
        })))
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, loaded: &Arc<Loaded>, viewer: &mut Viewer) {
        if let Some(outcome) = self.running.as_ref().and_then(Running::outcome) {
            self.outcome = Some(outcome);
            self.running = None;
        }
        ui.horizontal_wrapped(|ui| {
            let time = viewer.playback.time;
            let (from, to) = viewer.section.within(viewer.playback.length);
            ui.label(if viewer.section.is_marked() {
                format!(
                    "Section {} – {}",
                    timeline::clock(from),
                    timeline::clock(to)
                )
            } else {
                "Whole recording".into()
            });
            if hinted(ui.button("Begin here"), Action::SectionBegin).clicked() {
                viewer.section.begin_at(time);
            }
            if hinted(ui.button("End here"), Action::SectionEnd).clicked() {
                viewer.section.end_at(time);
            }
            let marked = viewer.section.is_marked();
            if ui.add_enabled(marked, egui::Button::new("Clear")).clicked() {
                viewer.section = Default::default();
            }
            ui.separator();
            if let Some(running) = &self.running {
                running.show(ui);
                return;
            }
            let keys = shortcuts::keys(ui.ctx(), Action::Export);
            let button = ui.button("Export…").on_hover_text(format!(
                "{keys}: an .mp4 video or .dm_91 demos of the section"
            ));
            if button.clicked() {
                self.ask(viewer, ui.ctx());
            }
            match &self.outcome {
                Some(Ok(saved)) => {
                    ui.weak(&saved.summary).on_hover_text(&saved.files);
                }
                Some(Err(problem)) => {
                    ui.colored_label(ui.visuals().error_fg_color, problem.to_string());
                }
                None => {}
            }
        });
        let Some(draft) = &mut self.draft else {
            return;
        };
        let finding = self.program.as_mut().and_then(Search::finding);
        let offered = export_dialog::Offered {
            listed: listed(&self.request.recording),
            videos: self.graphics.is_some(),
            finding,
        };
        match export_dialog::show(ui.ctx(), loaded, draft, offered) {
            Answer::Undecided => {}
            Answer::Cancel => self.draft = None,
            Answer::Export => self.begin(loaded, ui.ctx()),
            Answer::ChooseProgram => self.choose_program(ui.ctx()),
            Answer::LookAgain => self.program = Some(Search::start(&self.finder, ui.ctx())),
        }
    }

    fn choose_program(&mut self, context: &egui::Context) {
        let Some(program) = self.picker.pick_file("The program ffmpeg") else {
            return;
        };
        match self.finder.choose(&program) {
            Ok(()) => self.program = Some(Search::start(&self.finder, context)),
            Err(error) => {
                self.draft = None;
                self.outcome = Some(Err(Failure::Program(error)));
            }
        }
    }
}

/// The players the description of a recording lists.
fn listed(recording: &Recording) -> &[PlayerEntry] {
    recording.sidecar().map_or(&[], |sidecar| &sidecar.players)
}

/// Tells the keys of an action when the pointer rests on its widget.
fn hinted(response: egui::Response, action: Action) -> egui::Response {
    let keys = shortcuts::keys(&response.ctx, action);
    response.on_hover_text(keys)
}
