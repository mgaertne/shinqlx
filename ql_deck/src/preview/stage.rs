//! A loaded recording on screen: controls, the list of players and the picture.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use core::time::Duration;

use eframe::egui;
use ql_sqx::scene::{Marker, MarkerKind, Scene};

use super::audio::{Clock, Ears, Heard, Listener, Silent, Speaker, SpeakerOpener};
use super::export::Finder;
use super::export_bar::ExportBar;
use super::load::{Loaded, Noted, PreviewRequest};
use super::moments::{self, Kind};
use super::panel::Surroundings;
use super::playback::SPEEDS;
use super::portrait::{self, Portrait};
use super::preferences::{Known, Preferences};
use super::roster::{self, Entry};
use super::screen::Screen;
use super::settings::{self, Place};
use super::timeline::{self, Bar};
use super::viewer::{Camera, Flight, LEAD, Viewer, Way};
use crate::console::colors;
use crate::shortcuts::{self, Action};
use crate::theme;

/// Degrees the view turns per point the pointer is dragged.
const TURN: f32 = 0.25;
/// How far below its button the window of the settings first appears.
const BELOW_THE_TEAMS: f32 = 150.0;
const SETTINGS_TITLE: &str = "Picture and sound";
const SETTINGS_SIZE: [f32; 2] = [360.0, 560.0];
const SKIP_SECONDS: f32 = 5.0;

pub(super) struct Stage {
    loaded: Arc<Loaded>,
    exporting: ExportBar,
    /// Why there is no sound device.
    speaker_problem: Option<String>,
    preferences: Preferences,
    known: Known,
    /// Why the view options cannot be kept for the next start.
    preferences_problem: Option<String>,
    pub(super) viewer: Viewer,
    screen: Option<Screen>,
    ears: Ears,
    open_speaker: SpeakerOpener,
    /// Opened when there is first something to hear.
    speaker: Option<Box<dyn Speaker>>,
    /// The moment the list was last scrolled to, so that the user can scroll it between two moments.
    scrolled_to: Option<usize>,
    /// Whether the user asked for another map folder.
    wants_folder: bool,
    /// Whether the window with the settings of picture and sound is there.
    adjusting: bool,
}

fn moment_color(visuals: &egui::Visuals, kind: Kind) -> egui::Color32 {
    kind.color().map_or_else(
        || visuals.text_color(),
        |color| {
            if visuals.dark_mode {
                color
            } else {
                colors::on_light(color)
            }
        },
    )
}

/// Which color on the time line stands for what; kills are told apart while a player is followed.
fn legend(ui: &mut egui::Ui, followed: bool, captured: bool) {
    let kills: &[(Kind, &str)] = if followed {
        &[(Kind::OwnKill, "Frag"), (Kind::OwnDeath, "Death")]
    } else {
        &[(Kind::Kill, "Frag")]
    };
    let entries = [(Kind::Match, "Match"), (Kind::Round, "Countdown")]
        .into_iter()
        .chain([(Kind::RoundEnd, "Round end")])
        .chain(captured.then_some((Kind::Capture, "Capture")))
        .chain(kills.iter().copied())
        .chain([
            (Kind::Request, "Request"),
            (Kind::Finding, "Finding"),
            (Kind::Suspicion, "Suspicious"),
        ]);
    for (kind, name) in entries {
        legend_entry(ui, timeline::mark_color(ui.visuals(), kind), name);
    }
}

/// Tells screen readers what a selection list chooses.
pub(super) fn named_choice(list: &egui::Response, name: &str) {
    list.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::ComboBox, true, name));
}

/// A mark with its name as one widget, so that a wrapping row does not tear them apart.
fn legend_entry(ui: &mut egui::Ui, color: egui::Color32, name: &str) {
    const MARK: f32 = 3.0;
    const GAP: f32 = 5.0;
    let weak = ui.visuals().weak_text_color();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = ui.painter().layout_no_wrap(name.into(), font, weak);
    let size = egui::vec2(MARK + GAP, 0.0) + text.size();
    let (area, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, name));
    let mark = egui::Rect::from_center_size(
        egui::pos2(area.left() + MARK / 2.0, area.center().y),
        egui::vec2(MARK, 12.0),
    );
    ui.painter().rect_filled(mark, 0.0, color);
    let at = egui::pos2(area.left() + MARK + GAP, area.top());
    ui.painter().galley(at, text, weak);
}

/// A line of the list of players; the followed one is framed, so that its color stays readable.
fn player_line(ui: &mut egui::Ui, entry: &Entry<'_>, followed: bool) -> bool {
    ui.horizontal(|ui| {
        let accent = ui.visuals().selection.stroke.color;
        let theme = egui::Theme::from_dark_mode(ui.visuals().dark_mode);
        let alive = entry.condition.is_some();
        let base = theme::name_color(entry.team, alive, theme);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let parts = colors::quake(entry.colored);
        let mut job = colors::job(&parts, &font, base, theme);
        for section in &mut job.sections {
            section.format.italics = !alive;
        }
        ui.visuals_mut().selection.bg_fill = theme::marked_fill(theme);
        let response = ui.selectable_label(followed, job);
        if followed {
            let frame = egui::Stroke::new(1.5, accent);
            ui.painter()
                .rect_stroke(response.rect, 2.0, frame, egui::StrokeKind::Outside);
        }
        ui.weak(portrait::state_of(entry.condition));
        response.clicked()
    })
    .inner
}

/// What the movement keys that are held ask for.
fn held(input: &egui::InputState) -> Flight {
    if input.modifiers.command || input.modifiers.alt {
        return Flight::default();
    }
    let axis = |ahead, back| {
        f32::from(i8::from(input.key_down(ahead))) - f32::from(i8::from(input.key_down(back)))
    };
    Flight {
        forward: axis(egui::Key::W, egui::Key::S),
        right: axis(egui::Key::D, egui::Key::A),
        up: axis(egui::Key::E, egui::Key::Q),
        fast: input.modifiers.shift,
    }
}

impl Stage {
    pub(super) fn new(
        loaded: Loaded,
        surroundings: &Surroundings,
        request: PreviewRequest,
    ) -> Self {
        let opening = moments::opening(loaded.replay.markers());
        let first = loaded.replay.scene(opening);
        let mut viewer = Viewer::new(loaded.replay.length(), &first, loaded.geometry.bounds());
        viewer.playback.seek(opening);
        let preferences = surroundings.preferences.clone();
        let mut known = Known::default();
        preferences.apply(&mut viewer, &mut known);
        let graphics = surroundings.graphics.as_ref();
        let screen = graphics.map(|state| {
            let models = loaded.models.as_ref();
            Screen::new(state.clone(), &loaded.geometry, &loaded.textures, models)
        });
        // What is missing is told in the settings, so they are shown right away.
        let adjusting = loaded.texture_problem.is_some()
            || loaded.model_problem.is_some()
            || loaded.sound_problem.is_some();
        Self {
            adjusting,
            loaded: Arc::new(loaded),
            exporting: ExportBar::new(
                request,
                graphics.cloned(),
                surroundings.picker.clone(),
                Finder {
                    settings: surroundings.places.settings.clone(),
                },
            ),
            speaker_problem: None,
            preferences,
            known,
            preferences_problem: None,
            viewer,
            screen,
            ears: Ears::default(),
            open_speaker: surroundings.speaker,
            speaker: None,
            scrolled_to: None,
            wants_folder: false,
        }
    }

    /// Whether the user asked for another map folder since the last call.
    pub(super) fn take_folder_request(&mut self) -> bool {
        core::mem::take(&mut self.wants_folder)
    }

    /// Plays what began to sound since the last picture.
    fn listen(&mut self) {
        let listener = Listener {
            view: self.viewer.view,
            companion: self.viewer.with(),
        };
        let clock = Clock {
            time: self.viewer.playback.time,
            playing: self.viewer.playback.playing && self.viewer.sound,
            speed: self.viewer.playback.speed,
        };
        let score = self.loaded.score(self.viewer.announcer);
        match self.ears.follow(score, listener, clock) {
            Heard::Silence => {
                if let Some(speaker) = &mut self.speaker {
                    speaker.silence();
                }
            }
            Heard::Sounds { voices, hums }
                if voices.is_empty() && hums.is_empty() && self.speaker.is_none() => {}
            Heard::Sounds { voices, hums } => {
                let speaker = self.speaker.get_or_insert_with(|| {
                    (self.open_speaker)().unwrap_or_else(|error| {
                        self.speaker_problem = Some(format!("No sound: {error}"));
                        Box::new(Silent)
                    })
                });
                for voice in &voices {
                    speaker.play(voice, self.viewer.volume);
                }
                speaker.hum(&hums, self.viewer.volume);
            }
        }
    }

    fn scene(&self) -> Scene {
        self.loaded.replay.scene(self.viewer.playback.time)
    }

    pub(super) fn handle_keys(&mut self, context: &egui::Context) {
        if self.exporting.is_asking() {
            return;
        }
        self.preferences.apply(&mut self.viewer, &mut self.known);
        if self.adjusting
            && context
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.adjusting = false;
        }
        // A marked widget keeps the keys that work on it.
        let free = context.memory(|memory| memory.focused().is_none());
        let pressed = |action| shortcuts::pressed(context, action);
        let loaded = &*self.loaded;
        let viewer = &mut self.viewer;
        playback_keys(viewer, loaded, free, &pressed);
        note_jump_keys(viewer, loaded, &pressed);
        camera_keys(viewer, loaded, free, &pressed);
        display_keys(viewer, &pressed);
        if pressed(Action::Settings) {
            self.adjusting ^= true;
        }
        if pressed(Action::SectionBegin) {
            viewer.section.begin_at(viewer.playback.time);
        }
        if pressed(Action::SectionEnd) {
            viewer.section.end_at(viewer.playback.time);
        }
        if pressed(Action::Export) {
            self.exporting.ask(viewer, context);
        }
    }

    /// Shares the options once the user has let go of what changes them.
    fn remember_options(&mut self, context: &egui::Context) {
        if context.input(|input| input.pointer.any_down()) {
            return;
        }
        if let Err(error) = self.preferences.remember(&self.viewer, &mut self.known) {
            self.preferences_problem = Some(format!("The options are not remembered: {error}"));
        }
    }

    pub(super) fn draw(&mut self, ui: &mut egui::Ui) {
        self.preferences.apply(&mut self.viewer, &mut self.known);
        let passed = Duration::from_secs_f32(ui.input(|input| input.stable_dt).max(0.0));
        self.viewer.playback.advance(passed);
        if self.viewer.skip_pauses {
            self.viewer.playback.skip_pause(self.loaded.replay.pauses());
        }
        if self.viewer.playback.playing {
            ui.ctx().request_repaint();
        }
        self.listen();
        egui::Panel::bottom("controls").show(ui, |ui| self.controls(ui));
        egui::Panel::right("players")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| {
                egui::Panel::top("watching")
                    .resizable(true)
                    .default_size(360.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("watching")
                            .auto_shrink(false)
                            .show(ui, |ui| self.side(ui));
                    });
                egui::CentralPanel::default().show(ui, |ui| self.moment_list(ui));
            });
        egui::Panel::bottom("talk")
            .resizable(true)
            .default_size(150.0)
            .show(ui, |ui| {
                let followed = self.viewer.watched();
                self.viewer.talk.show(
                    ui,
                    self.loaded.replay.messages(),
                    self.viewer.playback.time,
                    followed,
                );
            });
        egui::CentralPanel::default().show(ui, |ui| self.picture(ui, passed));
        self.remember_options(ui.ctx());
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let playback = self.viewer.playback;
        let moments = self.viewer.choice.moments(
            self.loaded.replay.markers(),
            &self.loaded.notes,
            self.viewer.watched(),
        );
        let section = self.viewer.section;
        let section = section.is_marked().then(|| section.within(playback.length));
        let rounds = moments::rounds(self.loaded.replay.markers(), playback.length);
        let bar = Bar {
            time: playback.time,
            length: playback.length,
            rounds: &rounds,
            pauses: self.loaded.replay.pauses(),
            moments: &moments,
            section,
        };
        if let Some(time) = bar.show(ui) {
            self.viewer.playback.seek(time);
        }
        ui.horizontal_wrapped(|ui| {
            let title = if playback.playing { "Pause" } else { "Play" };
            if hinted(ui.button(title), Action::Play).clicked() {
                self.viewer.playback.toggle();
            }
            ui.monospace(format!(
                "{} / {}",
                timeline::clock(playback.time),
                timeline::clock(playback.length)
            ));
            let speed = egui::ComboBox::from_id_salt("speed")
                .selected_text(format!("{}×", playback.speed))
                .width(60.0)
                .show_ui(ui, |ui| {
                    for speed in SPEEDS {
                        ui.selectable_value(
                            &mut self.viewer.playback.speed,
                            speed,
                            format!("{speed}×"),
                        );
                    }
                });
            named_choice(&speed.response, "Speed");
            if !self.loaded.replay.pauses().is_empty() {
                ui.checkbox(&mut self.viewer.skip_pauses, "Skip pauses")
                    .on_hover_text("Playing jumps over timeouts and pauses");
            }
            let markers = self.loaded.replay.markers();
            let previous = ui.button("Previous countdown");
            if hinted(previous, Action::PreviousCountdown).clicked() {
                self.viewer.jump_to_countdown(markers, Way::Back);
            }
            if hinted(ui.button("Next countdown"), Action::NextCountdown).clicked() {
                self.viewer.jump_to_countdown(markers, Way::Ahead);
            }
            if hinted(ui.button("Previous kill"), Action::PreviousKill).clicked() {
                self.viewer.jump_to_kill(markers, Way::Back);
            }
            if hinted(ui.button("Next kill"), Action::NextKill).clicked() {
                self.viewer.jump_to_kill(markers, Way::Ahead);
            }
            ui.separator();
            legend(ui, self.viewer.watched().is_some(), self.captured());
        });
        self.exporting.show(ui, &self.loaded, &mut self.viewer);
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        ui.strong("Camera");
        ui.horizontal_wrapped(|ui| {
            for camera in Camera::ALL {
                let choice = ui.selectable_value(&mut self.viewer.camera, camera, camera.title());
                hinted(choice, Action::NextCamera);
            }
        });
        let button = ui.toggle_value(&mut self.adjusting, "Picture and sound…");
        let button = hinted(button, Action::Settings);
        if let Some(problem) = &self.speaker_problem {
            ui.weak(problem);
        }
        self.settings_window(ui.ctx(), button.rect);
        ui.separator();
        self.player_list(ui);
    }

    /// The settings in a window of their own, which can be moved beside that of the program. Where
    /// the system allows no further window, it floats inside, first to the left of its button and low
    /// enough to leave the status of the teams free.
    fn settings_window(&mut self, context: &egui::Context, button: egui::Rect) {
        if !self.adjusting {
            return;
        }
        if context.embed_viewports() {
            let mut open = true;
            egui::Window::new(SETTINGS_TITLE)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .pivot(egui::Align2::RIGHT_TOP)
                .default_pos(button.left_top() + egui::vec2(-24.0, BELOW_THE_TEAMS))
                .show(context, |ui| self.settings(ui));
            self.adjusting &= open;
            return;
        }
        let window = egui::ViewportBuilder::default()
            .with_title(SETTINGS_TITLE)
            .with_inner_size(SETTINGS_SIZE);
        let id = egui::ViewportId::from_hash_of(SETTINGS_TITLE);
        context.show_viewport_immediate(id, window, |ui, _| {
            // Keys pressed in this window do not reach the one of the program.
            self.handle_keys(ui.ctx());
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::both().show(ui, |ui| self.settings(ui));
            });
            if ui.input(|input| input.viewport().close_requested()) {
                self.adjusting = false;
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let place = Place::Preview(&mut self.wants_folder);
        settings::show(ui, &self.loaded, &mut self.viewer, place);
        if let Some(problem) = &self.preferences_problem {
            ui.weak(problem);
        }
    }

    fn player_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Players");
            let order = &mut self.viewer.order;
            ui.checkbox(&mut order.teams, "By team")
                .on_hover_text("Red before blue");
            ui.checkbox(&mut order.alive_first, "Alive first");
        });
        let scene = self.scene();
        let entries = roster::roster(&scene, self.viewer.order);
        for entry in &entries {
            let followed = self.viewer.followed == Some(entry.client);
            if player_line(ui, entry, followed) {
                self.viewer.follow(entry.client);
            }
        }
        if entries.is_empty() {
            ui.weak("Nobody is playing.");
        }
    }

    /// Whether a flag was ever brought home.
    fn captured(&self) -> bool {
        let captures = |marker: &Marker| matches!(marker.kind, MarkerKind::FlagCapture { .. });
        self.loaded.replay.markers().iter().any(captures)
    }

    /// The moments of the time line as a list, which follows the time of the recording.
    fn moment_list(&mut self, ui: &mut egui::Ui) {
        let captured = self.captured();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Moments");
            let choice = &mut self.viewer.choice;
            ui.checkbox(&mut choice.rounds, "Rounds");
            ui.checkbox(&mut choice.kills, "Kills");
            if captured {
                ui.checkbox(&mut choice.captures, "Captures");
            }
            ui.checkbox(&mut choice.requests, "Requests");
            ui.checkbox(&mut choice.findings, "Findings")
                .on_hover_text("What the review of the server noted for the admins");
        });
        let moments = self.viewer.choice.moments(
            self.loaded.replay.markers(),
            &self.loaded.notes,
            self.viewer.watched(),
        );
        if moments.is_empty() {
            ui.weak("Nothing to jump to.");
            return;
        }
        // Rows of exactly this height, so that the list can be scrolled to one that is not drawn.
        ui.spacing_mut().button_padding.y = 0.0;
        let height = ui.spacing().interact_size.y;
        let pitch = height + ui.spacing().item_spacing.y;
        let list = egui::ScrollArea::vertical()
            .id_salt("moments")
            .animated(false)
            .auto_shrink(false);
        let current = moments::current(&moments, self.viewer.playback.time);
        let scroll_to = current.filter(|_| current != self.scrolled_to);
        self.scrolled_to = current;
        let mut chosen = None;
        list.show_rows(ui, height, moments.len(), |ui, shown| {
            if let Some(position) = scroll_to {
                let top = ui.max_rect().top() + (position as f32 - shown.start as f32) * pitch;
                let row = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + height);
                ui.scroll_to_rect(row, Some(egui::Align::Center));
            }
            for position in shown {
                let Some(moment) = moments.get(position) else {
                    continue;
                };
                let color = moment_color(ui.visuals(), moment.kind);
                let text = format!("{:>6}  {}", timeline::clock(moment.at), moment.text());
                let text = egui::RichText::new(text).color(color);
                let row = egui::Button::selectable(current == Some(position), text).truncate();
                if ui.add(row).clicked() {
                    chosen = Some(moment.target());
                }
            }
        });
        if let Some(time) = chosen {
            self.viewer.playback.seek(time);
        }
    }

    fn picture(&mut self, ui: &mut egui::Ui, passed: Duration) {
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, egui::Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, "Preview picture")
        });
        if response.clicked() || response.drag_started() {
            ui.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        }
        let scene = self.scene();
        self.viewer.look_at(&scene, &self.loaded.replay);
        let drag = response.drag_delta();
        if drag != egui::Vec2::ZERO {
            self.viewer.turn(drag.x * TURN, drag.y * TURN);
        }
        if !ui.ctx().egui_wants_keyboard_input() && !self.exporting.is_asking() {
            let flight = ui.input(held);
            if flight != Flight::default() {
                // The first frame after a pause would count the whole pause.
                self.viewer
                    .fly(flight, passed.min(Duration::from_millis(50)));
                ui.ctx().request_repaint();
            }
        }
        let portrait = Portrait {
            loaded: &self.loaded,
            viewer: &self.viewer,
            scene: &scene,
        };
        if let Some(screen) = &mut self.screen {
            let shapes = portrait.shapes(screen.shows_textures(self.viewer.look));
            let pixels = area.size() * ui.ctx().pixels_per_point();
            let size = [pixels.x.round() as u32, pixels.y.round() as u32];
            let drawn = (&shapes, &scene);
            let texture = screen.draw(size, self.viewer.view, drawn, self.viewer.look);
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter()
                .image(texture, area, whole, egui::Color32::WHITE);
        } else {
            ui.painter().text(
                area.center_top(),
                egui::Align2::CENTER_TOP,
                "This window has no graphics support for the preview.",
                egui::FontId::default(),
                ui.visuals().weak_text_color(),
            );
        }
        portrait.overlay(&ui.painter_at(area), area);
    }
}

/// The keys for the time line: play, jumps to kills and countdowns, skips, single frames and speed.
fn playback_keys(
    viewer: &mut Viewer,
    loaded: &Loaded,
    free: bool,
    pressed: &impl Fn(Action) -> bool,
) {
    let replay = &loaded.replay;
    if free {
        if pressed(Action::Play) {
            viewer.playback.toggle();
        }
        // The jumps come first: their keys with Shift would also skip.
        if pressed(Action::PreviousKill) {
            viewer.jump_to_kill(replay.markers(), Way::Back);
        }
        if pressed(Action::NextKill) {
            viewer.jump_to_kill(replay.markers(), Way::Ahead);
        }
        if pressed(Action::PreviousCountdown) {
            viewer.jump_to_countdown(replay.markers(), Way::Back);
        }
        if pressed(Action::NextCountdown) {
            viewer.jump_to_countdown(replay.markers(), Way::Ahead);
        }
        if pressed(Action::SkipBack) {
            viewer.playback.skip(-SKIP_SECONDS);
        }
        if pressed(Action::SkipAhead) {
            viewer.playback.skip(SKIP_SECONDS);
        }
    }
    for (action, steps) in [(Action::FrameBack, -1), (Action::FrameAhead, 1)] {
        if pressed(action) {
            viewer.playback.playing = false;
            viewer
                .playback
                .seek(replay.step(viewer.playback.time, steps));
        }
    }
    if pressed(Action::Slower) {
        viewer.playback.slower();
    }
    if pressed(Action::Faster) {
        viewer.playback.faster();
    }
}

/// The keys that jump to the previous or next request, or to a finding.
fn note_jump_keys(viewer: &mut Viewer, loaded: &Loaded, pressed: &impl Fn(Action) -> bool) {
    for (action, way, requests) in [
        (Action::PreviousRequest, Way::Back, true),
        (Action::NextRequest, Way::Ahead, true),
        (Action::PreviousFinding, Way::Back, false),
        (Action::NextFinding, Way::Ahead, false),
    ] {
        if pressed(action) {
            let places = loaded
                .notes
                .iter()
                .filter(|note| (note.noted == Noted::Request) == requests)
                .map(|note| note.at.saturating_sub(LEAD));
            viewer.jump(places, way);
        }
    }
}

/// The keys that change whose view the picture shows.
fn camera_keys(
    viewer: &mut Viewer,
    loaded: &Loaded,
    free: bool,
    pressed: &impl Fn(Action) -> bool,
) {
    if free {
        for (action, way) in [
            (Action::PreviousPlayer, Way::Back),
            (Action::NextPlayer, Way::Ahead),
        ] {
            if pressed(action) {
                let scene = loaded.replay.scene(viewer.playback.time);
                viewer.follow_neighbor(&scene, way);
            }
        }
    }
    if pressed(Action::NextCamera) {
        viewer.next_camera();
    }
}

/// The keys that switch what the picture and the sound show.
fn display_keys(viewer: &mut Viewer, pressed: &impl Fn(Action) -> bool) {
    if pressed(Action::GlassWalls) {
        viewer.look.glass_walls ^= true;
    }
    if pressed(Action::PlayersThroughWalls) {
        viewer.look.players_through_walls ^= true;
    }
    if pressed(Action::Textures) {
        viewer.look.textures ^= true;
    }
    if pressed(Action::Models) {
        viewer.look.models ^= true;
    }
    if pressed(Action::Sound) {
        viewer.sound ^= true;
    }
    if pressed(Action::Names) {
        viewer.names ^= true;
    }
    if pressed(Action::ViewDirections) {
        viewer.view_directions ^= true;
    }
    if pressed(Action::TeamWeapons) {
        viewer.team_weapons ^= true;
        viewer.team_status |= viewer.team_weapons;
    }
    if pressed(Action::TeamStatus) {
        viewer.team_status ^= true;
    }
    // Comes first: its key with Shift would also switch the killer.
    if pressed(Action::FollowLiving) {
        viewer.follow_living ^= true;
        viewer.follow_killer |= viewer.follow_living;
    }
    if pressed(Action::FollowKiller) {
        viewer.follow_killer ^= true;
    }
    if pressed(Action::Hud) {
        viewer.hud.style = viewer.hud.style.next();
    }
}

/// Tells the keys of an action when the pointer rests on its widget.
fn hinted(response: egui::Response, action: Action) -> egui::Response {
    let keys = shortcuts::keys(&response.ctx, action);
    response.on_hover_text(keys)
}
