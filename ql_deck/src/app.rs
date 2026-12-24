//! The window and its tabs.

mod start;
mod tab_bar;
mod tabs;

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::sync::Arc;
use alloc::vec::Vec;

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use ql_zmq::servers::Interface;

use self::tab_bar::Choice;
use self::tabs::{Content, Tabs};
use super::connect::{ConnectWindow, Request};
use super::connections::{Connections, Kind, Target, ZmqTarget};
use super::console::ConsolePanel;
use super::demos::{DemosPanel, RecordingSource};
use super::dialogs::FolderPicker;
use super::preview::{
    MapPlaces, Preferences, PreviewPanel, PreviewRequest, Surroundings, loudspeaker, silent,
};
use super::shortcuts::{self, Action, Scope};
use super::theme;

/// The window of QL Deck.
pub struct App {
    picker: Rc<dyn FolderPicker>,
    tabs: Tabs,
    connect: ConnectWindow,
    surroundings: Surroundings,
    help: bool,
    themed: bool,
    /// The saved servers of the start page, `None` while they have to be read again.
    servers: Option<Vec<start::Server>>,
    /// The serial of the tab that was last scrolled into view.
    revealed: Option<u64>,
}

fn empty_demos(picker: &Rc<dyn FolderPicker>) -> Content {
    Content::Demos(Box::new(DemosPanel::new(Rc::clone(picker))))
}

impl App {
    /// A window that shows nothing yet.
    pub fn new(picker: Box<dyn FolderPicker>, connections: Connections) -> Self {
        let picker: Rc<dyn FolderPicker> = Rc::from(picker);
        Self {
            tabs: Tabs::new(empty_demos(&picker)),
            surroundings: Surroundings {
                places: MapPlaces::default(),
                graphics: None,
                picker: Rc::clone(&picker),
                speaker: silent,
                preferences: Preferences::default(),
            },
            picker,
            connect: ConnectWindow::new(connections),
            help: false,
            themed: false,
            servers: None,
            revealed: None,
        }
    }

    /// Takes maps for previews from these places, which also remember how previews look.
    pub fn with_maps(mut self, places: MapPlaces) -> Self {
        self.surroundings.preferences = Preferences::of(places.settings.clone());
        self.surroundings.places = places;
        self
    }

    /// Draws previews with the graphics card of the window.
    pub fn with_graphics(mut self, graphics: RenderState) -> Self {
        self.surroundings.graphics = Some(graphics);
        self
    }

    /// Lets previews be heard on the sound device of this machine.
    pub fn with_sound(mut self) -> Self {
        self.surroundings.speaker = loudspeaker;
        self
    }

    /// Shows the recordings of a source.
    pub fn open(&mut self, source: Arc<dyn RecordingSource>, context: &egui::Context) {
        let position = self.demos_tab(|_| false);
        self.tabs.show(position);
        if let Content::Demos(demos) = &mut self.tabs.current().content {
            demos.open(source, context);
        }
    }

    /// The position of the demos tab that `wanted` picks, else of an empty one, which is added if there is
    /// none.
    fn demos_tab(&mut self, wanted: impl Fn(&DemosPanel) -> bool) -> usize {
        let demos_that = |fits: &dyn Fn(&DemosPanel) -> bool| {
            self.tabs
                .position(|content| matches!(content, Content::Demos(demos) if fits(demos)))
        };
        demos_that(&wanted)
            .or_else(|| demos_that(&DemosPanel::is_empty))
            .unwrap_or_else(|| self.tabs.push(empty_demos(&self.picker)))
    }

    /// Handles the keyboard and draws the window.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        if !core::mem::replace(&mut self.themed, true) {
            theme::apply(ui.ctx());
        }
        self.poll(ui.ctx());
        self.handle_keys(ui.ctx());
        egui::Panel::top("areas").show(ui, |ui| self.tab_row(ui));
        let tab = self.tabs.current();
        let serial = tab.serial;
        if matches!(&tab.content, Content::Demos(demos) if demos.shows_nothing_yet()) {
            self.start_page(ui);
        } else {
            ui.push_id(serial, |ui| match &mut self.tabs.current().content {
                Content::Demos(demos) => demos.draw(ui),
                Content::Console(console) => console.draw(ui),
                Content::Preview(preview) => preview.draw(ui),
            });
        }
        if let Content::Demos(demos) = &mut self.tabs.current().content
            && let Some(request) = demos.take_preview()
        {
            self.open_preview(request, ui.ctx());
        }
        if let Some(request) = self.connect.show(ui.ctx()) {
            self.connect_to(request, ui.ctx());
        }
        if self.connect.is_open() {
            // Saving and deleting change what the start page offers.
            self.servers = None;
        }
        let scope = self.scope();
        let content = ui.ctx().content_rect();
        egui::Window::new("Keyboard shortcuts")
            .open(&mut self.help)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(content.center())
            .show(ui.ctx(), |ui| {
                let height = content.height() - 100.0;
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .show(ui, |ui| shortcuts::overview(ui, scope));
            });
    }

    /// Where the keys of the shown tab work.
    fn scope(&mut self) -> Scope {
        match &self.tabs.current().content {
            Content::Demos(_) => Scope::Demos,
            Content::Console(_) => Scope::Console,
            Content::Preview(_) => Scope::Preview,
        }
    }

    fn start_page(&mut self, ui: &mut egui::Ui) {
        let connections = self.connect.connections();
        let servers = self
            .servers
            .get_or_insert_with(|| start::servers(connections));
        let choice = egui::CentralPanel::default()
            .show(ui, |ui| start::draw(ui, servers, connections))
            .inner;
        match choice {
            Some(start::Choice::OpenFolder) => {
                if let Content::Demos(demos) = &mut self.tabs.current().content {
                    demos.open_folder(ui.ctx());
                }
            }
            Some(start::Choice::Connect) => self.open_connect_window(),
            Some(start::Choice::Server(request)) => self.connect_to(request, ui.ctx()),
            None => {}
        }
    }

    /// Takes over what the consoles received.
    fn poll(&mut self, context: &egui::Context) {
        for content in self.tabs.contents() {
            if let Content::Console(console) = content {
                console.poll(context);
            }
        }
    }

    /// Whether the shown tab is more than the empty one that always stays.
    fn closable(&mut self) -> bool {
        self.tabs.len() > 1
            || !matches!(&self.tabs.current().content, Content::Demos(demos) if demos.is_empty())
    }

    fn tab_row(&mut self, ui: &mut egui::Ui) {
        let closable = self.closable();
        let serial = self.tabs.current().serial;
        let reveal = self.revealed.replace(serial) != Some(serial);
        let mut choice = None;
        // The buttons stay at the right; the tabs scroll in what is left.
        let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, |ui| {
            let keys = shortcuts::keys(ui.ctx(), Action::Help);
            if ui.button("Shortcuts").on_hover_text(keys).clicked() {
                self.help = !self.help;
            }
            let keys = shortcuts::keys(ui.ctx(), Action::NewTab);
            if ui.button("New tab").on_hover_text(keys).clicked() {
                self.new_tab();
            }
            let keys = shortcuts::keys(ui.ctx(), Action::Connect);
            if ui.button("Connect…").on_hover_text(keys).clicked() {
                self.open_connect_window();
            }
            ui.separator();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("tabs")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            choice = tab_bar::draw(
                                ui,
                                &self.tabs,
                                tab_bar::Options { closable, reveal },
                            );
                        });
                    });
            });
        });
        match choice {
            Some(Choice::Show(position)) => self.tabs.show(position),
            Some(Choice::Close(position)) => self.close(position),
            Some(Choice::Move { from, before }) => self.tabs.move_before(from, before),
            None => {}
        }
    }

    fn new_tab(&mut self) {
        let position = self.tabs.push(empty_demos(&self.picker));
        self.tabs.show(position);
    }

    /// Removes a tab, which ends the connection of a console.
    fn close(&mut self, position: usize) {
        self.tabs.close(position, || empty_demos(&self.picker));
    }

    fn open_connect_window(&mut self) {
        let kind = match &self.tabs.current().content {
            Content::Demos(_) | Content::Preview(_) => Kind::Recordings,
            Content::Console(console) => match console.interface() {
                Interface::Rcon => Kind::Rcon,
                Interface::Stats => Kind::Stats,
            },
        };
        self.connect.open(kind);
    }

    fn connect_to(&mut self, request: Request, context: &egui::Context) {
        match request.target {
            Target::Recordings(target) => {
                let position = self.demos_tab(|demos| demos.is_of(&target));
                self.tabs.show(position);
                if let Content::Demos(demos) = &mut self.tabs.current().content {
                    demos.connect_to(&request.name, target, context);
                }
            }
            Target::Rcon(target) => {
                self.open_console(&request.name, Interface::Rcon, target);
            }
            Target::Stats(target) => {
                self.open_console(&request.name, Interface::Stats, target);
            }
        }
    }

    /// Shows the preview of a recording, loading it if there is none yet.
    fn open_preview(&mut self, request: PreviewRequest, context: &egui::Context) {
        let existing = self.tabs.position(
            |content| matches!(content, Content::Preview(preview) if preview.is_of(&request)),
        );
        let position = existing.unwrap_or_else(|| {
            let preview = PreviewPanel::open(request, self.surroundings.clone(), context);
            self.tabs.push(Content::Preview(Box::new(preview)))
        });
        self.tabs.show(position);
    }

    /// Shows the console of a server, connecting if there is none yet.
    fn open_console(&mut self, name: &str, interface: Interface, target: ZmqTarget) {
        let existing = self.tabs.position(|content| {
            matches!(content, Content::Console(console) if console.is_of(interface, &target))
        });
        let position = existing.unwrap_or_else(|| {
            let kind = match interface {
                Interface::Rcon => "rcon",
                Interface::Stats => "stats",
            };
            let completion = self.connect.connections().completion_files(name, &target);
            let console = ConsolePanel::connect(
                alloc::format!("{kind}: {name}"),
                interface,
                target,
                completion,
            );
            self.tabs.push(Content::Console(Box::new(console)))
        });
        self.tabs.show(position);
    }

    fn handle_keys(&mut self, context: &egui::Context) {
        if shortcuts::pressed(context, Action::Quit) {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if shortcuts::pressed(context, Action::Help) {
            self.help = !self.help;
        }
        if self.help {
            if context
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.help = false;
            }
        } else if !self.connect.is_open() {
            self.handle_tab_keys(context);
        }
    }

    fn handle_tab_keys(&mut self, context: &egui::Context) {
        if shortcuts::pressed(context, Action::Connect) {
            self.open_connect_window();
            return;
        }
        let (shown, count) = (self.tabs.shown(), self.tabs.len());
        // The moves come first: their keys with Shift would also change the tab.
        if shortcuts::pressed(context, Action::MoveTabLeft) {
            self.tabs.move_before(shown, shown.saturating_sub(1));
        }
        if shortcuts::pressed(context, Action::MoveTabRight) {
            self.tabs.move_before(shown, shown + 2);
        }
        if shortcuts::pressed(context, Action::NextTab) {
            self.tabs.show((shown + 1) % count);
        }
        if shortcuts::pressed(context, Action::PreviousTab) {
            self.tabs.show((shown + count - 1) % count);
        }
        if shortcuts::pressed(context, Action::NewTab) {
            self.new_tab();
        }
        if shortcuts::pressed(context, Action::CloseTab) {
            self.close(self.tabs.shown());
        }
        match &mut self.tabs.current().content {
            Content::Demos(demos) => demos.handle_keys(context),
            Content::Console(console) => console.handle_keys(context),
            Content::Preview(preview) => preview.handle_keys(context),
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(context);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

#[cfg(test)]
mod app_tests {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;
    use std::path::{Path, PathBuf};

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::connections::SshTarget;
    use crate::demos::{Description, LocalFolder, Recording};

    struct Nothing;

    impl FolderPicker for Nothing {
        fn pick(&self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
            None
        }
    }

    fn window() -> Harness<'static, App> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            .build_ui_state(
                |ui, app: &mut App| app.draw(ui),
                App::new(Box::new(Nothing), Connections::default()),
            );
        harness.step();
        harness
    }

    #[rstest]
    #[case::help(egui::Modifiers::NONE, egui::Key::F1, "Keyboard shortcuts")]
    #[case::connect(egui::Modifiers::COMMAND, egui::Key::K, "Connect to a server")]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn windows_are_opened_and_closed_with_the_keyboard(
        #[case] modifiers: egui::Modifiers,
        #[case] key: egui::Key,
        #[case] title: &str,
    ) {
        let mut harness = window();

        harness.key_press_modifiers(modifiers, key);
        harness.run();
        assert!(harness.query_by_label(title).is_some());
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label(title).is_none());
    }

    fn connect(harness: &mut Harness<'_, App>, name: &str, interface: Interface, port: u16) {
        let target = ZmqTarget {
            host: format!("tcp://127.0.0.1:{port}"),
            password: String::new(),
        };
        harness.state_mut().open_console(name, interface, target);
        harness.step();
        harness.step();
    }

    fn connect_recordings(harness: &mut Harness<'_, App>, name: &str, host: &str) {
        let target = Target::Recordings(SshTarget {
            host: host.into(),
            recordings: "demos".into(),
            ..SshTarget::default()
        });
        let request = Request {
            name: name.into(),
            target,
        };
        let context = harness.ctx.clone();
        harness.state_mut().connect_to(request, &context);
        harness.step();
        harness.step();
    }

    fn titles(harness: &Harness<'_, App>) -> Vec<String> {
        harness
            .state()
            .tabs
            .titles()
            .into_iter()
            .map(|(_, title)| title)
            .collect()
    }

    fn press(harness: &mut Harness<'_, App>, modifiers: egui::Modifiers, key: egui::Key) {
        harness.key_press_modifiers(modifiers, key);
        harness.step();
        harness.step();
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn every_connection_has_a_tab_of_its_own() {
        let mut harness = window();

        connect(&mut harness, "arena", Interface::Rcon, 1);
        connect(&mut harness, "arena", Interface::Rcon, 2);
        connect(&mut harness, "arena", Interface::Stats, 1);
        connect(&mut harness, "arena", Interface::Rcon, 1);

        assert_eq!(
            titles(&harness),
            ["Demos", "rcon: arena", "rcon: arena (2)", "stats: arena"]
        );
        assert_eq!(harness.state().tabs.shown(), 1);
        for title in ["Demos", "rcon: arena (2)", "stats: arena"] {
            assert!(harness.query_by_label(title).is_some(), "{title}");
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn every_server_with_recordings_has_a_tab_of_its_own() {
        let mut harness = window();

        connect_recordings(&mut harness, "crimson-arena", "arena.invalid");
        connect_recordings(&mut harness, "amber-keep", "keep.invalid");
        connect_recordings(&mut harness, "crimson-arena", "arena.invalid");

        assert_eq!(
            titles(&harness),
            ["demos: crimson-arena", "demos: amber-keep"]
        );
        assert_eq!(harness.state().tabs.shown(), 0);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn every_recording_is_previewed_in_one_tab() {
        let mut harness = window();
        let context = harness.ctx.clone();
        let preview = |harness: &mut Harness<'_, App>, name: &str| {
            let request = PreviewRequest {
                source: Arc::new(LocalFolder::new(PathBuf::from("recordings"))),
                recording: Recording {
                    name: name.into(),
                    bytes: 0,
                    description: Description::Missing,
                },
                server: None,
            };
            harness.state_mut().open_preview(request, &context);
            harness.step();
        };

        for name in ["first.dm_sqx", "second.dm_sqx", "first.dm_sqx"] {
            preview(&mut harness, name);
        }

        assert_eq!(
            titles(&harness),
            ["Demos", "preview: first", "preview: second"]
        );
        assert_eq!(harness.state().tabs.shown(), 1);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_folder_takes_an_empty_tab_or_a_new_one() {
        let mut harness = window();
        let context = harness.ctx.clone();
        let open = |harness: &mut Harness<'_, App>| {
            let folder = LocalFolder::new(PathBuf::from("recordings"));
            harness.state_mut().open(Arc::new(folder), &context);
            harness.step();
        };

        open(&mut harness);
        open(&mut harness);
        assert_eq!(
            titles(&harness),
            ["demos: recordings", "demos: recordings (2)"]
        );
        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::N);
        open(&mut harness);

        assert_eq!(titles(&harness).len(), 3);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn tabs_are_changed_and_closed_with_the_keyboard() {
        let mut harness = window();
        connect(&mut harness, "arena", Interface::Rcon, 1);
        connect(&mut harness, "arena", Interface::Stats, 1);
        let mut command = |key| {
            press(&mut harness, egui::Modifiers::COMMAND, key);
            (harness.state().tabs.shown(), harness.state().tabs.len())
        };

        assert_eq!(command(egui::Key::PageDown), (0, 3));
        assert_eq!(command(egui::Key::PageUp), (2, 3));
        assert_eq!(command(egui::Key::W), (1, 2));
        assert_eq!(command(egui::Key::W), (0, 1));
        assert_eq!(command(egui::Key::W), (0, 1));
        assert_eq!(titles(&harness), ["Demos"]);
    }

    fn three_tabs() -> Harness<'static, App> {
        let mut harness = window();
        connect(&mut harness, "arena", Interface::Rcon, 1);
        connect(&mut harness, "arena", Interface::Stats, 1);
        harness
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn the_shown_tab_is_moved_with_the_keyboard() {
        let mut harness = three_tabs();
        let both = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);

        press(&mut harness, both, egui::Key::PageUp);
        assert_eq!(titles(&harness), ["Demos", "stats: arena", "rcon: arena"]);
        assert_eq!(harness.state().tabs.shown(), 1);
        press(&mut harness, both, egui::Key::PageUp);
        press(&mut harness, both, egui::Key::PageUp);
        assert_eq!(titles(&harness), ["stats: arena", "Demos", "rcon: arena"]);
        press(&mut harness, both, egui::Key::PageDown);
        press(&mut harness, both, egui::Key::PageDown);
        press(&mut harness, both, egui::Key::PageDown);

        assert_eq!(titles(&harness), ["Demos", "rcon: arena", "stats: arena"]);
        assert_eq!(harness.state().tabs.shown(), 2);
    }

    #[rstest]
    #[case::to_the_front("stats: arena", "Demos", -1.0, ["stats: arena", "Demos", "rcon: arena"])]
    #[case::to_the_end("Demos", "stats: arena", 1.0, ["rcon: arena", "stats: arena", "Demos"])]
    #[case::between("stats: arena", "rcon: arena", -1.0, ["Demos", "stats: arena", "rcon: arena"])]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_tab_is_dragged_to_another_place(
        #[case] dragged: &str,
        #[case] onto: &str,
        #[case] side: f32,
        #[case] expected: [&str; 3],
    ) {
        let mut harness = three_tabs();
        let from = harness.get_by_label(dragged).rect().center();
        let target = harness.get_by_label(onto).rect();
        let to = target.center() + egui::vec2(side * target.width() / 4.0, 0.0);

        harness.drag_at(from);
        harness.step();
        harness.hover_at(to);
        harness.step();
        harness.drop_at(to);
        harness.step();
        harness.step();

        assert_eq!(titles(&harness), expected);
        let shown = harness.state().tabs.shown();
        assert_eq!(titles(&harness)[shown], dragged);
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads and writes files and draws a window")]
    fn the_start_page_leads_to_folders_servers_and_new_connections() {
        let servers = tempfile::tempdir().expect("a directory");
        let file = "[rcon]\nhost = \"127.0.0.1:1\"\n";
        std::fs::write(servers.path().join("crimson-arena.toml"), file).expect("written");
        let connections = Connections {
            servers: Some(servers.path().into()),
            ..Connections::default()
        };
        let app = App::new(Box::new(Nothing), connections)
            .with_maps(MapPlaces::default())
            .with_sound();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            .build_ui_state(|ui, app: &mut App| app.draw(ui), app);
        let mut click = |label: &str| {
            harness.step();
            harness.get_by_label(label).click();
            harness.step();
            harness.step();
            let shown = harness.query_by_label("Password").is_some();
            harness.key_press(egui::Key::Escape);
            harness.step();
            shown
        };

        assert!(!click("Open folder…"));
        assert!(!click("New connection…"));
        click("Shortcuts");
        click("New tab");
        click("Console");

        assert_eq!(
            titles(&harness),
            ["Demos", "Demos (2)", "rcon: crimson-arena"]
        );
        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::K);
        assert!(harness.query_by_label("Password").is_some());
        press(&mut harness, egui::Modifiers::NONE, egui::Key::Escape);
        press(&mut harness, egui::Modifiers::COMMAND, egui::Key::Q);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn the_connection_window_starts_with_the_kind_of_the_shown_tab() {
        let mut harness = window();
        connect(&mut harness, "arena", Interface::Stats, 1);

        harness.get_by_label("Connect…").click();
        harness.step();
        harness.step();

        assert!(harness.query_by_label("Password").is_some());
        assert!(harness.query_by_label("Recordings").is_none());
    }
}
