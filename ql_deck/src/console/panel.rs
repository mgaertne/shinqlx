//! The tab of one connection.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::time::Duration;

use eframe::egui;
use ql_zmq::console::Completions;
use ql_zmq::quake_colors;
use ql_zmq::servers::Interface;
use ql_zmq::stats_format::OutputFormat;

use super::colors;
use super::history::History;
use super::scrollback::{Origin, Row, Scrollback};
use super::session::{Event, Role, Session};
use super::suggestions::Suggestions;
use super::talk::{Console, Request};
use crate::connections::{CompletionFiles, ZmqTarget};
use crate::shortcuts::{self, Action};

const REPAINT_AFTER: Duration = Duration::from_millis(100);

/// Whether the connection of a console works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Connecting,
    Connected,
    Disconnected,
}

impl Status {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Connecting => "Connecting…",
            Self::Connected => "Connected",
            Self::Disconnected => "Not connected",
        }
    }

    fn color(self, visuals: &egui::Visuals) -> egui::Color32 {
        match self {
            Self::Connecting => visuals.warn_fg_color,
            Self::Connected if visuals.dark_mode => egui::Color32::from_rgb(90, 200, 110),
            Self::Connected => egui::Color32::from_rgb(25, 125, 50),
            Self::Disconnected => visuals.error_fg_color,
        }
    }

    /// A dot in the color of the status, which tells it when the pointer rests on it.
    pub(crate) fn dot(self, ui: &mut egui::Ui) {
        let (area, response) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
        let color = self.color(ui.visuals());
        ui.painter().circle_filled(area.center(), 4.5, color);
        response.on_hover_text(self.title());
    }
}

/// The console of one connection to the rcon or the stats interface of a server.
pub(crate) struct ConsolePanel {
    title: String,
    interface: Interface,
    target: ZmqTarget,
    completion: CompletionFiles,
    /// What the command line offers, none for an interface without commands.
    suggestions: Option<Suggestions>,
    session: Option<Session>,
    status: Status,
    /// Whether the server said something since the tab was drawn.
    unread: bool,
    scrollback: Scrollback,
    history: History,
    command: String,
    /// The command the arrows brought back, for which nothing is offered until it changes.
    recalled: Option<String>,
    offering: bool,
    timestamps: bool,
    focus_command: bool,
}

impl ConsolePanel {
    /// Connects to the interface of a server; `title` is what its tab is called.
    pub(crate) fn connect(
        title: String,
        interface: Interface,
        target: ZmqTarget,
        completion: CompletionFiles,
    ) -> Self {
        let suggestions = (interface == Interface::Rcon)
            .then(|| Suggestions::new(completion.sources().cloned().collect()));
        let history = History::open(completion.history.clone());
        let mut panel = Self {
            title,
            interface,
            target,
            completion,
            suggestions,
            session: None,
            status: Status::Disconnected,
            unread: false,
            scrollback: Scrollback::new(),
            history,
            command: String::new(),
            recalled: None,
            offering: false,
            timestamps: false,
            focus_command: true,
        };
        panel.start();
        panel
    }

    fn start(&mut self) {
        let role = match self.interface {
            Interface::Rcon => Role::Console(Box::new(Console::new(
                self.completion.keep.clone(),
                Completions::from(self.completion.fetch),
            ))),
            Interface::Stats => Role::Listening,
        };
        self.session = Some(Session::start(role, self.target.clone()));
        self.status = Status::Connecting;
    }

    pub(crate) fn status(&self) -> Status {
        self.status
    }

    pub(crate) fn has_unread(&self) -> bool {
        self.unread
    }

    /// The text of the tab.
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn interface(&self) -> Interface {
        self.interface
    }

    /// Whether this is a console of the same interface of the same server.
    pub(crate) fn is_of(&self, interface: Interface, target: &ZmqTarget) -> bool {
        self.interface == interface && self.target == *target
    }

    /// Gives the keyboard to the command line when the tab is drawn next.
    pub(crate) fn focus(&mut self) {
        self.focus_command = true;
    }

    /// Takes over what arrived, also while the tab is not shown.
    pub(crate) fn poll(&mut self, context: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let has_ended = session.has_ended();
        let mut learned = false;
        while let Some(event) = session.next_event() {
            let (origin, text) = match (event, self.interface) {
                (Event::Learned, _) => {
                    learned = true;
                    continue;
                }
                (Event::Up, _) => {
                    self.status = Status::Connected;
                    continue;
                }
                (Event::Down, _) => {
                    self.status = Status::Connecting;
                    continue;
                }
                (Event::Notice(text), _) => (Origin::Notice, text),
                (Event::Server(text), Interface::Rcon) => (Origin::Reply, text),
                (Event::Server(text), Interface::Stats) => (Origin::Stats, text),
            };
            self.unread |= origin != Origin::Notice;
            self.scrollback.push(origin, text);
        }
        if learned && let Some(suggestions) = &mut self.suggestions {
            suggestions.reload();
        }
        if has_ended {
            self.session = None;
            self.status = Status::Disconnected;
            self.scrollback.push(Origin::Notice, "Disconnected.".into());
        }
        context.request_repaint_after(REPAINT_AFTER);
    }

    /// Does what the pressed keys of a console ask for.
    pub(crate) fn handle_keys(&mut self, context: &egui::Context) {
        if shortcuts::pressed(context, Action::ClearConsole) {
            self.scrollback.clear();
        }
    }

    /// Draws the console.
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        self.unread = false;
        let activated = ui.input(|input| {
            (input.events.iter()).any(|event| matches!(event, egui::Event::WindowFocused(true)))
        });
        if activated {
            self.focus_command = true;
        }
        egui::Panel::top("console toolbar").show(ui, |ui| self.toolbar(ui));
        if self.interface == Interface::Rcon {
            egui::Panel::bottom("command line").show(ui, |ui| self.command_line(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| self.lines(ui));
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            self.status.dot(ui);
            ui.label(self.status.title());
            ui.label(&self.target.host);
            if self.session.is_none() && ui.button("Reconnect").clicked() {
                self.start();
            }
            if self.interface == Interface::Rcon {
                let fetch = ui.add_enabled(
                    self.session.is_some(),
                    egui::Button::new("Fetch completions"),
                );
                let hint = "Ask the server for its commands, cvars and maps";
                if fetch.on_hover_text(hint).clicked()
                    && let Some(session) = &self.session
                {
                    session.request(Request::Fetch);
                }
            }
            ui.separator();
            if self.interface == Interface::Stats {
                let before = self.scrollback.format();
                let mut format = before;
                for (choice, label) in [
                    (OutputFormat::Summary, "Summary"),
                    (OutputFormat::Pretty, "Pretty"),
                    (OutputFormat::Json, "JSON"),
                ] {
                    ui.selectable_value(&mut format, choice, label);
                }
                if format != before {
                    self.scrollback.set_format(format);
                }
                ui.separator();
            }
            ui.checkbox(&mut self.timestamps, "Time stamps");
            let clear = ui.button("Clear");
            let keys = shortcuts::keys(ui.ctx(), Action::ClearConsole);
            if clear.on_hover_text(keys).clicked() {
                self.scrollback.clear();
            }
            if ui.button("Copy all").clicked() {
                ui.ctx().copy_text(self.plain_text());
            }
        });
    }

    fn command_line(&mut self, ui: &mut egui::Ui) {
        let id = ui.make_persistent_id("command");
        if ui.memory(|memory| memory.has_focus(id)) {
            self.jump_in_line(ui, id);
            if !self.offering {
                self.walk_history(ui);
            }
        }
        let Self {
            command,
            history,
            recalled,
            suggestions,
            ..
        } = self;
        let field = egui::TextEdit::singleline(command)
            .font(egui::TextStyle::Monospace)
            .hint_text("rcon command, Tab completes it, Enter sends it")
            .desired_width(f32::INFINITY);
        let output = egui::CompletionPopup::new(id)
            .accept_keys([egui::Key::Tab])
            .max_height(300.0)
            .show(ui, field, |query| {
                if recalled.as_deref() == Some(query.text) {
                    return Vec::new();
                }
                *recalled = None;
                let typed = before(query.text, query.word_range.end.0);
                suggestions.as_mut().map_or_else(Vec::new, |suggestions| {
                    suggestions.offer(typed, history.newest_first())
                })
            });
        self.offering = output.is_open;
        let field = output.text_edit.response.response;
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if entered {
            self.send();
        }
        if entered || core::mem::take(&mut self.focus_command) {
            field.request_focus();
        }
    }

    /// Ctrl+A goes to the start of the command line and Ctrl+E to its end, as in `ql_rcon`. Ctrl+Shift+A selects
    /// the whole line instead.
    fn jump_in_line(&self, ui: &egui::Ui, id: egui::Id) {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        let end = egui::text::CCursor::new(self.command.chars().count());
        let start = egui::text::CCursor::new(0);
        let range = if pressed(
            egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT),
            egui::Key::A,
        ) {
            egui::text::CCursorRange::two(start, end)
        } else if pressed(egui::Modifiers::CTRL, egui::Key::A) {
            egui::text::CCursorRange::one(start)
        } else if pressed(egui::Modifiers::CTRL, egui::Key::E) {
            egui::text::CCursorRange::one(end)
        } else {
            return;
        };
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), id);
    }

    fn walk_history(&mut self, ui: &egui::Ui) {
        let pressed = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        let recalled = if pressed(egui::Key::ArrowUp) {
            self.history.earlier()
        } else if pressed(egui::Key::ArrowDown) {
            self.history.later()
        } else {
            None
        };
        if let Some(command) = recalled {
            self.command = command.to_string();
            self.recalled = Some(self.command.clone());
        }
    }

    fn send(&mut self) {
        let command = self.command.trim();
        if command.is_empty() {
            return;
        }
        let Some(session) = &self.session else {
            self.scrollback
                .push(Origin::Notice, "Not sent: disconnected.".into());
            return;
        };
        session.request(Request::Command(command.into()));
        self.history.add(command);
        if let Some(suggestions) = &mut self.suggestions {
            suggestions.forget();
        }
        self.scrollback
            .push(Origin::Command, format!("> {command}"));
        self.command.clear();
    }

    fn lines(&mut self, ui: &mut egui::Ui) {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        let output = egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, height, self.scrollback.len(), |ui, shown| {
                for row in shown.filter_map(|position| self.scrollback.row(position)) {
                    let visuals = ui.visuals();
                    let theme = egui::Theme::from_dark_mode(visuals.dark_mode);
                    let ordinary = match row.origin {
                        Origin::Notice => visuals.weak_text_color(),
                        Origin::Command => visuals.strong_text_color(),
                        Origin::Reply | Origin::Stats => visuals.text_color(),
                    };
                    let mut parts = parts_of(row);
                    if self.timestamps {
                        parts.splice(0..0, [(None, row.time.as_str()), (None, " ")]);
                    }
                    ui.add(egui::Label::new(colors::job(&parts, &font, ordinary, theme)).extend());
                }
            });
        // a click, not a drag that selects text, hands the keyboard back to the command line
        let clicked = ui.input(|input| input.pointer.primary_clicked());
        if clicked && ui.rect_contains_pointer(output.inner_rect) {
            self.focus_command = true;
        }
    }

    /// All lines without colors.
    fn plain_text(&self) -> String {
        let lines: Vec<String> = self
            .scrollback
            .rows()
            .map(|row| {
                let text: String = parts_of(row).iter().map(|(_, text)| *text).collect();
                if self.timestamps {
                    format!("{} {text}", row.time)
                } else {
                    text
                }
            })
            .collect();
        lines.join("\n")
    }
}

/// The first `characters` of `text`.
fn before(text: &str, characters: usize) -> &str {
    text.char_indices()
        .nth(characters)
        .map_or(text, |(end, _)| &text[..end])
}

fn parts_of(row: &Row) -> colors::Parts<'_> {
    match row.origin {
        Origin::Reply => colors::quake(&row.text),
        Origin::Stats => colors::ansi(&row.text),
        Origin::Command => Vec::from([(None, row.text.as_str())]),
        Origin::Notice => quake_colors::split_ql_colors(&row.text)
            .into_iter()
            .map(|(_, text)| (None, text))
            .collect(),
    }
}

#[cfg(test)]
mod console_tests {
    use std::path::PathBuf;
    use std::thread;
    use std::time::Instant;

    use arzmq::prelude::{
        ContextBuilder, Message, PublishSocket, Receiver, RecvFlags, RouterSocket, SendFlags,
        Sender, Socket,
    };
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use pretty_assertions::assert_eq;
    use ql_zmq::console::SessionFiles;

    use super::*;

    fn window(panel: ConsolePanel) -> Harness<'static, ConsolePanel> {
        Harness::builder()
            .with_size(egui::vec2(800.0, 500.0))
            .build_ui_state(
                |ui, panel: &mut ConsolePanel| {
                    panel.poll(ui.ctx());
                    panel.handle_keys(ui.ctx());
                    panel.draw(ui);
                },
                panel,
            )
    }

    fn until(
        harness: &mut Harness<'_, ConsolePanel>,
        mut done: impl FnMut(&Harness<'_, ConsolePanel>) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            harness.step();
            if done(harness) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{}",
                harness.state().plain_text()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn local(endpoint: String) -> ZmqTarget {
        ZmqTarget {
            host: endpoint,
            password: String::new(),
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn a_command_is_sent_and_the_reply_shown() {
        let context = ContextBuilder::default().build().expect("a context");
        let router: RouterSocket = Socket::from_context(&context).expect("a router");
        router.bind("tcp://127.0.0.1:*").expect("a free port");
        let endpoint = router.last_endpoint().expect("an endpoint");
        let mut harness = window(ConsolePanel::connect(
            "arena".into(),
            Interface::Rcon,
            local(endpoint),
            CompletionFiles::default(),
        ));
        let mut received: Vec<String> = Vec::new();
        let mut identity = None;
        let mut take = |received: &mut Vec<String>| {
            while let Ok(first) = router.recv_msg(RecvFlags::DONT_WAIT) {
                let text = router.recv_msg(RecvFlags::DONT_WAIT).expect("a text");
                identity = Some(first.to_string());
                received.push(text.to_string());
            }
            identity.clone()
        };
        until(&mut harness, |_| take(&mut received).is_some());
        until(&mut harness, |harness| {
            harness.state().plain_text().contains("ZMQ connected")
        });
        assert_eq!(harness.state().status(), Status::Connected);

        harness.state_mut().command = "status".into();
        harness.state_mut().focus();
        harness.run_steps(2);
        harness.key_press(egui::Key::Enter);
        until(&mut harness, |_| {
            take(&mut received);
            received.iter().any(|line| line == "status")
        });
        let identity = take(&mut received).expect("registered");
        router
            .send_msg(Message::from(identity.as_str()), SendFlags::SEND_MORE)
            .expect("addressed");
        router
            .send_msg(Message::from("^1map: aerowalk\n"), SendFlags::DONT_WAIT)
            .expect("answered");
        until(&mut harness, |harness| {
            harness.state().plain_text().contains("map: aerowalk")
        });

        assert_eq!(received, ["register", "status"]);
        assert!(harness.query_by_label("> status").is_some());
        harness.key_press(egui::Key::ArrowUp);
        harness.run_steps(2);
        assert_eq!(harness.state().command, "status");
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
        harness.run_steps(2);
        assert_eq!(harness.state().plain_text(), "");
    }

    fn type_text(harness: &mut Harness<'_, ConsolePanel>, text: &str) {
        harness
            .input_mut()
            .events
            .push(egui::Event::Text(text.into()));
        harness.run_steps(2);
    }

    fn press(harness: &mut Harness<'_, ConsolePanel>, key: egui::Key) {
        harness.key_press(key);
        harness.run_steps(2);
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn the_lists_of_the_server_complete_what_is_typed() {
        let context = ContextBuilder::default().build().expect("a context");
        let router: RouterSocket = Socket::from_context(&context).expect("a router");
        router.bind("tcp://127.0.0.1:*").expect("a free port");
        let endpoint = router.last_endpoint().expect("an endpoint");
        let directory = tempfile::tempdir().expect("a directory");
        let completion = CompletionFiles {
            keep: SessionFiles::new(endpoint.clone(), None, Some(directory.path().into())),
            ..CompletionFiles::default()
        };
        let mut harness = window(ConsolePanel::connect(
            "arena".into(),
            Interface::Rcon,
            local(endpoint),
            completion,
        ));
        let mut received: Vec<String> = Vec::new();
        let mut identity = String::new();
        let mut take = |received: &mut Vec<String>| {
            while let Ok(first) = router.recv_msg(RecvFlags::DONT_WAIT) {
                let text = router.recv_msg(RecvFlags::DONT_WAIT).expect("a text");
                identity = first.to_string();
                received.push(text.to_string());
            }
            identity.clone()
        };
        until(&mut harness, |harness| {
            take(&mut received);
            !received.is_empty() && harness.state().plain_text().contains("ZMQ connected")
        });

        harness.get_by_label("Fetch completions").click();
        until(&mut harness, |_| {
            take(&mut received);
            received.len() == 5
        });
        let identity = take(&mut received);
        for line in ["zzarena.bsp\n", "1 cvar indexes\n"] {
            router
                .send_msg(Message::from(identity.as_str()), SendFlags::SEND_MORE)
                .expect("addressed");
            router
                .send_msg(Message::from(line), SendFlags::DONT_WAIT)
                .expect("answered");
        }
        until(&mut harness, |harness| {
            harness
                .state()
                .plain_text()
                .contains("used for the completion now")
        });

        harness.state_mut().focus();
        harness.run_steps(2);
        type_text(&mut harness, "map zz");
        assert!(harness.query_by_label_contains("zzarena").is_some());
        press(&mut harness, egui::Key::Tab);
        assert_eq!(harness.state().command, "map zzarena");
        press(&mut harness, egui::Key::Enter);
        until(&mut harness, |_| {
            take(&mut received);
            received.last().is_some_and(|line| line == "map zzarena")
        });

        type_text(&mut harness, "status");
        press(&mut harness, egui::Key::Enter);
        press(&mut harness, egui::Key::ArrowUp);
        press(&mut harness, egui::Key::ArrowUp);
        assert_eq!(harness.state().command, "map zzarena");
        press(&mut harness, egui::Key::ArrowDown);
        assert_eq!(harness.state().command, "status");
    }

    fn quiet_console(history: Option<PathBuf>) -> Harness<'static, ConsolePanel> {
        let completion = CompletionFiles {
            history,
            ..CompletionFiles::default()
        };
        let mut harness = window(ConsolePanel::connect(
            "arena".into(),
            Interface::Rcon,
            local("tcp://127.0.0.1:9".into()),
            completion,
        ));
        harness
            .state_mut()
            .scrollback
            .push(Origin::Reply, "map: aerowalk".into());
        harness.state_mut().focus();
        harness.run_steps(2);
        harness
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn ctrl_a_and_ctrl_e_jump_to_the_ends_of_the_command_line() {
        let mut harness = quiet_console(None);
        type_text(&mut harness, "status");

        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::A);
        harness.run_steps(2);
        type_text(&mut harness, "x");
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::E);
        harness.run_steps(2);
        type_text(&mut harness, "y");

        assert_eq!(harness.state().command, "xstatusy");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn ctrl_shift_a_selects_the_whole_command_line() {
        let mut harness = quiet_console(None);
        type_text(&mut harness, "status");

        harness.key_press_modifiers(
            egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT),
            egui::Key::A,
        );
        harness.run_steps(2);
        type_text(&mut harness, "map");

        assert_eq!(harness.state().command, "map");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn a_click_into_the_output_gives_the_keyboard_back_to_the_command_line() {
        let mut harness = quiet_console(None);
        harness.get_by_label("Time stamps").click();
        harness.run_steps(2);
        type_text(&mut harness, "lost");
        assert_eq!(harness.state().command, "");

        harness.get_by_label_contains("map: aerowalk").click();
        harness.run_steps(3);
        type_text(&mut harness, "kept");

        assert_eq!(harness.state().command, "kept");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn the_command_line_is_ready_when_the_window_is_activated() {
        let mut harness = quiet_console(None);
        harness.get_by_label("Time stamps").click();
        harness.run_steps(2);

        harness
            .input_mut()
            .events
            .push(egui::Event::WindowFocused(true));
        harness.run_steps(3);
        type_text(&mut harness, "status");

        assert_eq!(harness.state().command, "status");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn the_commands_of_the_last_start_can_be_recalled() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("arena.history");
        let mut first = quiet_console(Some(file.clone()));
        type_text(&mut first, "map aerowalk");
        press(&mut first, egui::Key::Enter);
        drop(first);

        let mut second = quiet_console(Some(file));
        press(&mut second, egui::Key::ArrowUp);

        assert_eq!(second.state().command, "map aerowalk");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn stats_messages_are_summarized() {
        let context = ContextBuilder::default().build().expect("a context");
        let publisher: PublishSocket = Socket::from_context(&context).expect("a publisher");
        publisher.bind("tcp://127.0.0.1:*").expect("a free port");
        let endpoint = publisher.last_endpoint().expect("an endpoint");
        let mut harness = window(ConsolePanel::connect(
            "arena".into(),
            Interface::Stats,
            local(endpoint),
            CompletionFiles::default(),
        ));
        let message = r#"{"TYPE":"PLAYER_CONNECT","DATA":{"NAME":"Alice"}}"#;

        until(&mut harness, |harness| {
            publisher
                .send_msg(Message::from(message), SendFlags::DONT_WAIT)
                .expect("published");
            harness.state().plain_text().contains("Alice connected")
        });

        assert_eq!(harness.state().title(), "arena");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn a_connection_that_is_given_up_can_be_tried_again() {
        let context = ContextBuilder::default().build().expect("a context");
        let router: RouterSocket = Socket::from_context(&context).expect("a router");
        router.bind("tcp://127.0.0.1:*").expect("a free port");
        let target = ZmqTarget {
            host: router.last_endpoint().expect("an endpoint"),
            password: "secret".into(),
        };
        let mut harness = window(ConsolePanel::connect(
            "arena".into(),
            Interface::Rcon,
            target,
            CompletionFiles::default(),
        ));

        until(&mut harness, |harness| {
            harness.state().plain_text().contains("Disconnected.")
        });
        harness.step();

        assert!(harness.query_by_label("Reconnect").is_some());
    }
}
