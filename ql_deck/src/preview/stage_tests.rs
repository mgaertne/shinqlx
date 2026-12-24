//! The whole preview and its videos with an invented recording and an invented game. The tests that
//! draw with a graphics card are left out where there is none.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::time::Duration;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::{fs, thread};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use egui_kittest::Harness;
#[cfg(unix)]
use egui_kittest::kittest::NodeT;
use egui_kittest::kittest::Queryable;
use pretty_assertions::assert_eq;
use tempfile::TempDir;

use super::Preferences;
use super::export::camera_crew::CameraCrew;
use super::hud::Style;
use super::load::{self, Loaded, Note, Noted, PreviewRequest};
use super::panel::Surroundings;
use super::places::MapPlaces;
use super::screen::Screen;
use super::stage::Stage;
use super::viewer::Camera;
use crate::demos::{LocalFolder, RecordingSource};
use crate::dialogs::FolderPicker;
use crate::map::{self, AssetSource, MapError, MapName, MapSource};
use crate::model;

const RECORDING: &[u8] = include_bytes!("../../../ql_sqx/testdata/arena.dm_sqx");
const SIDECAR: &str = r#"{
    "map": "campgrounds",
    "started": 1000,
    "players": [
        {"steam_id": 1, "name": "^1Crimson", "client_id": 0},
        {"steam_id": 2, "name": "^4Azure", "client_id": 2}
    ],
    "requests": [{"reason": "a nice rail", "time": 1008}],
    "findings": [
        {"kind": "rail_first_command", "suspicious": true, "steam_id": 1, "name": "Crimson",
         "client_id": 0, "text": "3 of 3 railgun hits in the first command on the target",
         "moments": [4500, 12000]},
        {"kind": "afk", "suspicious": false, "steam_id": 2, "name": "Azure", "client_id": 2,
         "text": "no input, longest 16 s", "moments": [2000]}
    ]
}"#;
const TAGS: [(&str, [f32; 3]); 7] = [
    ("tag_torso", [0.0, 0.0, 8.0]),
    ("tag_head", [0.0, 0.0, 16.0]),
    ("tag_weapon", [8.0, 0.0, 0.0]),
    ("tag_barrel", [2.0, 0.0, 0.0]),
    ("tag_flash", [4.0, 0.0, 0.0]),
    ("weapon", [0.0, 0.0, 0.0]),
    ("tag_floor", [0.0, 0.0, -24.0]),
];

/// A wave file of two channels with two samples each.
fn wave() -> Vec<u8> {
    let data = [16_384_i16, 0, -16_384, -16_384].map(i16::to_le_bytes);
    let data = data.as_flattened();
    let length = data.len() as u32;
    [
        &b"RIFF"[..],
        &(36 + length).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &[1_u16, 2].map(u16::to_le_bytes).concat(),
        &[8000_u32, 32_000].map(u32::to_le_bytes).concat(),
        &[4_u16, 16].map(u16::to_le_bytes).concat(),
        b"data",
        &length.to_le_bytes(),
        data,
    ]
    .concat()
}

fn picture() -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image::RgbaImage::from_fn(4, 4, |x, y| {
        image::Rgba([60 * x as u8, 60 * y as u8, 200, 255])
    })
    .write_to(&mut file, image::ImageFormat::Png)
    .expect("encoded");
    file.into_inner()
}

/// A game that has every file asked for.
struct Everything;

impl AssetSource for Everything {
    fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
        let moving = "textures/test/wall\n{\ncull none\ndeformVertexes wave 100 sin 0 2 0 1\n{\nmap $$lightmap\nrgbGen identity\n}\n{\n\
                      animMap 4 textures/test/a.png textures/test/b.png\nblendFunc filter\n\
                      tcMod turb 0 0.1 0 0.5\ntcMod rotate 30\n}\n{\n\
                      clampMap textures/test/glow.png\nblendFunc GL_SRC_ALPHA GL_ONE\n\
                      tcMod stretch sin 1 0.5 0 1\nrgbGen wave sin 0.5 0.5 0 1\nalphaGen vertex\n}\n\
                      {\nmap textures/test/shine.png\ntcGen environment\nblendFunc GL_ZERO GL_ONE_MINUS_SRC_COLOR\n\
                      alphaFunc GE128\ndepthFunc equal\nrgbGen vertex\n}\n}";
        let sky = "textures/test/sky\n{\nskyparms textures/test/space 256 -\n{\n\
                   map textures/test/clouds.png\nblendFunc add\ntcMod scroll 0.1 0\n}\n}";
        Ok(Vec::from([moving.into(), sky.into()]))
    }

    fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
        let content = |name: &str| match name.rsplit_once('.')?.1 {
            "md3" => Some(model::md3(&TAGS, "textures/test/wall", 1)),
            "skin" => Some(b"body,models/invented/skin.png\n".to_vec()),
            "cfg" => Some(Vec::new()),
            "wav" => Some(wave()),
            "png" => Some(picture()),
            _ => None,
        };
        Ok(names
            .iter()
            .filter_map(|name| Some((name.clone(), content(name)?)))
            .collect())
    }
}

impl MapSource for Everything {
    fn bsp(&self, _map: &MapName) -> Result<Vec<u8>, MapError> {
        let square = |z: f32| {
            [
                [-512.0, -512.0, z],
                [512.0, -512.0, z],
                [512.0, 512.0, z],
                [-512.0, 512.0, z],
            ]
        };
        let wall = [
            [400.0, -512.0, 0.0],
            [400.0, 512.0, 0.0],
            [400.0, 512.0, 256.0],
            [400.0, -512.0, 256.0],
        ];
        Ok(map::bsp_with_sky(&[square(0.0), wall], &[square(1024.0)]))
    }
}

struct Picks {
    folder: PathBuf,
    program: PathBuf,
}

impl FolderPicker for Picks {
    fn pick(&self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
        Some(self.folder.clone())
    }

    fn pick_file(&self, _title: &str) -> Option<PathBuf> {
        Some(self.program.clone())
    }
}

/// A directory with the recording, and what a preview of it needs.
struct Fixture {
    directory: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().expect("a directory");
        fs::write(directory.path().join("arena.dm_sqx"), RECORDING).expect("written");
        fs::write(directory.path().join("arena.json"), SIDECAR).expect("written");
        Self { directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn request(&self) -> PreviewRequest {
        let source = LocalFolder::new(self.directory.path().into());
        let recording = source.recordings().expect("listed").remove(0);
        PreviewRequest {
            source: Arc::new(source),
            recording,
            server: None,
        }
    }

    fn loaded(&self) -> Loaded {
        load::load(&self.request(), &Everything).expect("loaded")
    }

    /// A program that behaves like `ffmpeg`, but only notes how many bytes of pictures it got.
    #[cfg(unix)]
    fn encoder(&self, name: &str, writing: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let program = self.path(name);
        let script = alloc::format!(
            "#!/bin/sh\n\
             case \"$*\" in *-encoders*) printf ' V....D libx264 x\\n A....D aac x\\n'; exit 0;; esac\n\
             for target; do :; done\n\
             {writing}\n"
        );
        fs::write(&program, script).expect("written");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("executable");
        program
    }

    fn surroundings(&self, graphics: Option<RenderState>, program: PathBuf) -> Surroundings {
        let settings = self.path("settings.toml");
        let finder = super::export::Finder {
            settings: Some(settings.clone()),
        };
        finder.choose(&program).expect("remembered");
        Surroundings {
            places: MapPlaces {
                settings: Some(settings.clone()),
                cache: None,
            },
            graphics,
            picker: Rc::new(Picks {
                folder: self.directory.path().into(),
                program,
            }),
            speaker: super::silent,
            preferences: Preferences::of(Some(settings)),
        }
    }

    fn preview(&self, surroundings: &Surroundings) -> Harness<'static, Stage> {
        let stage = Stage::new(self.loaded(), surroundings, self.request());
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1400.0, 1000.0))
            .with_max_steps(8)
            .build_ui_state(
                |ui, stage: &mut Stage| {
                    stage.handle_keys(ui.ctx());
                    stage.draw(ui);
                },
                stage,
            );
        harness.run_steps(3);
        harness
    }
}

/// The graphics card tests draw with, `None` where there is none and none is demanded. All tests share
/// one device: a software adapter crashes when many devices are created at the same time.
fn graphics() -> Option<RenderState> {
    static SHARED: std::sync::OnceLock<Option<RenderState>> = std::sync::OnceLock::new();
    SHARED
        .get_or_init(|| {
            let found = std::panic::catch_unwind(|| {
                egui_kittest::wgpu::create_render_state(
                    egui_kittest::wgpu::default_wgpu_setup(),
                    eframe::egui_wgpu::RendererOptions::default(),
                )
            })
            .ok();
            assert!(
                found.is_some() || std::env::var_os("QL_DECK_ALLOW_NO_GRAPHICS").is_some(),
                "no graphics adapter; set QL_DECK_ALLOW_NO_GRAPHICS to skip the tests that need one"
            );
            found
        })
        .clone()
}

fn show_at(harness: &mut Harness<'_, Stage>, millis: u64) {
    harness
        .state_mut()
        .viewer
        .playback
        .seek(Duration::from_millis(millis));
    harness.run_steps(2);
}

fn press(harness: &mut Harness<'_, Stage>, key: egui::Key) {
    harness.key_press(key);
    harness.run_steps(2);
}

/// Goes through the moments of the recording with every camera and display.
fn look_around(harness: &mut Harness<'_, Stage>) {
    for camera in Camera::ALL {
        harness.state_mut().viewer.camera = camera;
        for millis in [0, 2500, 4250, 5050, 9900, 10_400, 12_500, 14_100, 19_900] {
            show_at(harness, millis);
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "reads files and draws a window")]
fn a_preview_shows_the_recording_with_all_its_options() {
    let fixture = Fixture::new();
    let surroundings = fixture.surroundings(graphics(), fixture.path("no-ffmpeg"));
    let mut harness = fixture.preview(&surroundings);

    look_around(&mut harness);
    harness.state_mut().viewer.camera = Camera::Eyes;
    for client in 0..4 {
        harness.state_mut().viewer.follow(client);
        show_at(&mut harness, 4250);
        show_at(&mut harness, 13_050);
    }
    // Every key on its own and with Shift: all options go on, off and round.
    let keys = egui::Key::ALL.iter().copied().filter(|key| {
        !matches!(
            key,
            egui::Key::Tab | egui::Key::Escape | egui::Key::Enter | egui::Key::Space
        )
    });
    for key in keys.clone() {
        press(&mut harness, key);
    }
    look_around(&mut harness);
    for key in keys {
        harness.key_press_modifiers(egui::Modifiers::SHIFT, key);
        harness.run_steps(2);
    }
    look_around(&mut harness);

    let viewer = &harness.state().viewer;
    assert_eq!(viewer.playback.length, Duration::from_millis(19_900));
    assert!(harness.query_by_label("Players").is_some());
    assert!(harness.query_by_label("Moments").is_some());
}

#[test]
#[cfg_attr(miri, ignore = "reads files")]
fn requests_and_the_moments_of_findings_are_noted() {
    let note = |millis, noted, text: &str| Note {
        at: Duration::from_millis(millis),
        noted,
        text: text.into(),
    };
    let rail = "Crimson: 3 of 3 railgun hits in the first command on the target";

    let loaded = Fixture::new().loaded();

    assert_eq!(
        loaded.notes,
        [
            note(8000, Noted::Request, "a nice rail"),
            note(4500, Noted::Suspicion, rail),
            note(12_000, Noted::Suspicion, rail),
            note(2000, Noted::Finding, "Azure: no input, longest 16 s"),
        ]
    );
}

#[test]
#[cfg_attr(miri, ignore = "reads files and draws a window")]
fn the_picture_can_be_dragged_flown_and_played() {
    let fixture = Fixture::new();
    let surroundings = fixture.surroundings(graphics(), fixture.path("no-ffmpeg"));
    let mut harness = fixture.preview(&surroundings);
    show_at(&mut harness, 4000);
    let picture = harness.get_by_label("Preview picture").rect();

    harness.drag_at(picture.center());
    harness.step();
    harness.hover_at(picture.center() + egui::vec2(60.0, 30.0));
    harness.step();
    harness.drop_at(picture.center() + egui::vec2(60.0, 30.0));
    harness.step();
    assert_eq!(harness.state().viewer.camera, Camera::Free);
    let before = harness.state().viewer.view.eye;
    harness.key_down(egui::Key::W);
    harness.run_steps(5);
    harness.key_up(egui::Key::W);
    harness.step();
    assert!(harness.state().viewer.view.eye.distance(before) > 1.0);

    harness.get_by_label("Play").click();
    harness.run_steps(8);
    assert!(harness.state().viewer.playback.time > Duration::from_millis(4000));
    harness.get_by_label("Pause").click();
    harness.run_steps(2);
    for label in [
        "Next countdown",
        "Previous countdown",
        "Next kill",
        "Previous kill",
        "Begin here",
        "End here",
        "Clear",
        "First person",
        "Chase",
    ] {
        harness.get_by_label(label).click();
        harness.run_steps(2);
    }
    assert_eq!(harness.state().viewer.camera, Camera::Chase);
}

#[test]
#[cfg_attr(miri, ignore = "reads files and draws a window")]
fn every_setting_of_picture_and_sound_can_be_clicked() {
    let fixture = Fixture::new();
    let surroundings = fixture.surroundings(graphics(), fixture.path("no-ffmpeg"));
    let mut harness = fixture.preview(&surroundings);
    show_at(&mut harness, 4250);
    harness.get_by_label("Picture and sound…").click();
    harness.run_steps(3);

    for label in [
        "Textures",
        "See-through walls",
        "Models",
        "Through walls",
        "Names",
        "View directions",
        "Team status",
        "Weapons and ammo",
        "Follow killer",
        "Else anyone alive",
        "Weapons not owned",
        "Held weapon",
        "By team",
        "Alive first",
        "Rounds",
        "Kills",
        "Requests",
    ] {
        for _ in 0..2 {
            if let Some(widget) = harness.query_by_label(label) {
                widget.click();
                harness.run_steps(2);
            }
        }
    }

    let viewer = &harness.state().viewer;
    assert!(viewer.names && viewer.look.textures && viewer.choice.kills);
}

#[test]
#[cfg_attr(miri, ignore = "draws with the graphics card")]
fn a_camera_crew_takes_pictures_of_what_the_viewer_sees() {
    let Some(graphics) = graphics() else {
        return;
    };
    let fixture = Fixture::new();
    let loaded = fixture.loaded();
    let surroundings = fixture.surroundings(None, fixture.path("no-ffmpeg"));
    let mut stage = Stage::new(fixture.loaded(), &surroundings, fixture.request());
    let size = [320, 180];
    let mut crew = CameraCrew::new(graphics.clone(), &loaded, size);
    stage.viewer.playback.seek(Duration::from_millis(4250));
    let scene = loaded.replay.scene(stage.viewer.playback.time);
    for camera in Camera::ALL {
        stage.viewer.camera = camera;
        stage.viewer.look_at(&scene, &loaded.replay);
        for (textures, glass_walls, models) in [(true, false, true), (false, true, false)] {
            stage.viewer.look.textures = textures;
            stage.viewer.look.glass_walls = glass_walls;
            stage.viewer.look.models = models;

            let pixels = crew
                .shoot(&loaded, &stage.viewer, Some(stage.viewer.talk))
                .expect("a picture");

            assert_eq!(pixels.len(), 320 * 180 * 4);

            let (pixels, _) = pixels.as_chunks::<4>();
            assert!(pixels.iter().any(|pixel| pixel != &pixels[0]));
        }
    }
    let mut screen = Screen::new(
        graphics,
        &loaded.geometry,
        &loaded.textures,
        loaded.models.as_ref(),
    );
    let shapes = super::portrait::Portrait {
        loaded: &loaded,
        viewer: &stage.viewer,
        scene: &scene,
    }
    .shapes(true);
    let mut draw = |size| {
        screen.draw(
            size,
            stage.viewer.view,
            (&shapes, &scene),
            stage.viewer.look,
        )
    };
    assert_eq!(draw([64, 64]), draw([128, 96]));
}

/// A user who gives up every question.
struct GivesUp;

impl FolderPicker for GivesUp {
    fn pick(&self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
        None
    }
}

/// Clicks the topmost of the widgets with this label, which is that of an open window.
fn click(harness: &mut Harness<'_, Stage>, label: &str) {
    harness
        .get_all_by_label(label)
        .last()
        .expect("a widget")
        .click();
    harness.run_steps(3);
}

/// Clicks again while the widget stays, as a single click can get lost on a slow machine.
#[cfg(unix)]
fn click_until_gone(harness: &mut Harness<'_, Stage>, label: &str) {
    for _ in 0..100 {
        if harness.query_all_by_label(label).next().is_none() {
            return;
        }
        click(harness, label);
        thread::sleep(Duration::from_millis(100));
    }
    panic!("{label} stayed");
}

fn export_demos(harness: &mut Harness<'_, Stage>) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    harness.run_steps(3);
    click(harness, "Choose folder and export…");
}

#[test]
#[cfg_attr(miri, ignore = "reads and writes files and draws a window")]
fn a_preview_saves_demos_and_keeps_those_that_exist() {
    let fixture = Fixture::new();
    let surroundings = fixture.surroundings(None, fixture.path("no-ffmpeg"));
    let mut harness = fixture.preview(&surroundings);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    harness.run_steps(3);
    click(&mut harness, "None");
    assert!(
        harness
            .query_by_label_contains("Choose at least one")
            .is_some()
    );
    click(&mut harness, "All");
    click(&mut harness, "Include team chat and tells");
    click(&mut harness, "Whole recording");
    click(&mut harness, "Cancel");
    assert!(
        harness
            .query_by_label("Include team chat and tells")
            .is_none()
    );

    export_demos(&mut harness);
    wait_for(&mut harness, "Saved demos: 4");
    export_demos(&mut harness);

    wait_for(&mut harness, "kept existing ones: 4");
}

#[test]
#[cfg_attr(miri, ignore = "reads and writes files and draws a window")]
fn demos_need_a_folder_that_can_be_written() {
    let fixture = Fixture::new();
    let mut surroundings = fixture.surroundings(None, fixture.path("no-ffmpeg"));
    surroundings.picker = Rc::new(GivesUp);
    let mut harness = fixture.preview(&surroundings);
    export_demos(&mut harness);
    assert!(
        harness
            .query_by_label("Choose folder and export…")
            .is_some()
    );

    surroundings.picker = Rc::new(Picks {
        folder: fixture.path("arena.json"),
        program: fixture.path("no-ffmpeg"),
    });
    let mut harness = fixture.preview(&surroundings);
    export_demos(&mut harness);

    wait_for(&mut harness, "arena.json");
}

#[test]
#[cfg_attr(miri, ignore = "draws a window")]
fn without_a_head_up_display_a_line_tells_about_the_followed_player() {
    let fixture = Fixture::new();
    let surroundings = fixture.surroundings(None, fixture.path("no-ffmpeg"));
    let mut harness = fixture.preview(&surroundings);
    let viewer = &mut harness.state_mut().viewer;
    viewer.hud.style = Style::Off;
    viewer.names = true;
    viewer.look.players_through_walls = false;
    viewer.look.glass_walls = false;

    for camera in Camera::ALL {
        harness.state_mut().viewer.camera = camera;
        for millis in [4250, 13_050] {
            show_at(&mut harness, millis);
        }
    }

    assert_eq!(harness.state().viewer.hud.style, Style::Off);
}

/// Opens the settings of a video and waits until the program that writes it is found.
#[cfg(unix)]
fn ask_for_a_video(harness: &mut Harness<'_, Stage>) {
    harness
        .state_mut()
        .viewer
        .playback
        .seek(Duration::from_secs(4));
    harness
        .state_mut()
        .viewer
        .section
        .begin_at(Duration::from_secs(4));
    harness
        .state_mut()
        .viewer
        .section
        .end_at(Duration::from_millis(4200));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    for _ in 0..500 {
        harness.step();
        let ready = harness
            .query_by_label("Choose folder and export…")
            .is_some_and(|button| !button.accesskit_node().is_disabled());
        if ready {
            harness.run_steps(12);
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("no program was found");
}

fn wait_for(harness: &mut Harness<'_, Stage>, text: &str) {
    for _ in 0..1000 {
        harness.step();
        if harness.query_by_label_contains(text).is_some() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("{text} did not appear");
}

#[cfg(unix)]
#[test]
#[cfg_attr(miri, ignore = "runs a program and draws with the graphics card")]
fn a_section_is_written_as_a_video_picture_by_picture() {
    let Some(graphics) = graphics() else {
        return;
    };
    let fixture = Fixture::new();
    let program = fixture.encoder("ffmpeg", "wc -c > \"$target\"");
    let surroundings = fixture.surroundings(Some(graphics), program);
    let mut harness = fixture.preview(&surroundings);
    ask_for_a_video(&mut harness);

    harness.get_by_label("Choose folder and export…").click();
    wait_for(&mut harness, "Saved ");

    let video = fs::read_dir(fixture.directory.path())
        .expect("readable")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_some_and(|ending| ending == "mp4"))
        .expect("a video");
    let [width, height] = [1280_u64, 720];
    let written: u64 = fs::read_to_string(video)
        .expect("read")
        .trim()
        .parse()
        .expect("a number");
    assert_eq!(written, 6 * width * height * 4);
}

#[cfg(unix)]
#[test]
#[cfg_attr(miri, ignore = "runs a program and draws with the graphics card")]
fn a_video_can_be_set_up_and_cancelled() {
    let Some(graphics) = graphics() else {
        return;
    };
    let fixture = Fixture::new();
    let program = fixture.encoder("ffmpeg", "cat > \"$target\"");
    let surroundings = fixture.surroundings(Some(graphics), program);
    let mut harness = fixture.preview(&surroundings);
    ask_for_a_video(&mut harness);
    for (list, choice) in [("Quality", "1080p, 60 fps"), ("Speed", "0.25×")] {
        if let Some(widget) = harness.query_all_by_label(list).last() {
            widget.click();
            harness.run_steps(3);
        }
        if let Some(widget) = harness.query_by_label(choice) {
            widget.click();
            harness.run_steps(3);
        }
    }
    click(&mut harness, "Whole recording");
    for label in ["Server messages in the picture", "Choose another…"] {
        if let Some(widget) = harness.query_by_label(label) {
            widget.click();
            harness.run_steps(3);
        }
    }
    wait_for(&mut harness, "Written by");

    click_until_gone(&mut harness, "Choose folder and export…");
    click_until_gone(&mut harness, "Cancel");

    wait_for(&mut harness, "the export was cancelled");
}

#[cfg(unix)]
#[test]
#[cfg_attr(miri, ignore = "runs a program and draws with the graphics card")]
fn a_program_that_gives_up_says_why() {
    let Some(graphics) = graphics() else {
        return;
    };
    let fixture = Fixture::new();
    let program = fixture.encoder("ffmpeg", "echo no space left >&2; exit 1");
    let surroundings = fixture.surroundings(Some(graphics), program);
    let mut harness = fixture.preview(&surroundings);
    ask_for_a_video(&mut harness);

    harness.get_by_label("Choose folder and export…").click();

    wait_for(&mut harness, "ffmpeg failed: no space left");
}
