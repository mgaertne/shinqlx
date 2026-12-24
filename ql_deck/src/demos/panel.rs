//! The area for the recordings.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::path::PathBuf;

use eframe::egui;
use ql_sqx::{DemoFiles, PrivateMessages};

use super::browser::{Browser, Step};
use super::conversion::{self, Conversion, ConversionError};
use super::order::{self, Column, Direction, Order};
use super::server::ServerFolder;
use super::source::{Description, LocalFolder, Recording, RecordingSource, SourceError};
use super::{selection, text};
use crate::connections::SshTarget;
use crate::dialogs::FolderPicker;
use crate::preview::PreviewRequest;
use crate::shortcuts::{self, Action};
use crate::ssh;
use crate::task::{Progress, Task};

const DETAILS_WIDTH: f32 = 340.0;

/// What the user was last told.
#[derive(Debug, Default)]
enum Notice {
    #[default]
    Nothing,
    Success(Vec<String>),
    Failure(String),
}

/// The recordings of one source and what is being done with them.
pub struct DemosPanel {
    browser: Browser,
    picker: Rc<dyn FolderPicker>,
    source: Option<Arc<dyn RecordingSource>>,
    /// What the shown source is called.
    name: Option<String>,
    /// The server that the shown recordings come from.
    server: Option<SshTarget>,
    listing: Option<Task<Result<Vec<Recording>, SourceError>>>,
    converting: Option<Task<Result<DemoFiles, ConversionError>>>,
    demo_directory: Option<PathBuf>,
    notice: Notice,
    /// The preview the user asked for.
    preview: Option<PreviewRequest>,
    /// Whether the list has to scroll to the selection.
    reveal: bool,
    /// Whether the search field gets the keyboard in the next frame.
    focus_search: bool,
}

impl DemosPanel {
    /// An area that shows nothing yet.
    pub fn new(picker: Rc<dyn FolderPicker>) -> Self {
        Self {
            browser: Browser::default(),
            picker,
            source: None,
            name: None,
            server: None,
            listing: None,
            converting: None,
            demo_directory: None,
            notice: Notice::default(),
            preview: None,
            reveal: false,
            focus_search: false,
        }
    }

    /// Whether there is no source and nothing to tell about one.
    pub(crate) fn shows_nothing_yet(&self) -> bool {
        self.source.is_none() && matches!(self.notice, Notice::Nothing)
    }

    /// Shows the recordings of a source.
    pub fn open(&mut self, source: Arc<dyn RecordingSource>, context: &egui::Context) {
        self.name = Some(source.name());
        self.server = None;
        self.source = Some(source);
        self.browser.show(Vec::new());
        self.notice = Notice::Nothing;
        self.refresh(context);
    }

    /// What the area is called, after the source it shows.
    pub fn title(&self) -> String {
        self.name
            .as_ref()
            .map_or_else(|| "Demos".into(), |name| format!("demos: {name}"))
    }

    /// Whether no source was chosen yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.source.is_none()
    }

    /// Whether these are the recordings of this server.
    pub(crate) fn is_of(&self, server: &SshTarget) -> bool {
        self.server.as_ref() == Some(server)
    }

    /// Takes the preview the user asked for since the last call.
    pub(crate) fn take_preview(&mut self) -> Option<PreviewRequest> {
        self.preview.take()
    }

    fn request_preview(&mut self) {
        let (Some(source), Some(recording)) = (&self.source, self.browser.selected()) else {
            return;
        };
        self.preview = Some(PreviewRequest {
            source: Arc::clone(source),
            recording: recording.clone(),
            server: self.server.clone(),
        });
    }

    /// Whether work is going on beside the window.
    pub fn is_busy(&self) -> bool {
        self.listing.is_some() || self.converting.is_some()
    }

    /// Does what the pressed keys of this area ask for.
    pub(crate) fn handle_keys(&mut self, context: &egui::Context) {
        if shortcuts::pressed(context, Action::OpenFolder) {
            self.open_folder(context);
        }
        if shortcuts::pressed(context, Action::Refresh) {
            self.reload(context);
        }
        if shortcuts::pressed(context, Action::ToggleFinished) {
            self.browser
                .set_finished_only(!self.browser.finished_only());
        }
        if shortcuts::pressed(context, Action::Search) {
            self.focus_search = true;
        }
        // A text field keeps the keys that move and mark within it.
        let typing = context.text_edit_focused();
        for (action, step) in [
            (Action::Previous, Step::Previous),
            (Action::Next, Step::Next),
            (Action::First, Step::First),
            (Action::Last, Step::Last),
        ] {
            let kept = typing && matches!(step, Step::First | Step::Last);
            if !kept && shortcuts::pressed(context, action) {
                self.step(step, context);
            }
        }
        for column in Column::ALL {
            if shortcuts::pressed(context, Action::Sort(column)) {
                self.sort_by(column);
            }
        }
        if shortcuts::pressed(context, Action::NoPlayers) {
            self.browser.set_all_chosen(false);
        }
        if !typing && shortcuts::pressed(context, Action::AllPlayers) {
            self.browser.set_all_chosen(true);
        }
        if shortcuts::pressed(context, Action::TogglePrivate) {
            self.browser
                .set_private_messages(match self.browser.private_messages() {
                    PrivateMessages::Include => PrivateMessages::Omit,
                    PrivateMessages::Omit => PrivateMessages::Include,
                });
        }
        if shortcuts::pressed(context, Action::Convert) && self.can_convert() {
            self.start_conversion(context);
        }
        if shortcuts::pressed(context, Action::Preview) {
            self.request_preview();
        }
    }

    /// Asks for a folder with recordings and shows it.
    pub(crate) fn open_folder(&mut self, context: &egui::Context) {
        if let Some(directory) = self.picker.pick("Folder with recordings", None) {
            self.open(Arc::new(LocalFolder::new(directory)), context);
        }
    }

    fn reload(&mut self, context: &egui::Context) {
        if self.source.is_some() {
            self.notice = Notice::Nothing;
            self.refresh(context);
        }
    }

    fn select(&mut self, name: &str) {
        if self.browser.selected().map(|recording| &*recording.name) != Some(name) {
            self.notice = Notice::Nothing;
        }
        self.browser.select(name);
    }

    fn step(&mut self, step: Step, context: &egui::Context) {
        if let Some(name) = self.browser.neighbor(step).map(ToString::to_string) {
            self.select(&name);
            self.reveal = true;
            // Otherwise the arrow keys would move the marked widget as well.
            if !context.text_edit_focused() {
                context.memory_mut(|memory| {
                    if let Some(focused) = memory.focused() {
                        memory.surrender_focus(focused);
                    }
                });
            }
        }
    }

    fn sort_by(&mut self, column: Column) {
        self.browser.sort_by(column);
        self.reveal = true;
    }

    fn can_convert(&self) -> bool {
        self.converting.is_none() && self.browser.choice().is_some()
    }

    /// Draws the area.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.collect_results();
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        if self.source.is_some() || !matches!(self.notice, Notice::Nothing) {
            egui::Panel::right("details")
                .resizable(true)
                .default_size(DETAILS_WIDTH)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.details(ui));
                });
        }
        egui::CentralPanel::default().show(ui, |ui| self.list(ui));
    }

    /// Shows the recordings of a server that the user calls `name`.
    pub(crate) fn connect_to(&mut self, name: &str, target: SshTarget, context: &egui::Context) {
        match ServerFolder::new(ssh::remote(target.clone()), &target.recordings) {
            Ok(folder) => {
                self.open(Arc::new(folder), context);
                self.name = Some(name.into());
                self.server = Some(target);
            }
            Err(error) => {
                self.notice = Notice::Failure(format!("cannot prepare downloads: {error}"));
            }
        }
    }

    fn refresh(&mut self, context: &egui::Context) {
        self.listing = self
            .source
            .clone()
            .map(|source| Task::spawn(context, move || source.recordings()));
    }

    fn collect_results(&mut self) {
        if let Some(task) = &self.listing {
            match task.progress() {
                Progress::Running => {}
                Progress::Done(Ok(recordings)) => {
                    self.browser.show(recordings);
                    self.listing = None;
                }
                Progress::Done(Err(error)) => {
                    self.browser.show(Vec::new());
                    self.notice = Notice::Failure(error.to_string());
                    self.listing = None;
                }
                Progress::Failed => {
                    self.notice = Notice::Failure("listing the recordings failed".into());
                    self.listing = None;
                }
            }
        }
        if let Some(task) = &self.converting {
            self.notice = match task.progress() {
                Progress::Running => return,
                Progress::Done(Ok(demos)) => Notice::Success(conversion::report(&demos)),
                Progress::Done(Err(error)) => Notice::Failure(error.to_string()),
                Progress::Failed => Notice::Failure("the export failed".into()),
            };
            self.converting = None;
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let open = ui.button("Open folder…");
            if hinted(open, Action::OpenFolder).clicked() {
                self.open_folder(ui.ctx());
            }
            let refresh = egui::Button::new("Refresh");
            let refresh = ui.add_enabled(self.source.is_some(), refresh);
            if hinted(refresh, Action::Refresh).clicked() {
                self.reload(ui.ctx());
            }
            let mut finished_only = self.browser.finished_only();
            let filter = ui.checkbox(&mut finished_only, "Finished only");
            if hinted(filter, Action::ToggleFinished).changed() {
                self.browser.set_finished_only(finished_only);
            }
            if self.source.is_some() {
                self.search_field(ui);
            }
            if self.listing.is_some() {
                ui.spinner();
            }
            if let Some(source) = &self.source {
                ui.add(egui::Label::new(source.label()).truncate());
            }
        });
    }

    fn search_field(&mut self, ui: &mut egui::Ui) {
        let mut search = String::from(self.browser.search());
        let field = egui::TextEdit::singleline(&mut search)
            .hint_text("Search map or player")
            .desired_width(180.0);
        let field = hinted(ui.add(field), Action::Search);
        if core::mem::take(&mut self.focus_search) {
            field.request_focus();
        }
        if field.changed() {
            self.browser.set_search(search);
            self.reveal = true;
        }
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        if self.source.is_none() {
            ui.label("Open a folder with recordings (.dm_sqx) or connect to a server.");
            return;
        }
        let mut clicked = None;
        let mut previewed = false;
        let mut sorted_by = None;
        let selected = self.browser.selected().map(|recording| &recording.name);
        let reveal = core::mem::take(&mut self.reveal);
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            // Selecting text would take the clicks of a row.
            ui.style_mut().interaction.selectable_labels = false;
            egui::Grid::new("recordings")
                .striped(true)
                .min_col_width(60.0)
                .show(ui, |ui| {
                    for column in Column::ALL {
                        if heading(ui, self.browser.order(), column) {
                            sorted_by = Some(column);
                        }
                    }
                    ui.end_row();
                    for recording in self.browser.visible() {
                        let is_selected = selected == Some(&recording.name);
                        let response = row(ui, recording, is_selected);
                        if is_selected && reveal {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(recording.name.clone());
                        }
                        previewed |= response.double_clicked();
                        ui.end_row();
                    }
                });
            if self.listing.is_none() && self.browser.visible().next().is_none() {
                ui.label("No recordings to show.");
            }
            let hidden = self.browser.hidden();
            if hidden > 0 {
                ui.weak(format!("Not finished and therefore hidden: {hidden}"));
            }
        });
        if let Some(name) = clicked {
            self.select(&name);
        }
        if previewed {
            self.request_preview();
        }
        if let Some(column) = sorted_by {
            self.sort_by(column);
        }
    }

    fn details(&mut self, ui: &mut egui::Ui) {
        self.notice(ui);
        let Some(recording) = self.browser.selected() else {
            ui.label("Select a recording.");
            return;
        };
        summarize(ui, recording);
        ui.add_space(4.0);
        self.actions(ui);
        ui.separator();
        if let Some(recording) = self.browser.selected() {
            describe(ui, recording);
        }
        self.players(ui);
    }

    /// What can be done with the selected recording, above everything that can grow long.
    fn actions(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if hinted(ui.button("Preview"), Action::Preview).clicked() {
                self.request_preview();
            }
            let button = egui::Button::new("Export demos…");
            let button = ui.add_enabled(self.can_convert(), button);
            if hinted(button, Action::Convert).clicked() {
                self.start_conversion(ui.ctx());
            }
        });
        if self.converting.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Fetching and exporting…");
            });
        } else if self.browser.choice().is_none() {
            ui.weak("Choose at least one player to export.");
        }
        self.private_messages_choice(ui);
    }

    fn private_messages_choice(&mut self, ui: &mut egui::Ui) {
        let mut include = self.browser.private_messages() == PrivateMessages::Include;
        let checkbox = ui.checkbox(&mut include, "Include team chat and tells");
        if hinted(checkbox, Action::TogglePrivate).changed() {
            self.browser.set_private_messages(if include {
                PrivateMessages::Include
            } else {
                PrivateMessages::Omit
            });
        }
    }

    fn notice(&self, ui: &mut egui::Ui) {
        match &self.notice {
            Notice::Nothing => {}
            Notice::Success(lines) => {
                for line in lines {
                    ui.label(line);
                }
                ui.separator();
            }
            Notice::Failure(message) => {
                ui.colored_label(ui.visuals().error_fg_color, message);
                ui.separator();
            }
        }
    }

    fn players(&mut self, ui: &mut egui::Ui) {
        let listed = self.browser.players().to_vec();
        let mut chosen = self.browser.chosen().clone();
        selection::player_checkboxes(ui, &listed, &mut chosen);
        self.browser.set_selection(chosen);
    }

    fn start_conversion(&mut self, context: &egui::Context) {
        let (Some(source), Some(recording), Some(choice)) = (
            self.source.clone(),
            self.browser.selected(),
            self.browser.choice(),
        ) else {
            return;
        };
        let recording = recording.name.clone();
        let Some(directory) = self
            .picker
            .pick("Folder for the demos", self.demo_directory.as_deref())
        else {
            return;
        };
        self.demo_directory = Some(directory.clone());
        let conversion = Conversion {
            recording,
            choice,
            private_messages: self.browser.private_messages(),
            section: None,
            directory,
        };
        self.notice = Notice::Nothing;
        self.converting = Some(Task::spawn(context, move || {
            conversion::convert(source.as_ref(), &conversion)
        }));
    }
}

/// Tells the keys of an action when the pointer rests on its widget.
fn hinted(response: egui::Response, action: Action) -> egui::Response {
    let keys = shortcuts::keys(&response.ctx, action);
    response.on_hover_text(keys)
}

/// The heading of a column; returns whether it was clicked.
fn heading(ui: &mut egui::Ui, order: Order, column: Column) -> bool {
    ui.horizontal(|ui| {
        let title = egui::RichText::new(column.title()).strong();
        let button = ui.add(egui::Button::new(title).frame(false));
        if order.column == column {
            // Of the bundled fonts only the monospace one has these.
            let mark = match order.direction {
                Direction::Ascending => "▲",
                Direction::Descending => "▼",
            };
            ui.monospace(mark);
        }
        hinted(button, Action::Sort(column)).clicked()
    })
    .inner
}

/// One line of the list, which a click anywhere selects and a double click previews. Returns the response of the line.
fn row(ui: &mut egui::Ui, recording: &Recording, is_selected: bool) -> egui::Response {
    let sidecar = recording.sidecar();
    let start = sidecar.map_or_else(
        || recording.name.clone(),
        |sidecar| text::local_time(sidecar.started),
    );
    let background = ui.painter().add(egui::Shape::Noop);
    // The first cell is what the keyboard reaches.
    let first = ui.selectable_label(is_selected, start);
    let cells = [
        sidecar.map_or_else(String::new, |sidecar| sidecar.map.clone()),
        sidecar.map_or_else(String::new, |sidecar| sidecar.gametype.clone()),
        sidecar.map(text::length).unwrap_or_default(),
        text::size(recording.bytes),
        order::state(recording).into(),
        sidecar
            .map(|sidecar| text::requested(&sidecar.requests))
            .unwrap_or_default(),
    ];
    let area = cells
        .into_iter()
        .fold(first.rect, |area, cell| area.union(ui.label(cell).rect));
    let area = area
        .with_max_x(area.right().max(ui.clip_rect().right()))
        .expand2(egui::vec2(0.0, ui.spacing().item_spacing.y / 2.0));
    let line = ui.interact(
        area,
        ui.scope_id().with(("recording", &recording.name)),
        egui::Sense::CLICK,
    );
    let visuals = ui.visuals();
    let fill = if is_selected {
        Some(visuals.selection.bg_fill)
    } else {
        line.contains_pointer()
            .then_some(visuals.widgets.hovered.weak_bg_fill)
    };
    if let Some(fill) = fill {
        ui.painter()
            .set(background, egui::Shape::rect_filled(area, 2.0, fill));
    }
    line | first
}

/// What the recording is, in few words.
fn summarize(ui: &mut egui::Ui, recording: &Recording) {
    if let Some(sidecar) = recording.sidecar() {
        let start = text::local_time(sidecar.started);
        ui.heading(format!("{}, {start}", sidecar.map));
        let players: BTreeSet<_> = sidecar
            .players
            .iter()
            .map(|player| (player.steam_id, &player.name))
            .collect();
        let facts = [
            sidecar.gametype.clone(),
            text::length(sidecar),
            match players.len() {
                1 => "1 player".into(),
                count => format!("{count} players"),
            },
            text::size(recording.bytes),
        ];
        let facts: Vec<_> = facts.into_iter().filter(|fact| !fact.is_empty()).collect();
        ui.label(facts.join(", "));
        ui.weak(&recording.name);
    } else {
        ui.heading(&recording.name);
    }
}

fn describe(ui: &mut egui::Ui, recording: &Recording) {
    if !recording.is_finished() {
        ui.label(
            "The server has not noted an end: it is still recording or it crashed. Demos stop where the file stops.",
        );
    }
    if let Description::Unreadable(reason) = &recording.description {
        ui.colored_label(
            ui.visuals().error_fg_color,
            format!("The description cannot be read: {reason}"),
        );
    }
    let Some(sidecar) = recording.sidecar() else {
        return;
    };
    if sidecar.is_requested() {
        ui.strong("Requested");
        for request in &sidecar.requests {
            ui.label(text::request(request, &sidecar.players));
        }
    }
}

#[cfg(test)]
mod panel_tests {
    use alloc::rc::Rc;
    use core::cell::RefCell;
    use core::time::Duration;
    use std::path::{Path, PathBuf};
    use std::time::Instant;
    use std::{fs, thread};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use ql_sqx::sidecar::{self, PlayerEntry, Request, RequestSource, Sidecar};
    use rstest::rstest;
    use tempfile::TempDir;

    use super::*;
    use crate::demos::test_recordings;

    /// Hands out the prepared folders one after another.
    #[derive(Clone, Default)]
    struct Prepared(Rc<RefCell<Vec<PathBuf>>>);

    impl FolderPicker for Prepared {
        fn pick(&self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
            self.0.borrow_mut().pop()
        }
    }

    fn recordings() -> TempDir {
        let directory = tempfile::tempdir().expect("a directory");
        for (name, map, ended) in [
            ("finished", "aerowalk", Some(160)),
            ("running", "bloodrun", None),
        ] {
            let path = directory.path().join(format!("{name}.dm_sqx"));
            test_recordings::write_recording(&path, &["Alice", "Bob"]);
            let players = (0u8..)
                .zip(["Alice", "Bob"])
                .map(|(client_id, name)| PlayerEntry {
                    steam_id: 100 + u64::from(client_id),
                    name: name.into(),
                    client_id,
                })
                .collect();
            let sidecar = Sidecar {
                map: map.into(),
                started: 100,
                ended,
                players,
                requests: Vec::from([Request {
                    requested_by: Some(100),
                    reason: "strange aim".into(),
                    time: 120,
                    source: RequestSource::Manual,
                }]),
                ..Sidecar::default()
            };
            sidecar::write(&path, &sidecar).expect("written");
        }
        directory
    }

    fn settle(harness: &mut Harness<'_, DemosPanel>) {
        let deadline = Instant::now() + Duration::from_secs(20);
        harness.step();
        while harness.state().is_busy() {
            assert!(Instant::now() < deadline, "the work does not end");
            thread::sleep(Duration::from_millis(10));
            harness.step();
        }
        harness.step();
    }

    fn window(picker: Prepared) -> Harness<'static, DemosPanel> {
        Harness::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            // Short enough that two clicks count as a double click.
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, panel: &mut DemosPanel| {
                    panel.handle_keys(ui.ctx());
                    panel.draw(ui);
                },
                DemosPanel::new(Rc::new(picker)),
            )
    }

    fn click(harness: &mut Harness<'_, DemosPanel>, label: &str) {
        harness.get_by_label(label).click();
        settle(harness);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn unfinished_recordings_appear_when_the_filter_is_off() {
        let directory = recordings();
        let picker = Prepared::default();
        picker.0.borrow_mut().push(directory.path().into());
        let mut harness = window(picker);

        click(&mut harness, "Open folder…");

        assert!(harness.query_by_label("aerowalk").is_some());
        assert!(harness.query_by_label("bloodrun").is_none());
        assert!(harness.query_by_label("yes: strange aim").is_some());

        click(&mut harness, "Finished only");

        assert!(harness.query_by_label("bloodrun").is_some());
        assert!(harness.query_by_label("not finished").is_some());
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_recording_is_chosen_and_converted_with_the_keyboard() {
        let directory = recordings();
        let demos = tempfile::tempdir().expect("a directory");
        let picker = Prepared::default();
        picker
            .0
            .borrow_mut()
            .extend([demos.path().into(), directory.path().into()]);
        let mut harness = window(picker);
        let mut press = |modifiers, key| {
            harness.key_press_modifiers(modifiers, key);
            settle(&mut harness);
        };

        press(egui::Modifiers::COMMAND, egui::Key::O);
        press(egui::Modifiers::NONE, egui::Key::ArrowDown);
        press(egui::Modifiers::COMMAND, egui::Key::A);
        press(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            egui::Key::A,
        );
        press(egui::Modifiers::COMMAND, egui::Key::E);
        assert_eq!(fs::read_dir(demos.path()).expect("readable").count(), 0);
        press(egui::Modifiers::COMMAND, egui::Key::A);
        press(egui::Modifiers::COMMAND, egui::Key::E);

        assert_eq!(fs::read_dir(demos.path()).expect("readable").count(), 2);
    }

    #[rstest]
    #[case::map("bloodrun")]
    #[case::state("not finished")]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_click_anywhere_in_a_line_selects_the_recording(#[case] cell: &str) {
        let directory = recordings();
        let picker = Prepared::default();
        picker.0.borrow_mut().push(directory.path().into());
        let mut harness = window(picker);
        click(&mut harness, "Open folder…");
        click(&mut harness, "Finished only");

        let at = harness.get_by_label(cell).rect().center();
        harness.drag_at(at);
        harness.drop_at(at);
        settle(&mut harness);

        let selected = harness.state().browser.selected();
        assert_eq!(
            selected.map(|recording| recording.name.as_str()),
            Some("running.dm_sqx")
        );
    }

    #[rstest]
    #[case::first_cell(&text::local_time(100))]
    #[case::other_cell("aerowalk")]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_double_click_previews_the_recording(#[case] cell: &str) {
        let directory = recordings();
        let picker = Prepared::default();
        picker.0.borrow_mut().push(directory.path().into());
        let mut harness = window(picker);
        click(&mut harness, "Open folder…");
        // Else the click on the button would count towards those on the recording.
        harness.run_steps(30);
        let at = harness.get_by_label(cell).rect().center();

        harness.drag_at(at);
        harness.drop_at(at);
        harness.step();
        assert!(harness.state_mut().take_preview().is_none());
        harness.drag_at(at);
        harness.drop_at(at);
        harness.step();

        let wanted = harness.state_mut().take_preview();
        assert_eq!(
            wanted.map(|request| request.recording.name),
            Some("finished.dm_sqx".into())
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn headings_and_keys_sort_the_list() {
        let directory = recordings();
        let picker = Prepared::default();
        picker.0.borrow_mut().push(directory.path().into());
        let mut harness = window(picker);
        click(&mut harness, "Open folder…");
        click(&mut harness, "Finished only");
        let is_above = |harness: &Harness<'_, DemosPanel>, upper, lower| {
            harness.get_by_label(upper).rect().top() < harness.get_by_label(lower).rect().top()
        };
        assert!(harness.query_by_label("▼").is_some());

        click(&mut harness, "Map");
        assert!(is_above(&harness, "aerowalk", "bloodrun"));
        assert!(harness.query_by_label("▲").is_some());
        click(&mut harness, "Map");
        assert!(is_above(&harness, "bloodrun", "aerowalk"));

        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num2);
        settle(&mut harness);
        assert!(is_above(&harness, "aerowalk", "bloodrun"));
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads files and draws a window")]
    fn the_list_is_searched_filtered_and_refreshed() {
        let directory = recordings();
        let picker = Prepared::default();
        picker.0.borrow_mut().push(directory.path().into());
        let mut harness = window(picker);
        click(&mut harness, "Open folder…");
        let press = |harness: &mut Harness<'_, DemosPanel>, modifiers, key| {
            harness.key_press_modifiers(modifiers, key);
            settle(harness);
        };
        let none = egui::Modifiers::NONE;
        let command = egui::Modifiers::COMMAND;
        press(&mut harness, command, egui::Key::U);
        for key in [egui::Key::End, egui::Key::Home, egui::Key::ArrowUp] {
            press(&mut harness, none, key);
        }
        press(&mut harness, command, egui::Key::T);
        press(&mut harness, command, egui::Key::P);
        assert!(harness.state_mut().take_preview().is_some());
        click(&mut harness, "Include team chat and tells");
        click(&mut harness, "Preview");
        assert!(harness.state_mut().take_preview().is_some());

        press(&mut harness, command, egui::Key::F);
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .type_text("nowhere");
        settle(&mut harness);
        assert!(harness.query_by_label("No recordings to show.").is_some());

        press(&mut harness, none, egui::Key::F5);
        click(&mut harness, "Refresh");
        assert_eq!(harness.state().browser.search(), "nowhere");
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads and writes files and draws a window")]
    fn what_cannot_be_read_or_written_is_told() {
        let directory = recordings();
        let broken = directory.path().join("finished.json");
        fs::write(&broken, "no description").expect("written");
        fs::remove_file(directory.path().join("running.json")).expect("removed");
        let picker = Prepared::default();
        picker.0.borrow_mut().extend([
            broken.clone(),
            directory.path().into(),
            directory.path().join("missing"),
        ]);
        let mut harness = window(picker);

        click(&mut harness, "Open folder…");
        assert!(harness.query_all_by_label_contains("missing").count() > 0);
        click(&mut harness, "Open folder…");
        click(&mut harness, "Finished only");
        click(&mut harness, "finished.dm_sqx");
        assert!(
            harness
                .query_by_label_contains("The description cannot be read")
                .is_some()
        );
        click(&mut harness, "running.dm_sqx");
        assert!(
            harness
                .query_by_label_contains("No players are listed")
                .is_some()
        );
        click(&mut harness, "Export demos…");

        assert!(harness.query_all_by_label_contains("finished.json").count() > 0);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_chosen_player_is_converted_into_the_chosen_folder() {
        let directory = recordings();
        let demos = tempfile::tempdir().expect("a directory");
        let picker = Prepared::default();
        picker
            .0
            .borrow_mut()
            .extend([demos.path().into(), directory.path().into()]);
        let mut harness = window(picker);
        click(&mut harness, "Open folder…");
        let start = text::local_time(100);

        click(&mut harness, &start);
        assert!(
            harness
                .query_by_label_contains("Alice: strange aim")
                .is_some()
        );
        click(&mut harness, "None");
        click(&mut harness, "Bob (client 1)");
        click(&mut harness, "Export demos…");

        let written: Vec<_> = fs::read_dir(demos.path())
            .expect("readable")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(written, ["finished_client01_Bob.dm_91"]);
        assert!(harness.query_by_label_contains("Saved ").is_some());
    }
}
