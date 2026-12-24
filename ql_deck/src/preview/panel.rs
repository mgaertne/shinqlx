//! The tab of a preview: it loads the recording and its map, then shows them.

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};

use eframe::egui;
use eframe::egui_wgpu::RenderState;

use super::audio::SpeakerOpener;
use super::load::{self, LoadError, Loaded, PreviewRequest};
use super::places::MapPlaces;
use super::preferences::Preferences;
use super::stage::Stage;
use crate::dialogs::FolderPicker;
use crate::task::{Progress, Task};

enum State {
    Loading(Task<Result<Loaded, LoadError>>),
    Failed(String),
    Shown(Box<Stage>),
}

/// What the user asks the tab for.
#[derive(Clone, Copy)]
enum Wish {
    Folder,
    Retry,
}

/// The places the preview takes maps from, as the user reads them.
fn searched(places: &MapPlaces, request: &PreviewRequest) -> [String; 2] {
    let folder = places.folder().map_or_else(
        || "No map folder is chosen.".into(),
        |folder| format!("Map folder: {}", folder.display()),
    );
    let server = request.server.as_ref().map_or_else(
        || "The recording does not come from a server.".into(),
        |server| format!("Server of the recording: {}", server.host),
    );
    [folder, server]
}

/// Why there is no preview, and what to do about it.
fn failure(ui: &mut egui::Ui, message: &str, searched: &[String]) -> Option<Wish> {
    let mut wish = None;
    ui.add_space(ui.available_height() / 4.0);
    ui.vertical_centered(|ui| {
        ui.heading("No preview");
        ui.colored_label(ui.visuals().error_fg_color, message);
        ui.add_space(8.0);
        for place in searched {
            ui.label(place);
        }
        ui.add_space(8.0);
        if ui
            .button("Choose map folder…")
            .on_hover_text("A folder with the game, a server or .pk3 files")
            .clicked()
        {
            wish = Some(Wish::Folder);
        }
        if ui.button("Try again").clicked() {
            wish = Some(Wish::Retry);
        }
    });
    wish
}

/// What a tab of a preview needs beside the recording.
#[derive(Clone)]
pub(crate) struct Surroundings {
    pub(crate) places: MapPlaces,
    /// `None` for a window without a graphics card to draw with.
    pub(crate) graphics: Option<RenderState>,
    pub(crate) picker: Rc<dyn FolderPicker>,
    pub(crate) speaker: SpeakerOpener,
    pub(crate) preferences: Preferences,
}

pub(crate) struct PreviewPanel {
    request: PreviewRequest,
    surroundings: Surroundings,
    state: State,
}

impl PreviewPanel {
    pub(crate) fn open(
        request: PreviewRequest,
        surroundings: Surroundings,
        context: &egui::Context,
    ) -> Self {
        let state = State::Loading(loading(&request, &surroundings.places, context));
        Self {
            request,
            surroundings,
            state,
        }
    }

    pub(crate) fn title(&self) -> String {
        let name = &self.request.recording.name;
        format!("preview: {}", name.strip_suffix(".dm_sqx").unwrap_or(name))
    }

    /// Whether this shows the recording of the request.
    pub(crate) fn is_of(&self, request: &PreviewRequest) -> bool {
        self.request.recording.name == request.recording.name
            && self.request.source.label() == request.source.label()
    }

    pub(crate) fn handle_keys(&mut self, context: &egui::Context) {
        if let State::Shown(stage) = &mut self.state {
            stage.handle_keys(context);
        }
    }

    fn collect(&mut self) {
        let State::Loading(task) = &self.state else {
            return;
        };
        self.state = match task.progress() {
            Progress::Running => return,
            Progress::Done(Ok(loaded)) => State::Shown(Box::new(Stage::new(
                loaded,
                &self.surroundings,
                self.request.clone(),
            ))),
            Progress::Done(Err(error)) => State::Failed(error.to_string()),
            Progress::Failed => State::Failed("loading the preview failed".into()),
        };
    }

    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        self.collect();
        let wanted = match &mut self.state {
            State::Shown(stage) => {
                stage.draw(ui);
                stage.take_folder_request().then_some(Wish::Folder)
            }
            State::Loading(_) => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.spinner();
                    ui.label("Fetching the recording and its map…");
                });
                None
            }
            State::Failed(message) => {
                let searched = searched(&self.surroundings.places, &self.request);
                egui::CentralPanel::default()
                    .show(ui, |ui| failure(ui, message, &searched))
                    .inner
            }
        };
        match wanted {
            Some(Wish::Folder) => self.choose_folder(ui.ctx()),
            Some(Wish::Retry) => self.reload(ui.ctx()),
            None => {}
        }
    }

    fn choose_folder(&mut self, context: &egui::Context) {
        let places = &self.surroundings.places;
        let Some(folder) = self
            .surroundings
            .picker
            .pick("Folder with the maps", places.folder().as_deref())
        else {
            return;
        };
        match places.set_folder(&folder) {
            // A shown preview already has its map.
            Ok(()) if matches!(self.state, State::Shown(_)) => {}
            Ok(()) => self.reload(context),
            Err(error) => {
                self.state = State::Failed(format!("cannot remember the folder: {error}"));
            }
        }
    }

    fn reload(&mut self, context: &egui::Context) {
        self.state = State::Loading(loading(&self.request, &self.surroundings.places, context));
    }
}

fn loading(
    request: &PreviewRequest,
    places: &MapPlaces,
    context: &egui::Context,
) -> Task<Result<Loaded, LoadError>> {
    let request = request.clone();
    let maps = places.source(request.server.as_ref());
    Task::spawn(context, move || load::load(&request, &maps))
}

#[cfg(test)]
mod panel_tests {
    use alloc::sync::Arc;
    use core::time::Duration;
    use std::path::{Path, PathBuf};
    use std::{fs, thread};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::demos::{LocalFolder, RecordingSource};
    use crate::map;
    use crate::preview::viewer::Camera;

    const RECORDING: &[u8] = include_bytes!("../../../ql_sqx/testdata/version2.dm_sqx");

    struct Pick(PathBuf);

    impl FolderPicker for Pick {
        fn pick(&self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
            Some(self.0.clone())
        }
    }

    fn request(directory: &Path) -> PreviewRequest {
        fs::write(directory.join("match.dm_sqx"), RECORDING).expect("written");
        let source = LocalFolder::new(directory.into());
        let recording = source.recordings().expect("listed").remove(0);
        PreviewRequest {
            source: Arc::new(source),
            recording,
            server: None,
        }
    }

    fn game_with_the_map() -> TempDir {
        let game = tempfile::tempdir().expect("a directory");
        let maps = game.path().join("baseq3/maps");
        fs::create_dir_all(&maps).expect("created");
        let floor = [
            [0.0, 0.0, 0.0],
            [64.0, 0.0, 0.0],
            [64.0, 64.0, 0.0],
            [0.0, 64.0, 0.0],
        ];
        fs::write(maps.join("campgrounds.bsp"), map::bsp_of_quads(&[floor])).expect("written");
        game
    }

    fn wait_for(harness: &mut Harness<'_, PreviewPanel>, label: &str) {
        for _ in 0..500 {
            harness.step();
            if harness.query_by_label(label).is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("{label} did not appear");
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_recording_is_shown_once_its_map_is_found() {
        let directory = tempfile::tempdir().expect("a directory");
        let game = game_with_the_map();
        let surroundings = Surroundings {
            places: MapPlaces {
                settings: Some(directory.path().join("settings.toml")),
                cache: None,
            },
            graphics: None,
            picker: Rc::new(Pick(game.path().into())),
            speaker: crate::preview::silent,
            preferences: Preferences::of(Some(directory.path().join("settings.toml"))),
        };
        let context = egui::Context::default();
        let panel = PreviewPanel::open(request(directory.path()), surroundings, &context);
        assert_eq!(panel.title(), "preview: match");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(
                |ui, panel: &mut PreviewPanel| {
                    panel.handle_keys(ui.ctx());
                    panel.draw(ui);
                },
                panel,
            );
        wait_for(&mut harness, "the map campgrounds was not found");

        harness.get_by_label("Choose map folder…").click();
        wait_for(&mut harness, "Play");
        harness.run_steps(3);

        for label in [
            "Preview picture",
            "Time of the recording",
            "See-through walls",
        ] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }
        // The recording lacks sounds here, so the settings are there until they are closed.
        for (key, there) in [
            (egui::Key::P, false),
            (egui::Key::P, true),
            (egui::Key::Escape, false),
        ] {
            harness.key_press(key);
            harness.run_steps(3);
            let shown = harness.query_by_label("See-through walls").is_some();
            assert_eq!(shown, there, "{key:?}");
        }
        harness.get_by_label("Picture and sound…").click();
        harness.run_steps(3);
        assert!(harness.query_by_label("See-through walls").is_some());
        for key in [egui::Key::X, egui::Key::N, egui::Key::C, egui::Key::I] {
            harness.key_press(key);
            harness.step();
        }
        let State::Shown(stage) = &harness.state().state else {
            panic!("the preview is gone");
        };
        assert!(stage.viewer.look.glass_walls);
        assert!(!stage.viewer.names);
        assert_eq!(stage.viewer.camera, Camera::Chase);
        assert!(stage.viewer.section.is_marked());
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::K);
        harness.run_steps(3);
        let kept = fs::read_to_string(directory.path().join("settings.toml")).expect("read");
        for line in [
            "maps = ",
            "see-through-walls = true",
            "names = false",
            "camera = \"Chase\"",
            "follow-killer = true",
            "follow-living = true",
        ] {
            assert!(kept.contains(line), "{line} in {kept}");
        }
        for label in ["By team", "Alive first", "Export…"] {
            assert!(harness.query_by_label(label).is_some(), "{label}");
        }

        // Without a graphics card there is no video, but there are demos.
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
        harness.run_steps(3);
        assert!(harness.query_by_label("Camera").is_some());
        assert!(
            harness
                .query_by_label_contains("One demo for every")
                .is_some()
        );
        harness.get_by_label("Choose folder and export…").click();
        // The recording holds three stays.
        wait_for(&mut harness, "Saved demos: 3");
        let demos = fs::read_dir(game.path())
            .expect("readable")
            .filter(|entry| {
                let name = entry.as_ref().expect("an entry").file_name();
                name.to_string_lossy().ends_with(".dm_91")
            })
            .count();
        assert_eq!(demos, 3);
    }
}
