//! The window in which a connection is chosen, typed in and saved.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use derive_more::Display;
use eframe::egui;
use ql_zmq::servers;

use super::connections::{Connections, Kind, Origin, SshClient, SshTarget, Target, ZmqTarget};
use super::preview::DEFAULT_GAME_DIRECTORY;

/// Why the fields do not describe a connection.
#[derive(Debug, Display, PartialEq, Eq)]
enum TargetError {
    #[display("the host is missing")]
    Host,
    #[display("a host or user does not start with '-'")]
    Option,
    #[display("the port is not a number between 1 and 65535")]
    Port,
    #[display("the directory with the recordings is missing")]
    Recordings,
    #[display("the address needs a port, for example server:28960")]
    Address,
}

#[derive(Default, Clone, PartialEq, Eq)]
struct Fields {
    client: SshClient,
    name: String,
    host: String,
    user: String,
    port: String,
    identity: String,
    recordings: String,
    game: String,
    password: String,
}

fn given(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| String::from(text))
}

impl Fields {
    fn of(name: &str, target: Target) -> Self {
        let name = String::from(name);
        match target {
            Target::Recordings(ssh) => Self {
                client: ssh.client,
                name,
                host: ssh.host,
                user: ssh.user.unwrap_or_default(),
                port: ssh.port.map(|port| port.to_string()).unwrap_or_default(),
                identity: ssh
                    .identity
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                recordings: ssh.recordings,
                game: ssh.game,
                password: String::new(),
            },
            Target::Rcon(zmq) | Target::Stats(zmq) => Self {
                name,
                host: zmq.host,
                password: zmq.password,
                ..Self::default()
            },
        }
    }

    fn target(&self, kind: Kind) -> Result<Target, TargetError> {
        match kind {
            Kind::Recordings => self.ssh().map(Target::Recordings),
            Kind::Rcon => self.zmq().map(Target::Rcon),
            Kind::Stats => self.zmq().map(Target::Stats),
        }
    }

    fn ssh(&self) -> Result<SshTarget, TargetError> {
        let host = given(&self.host).ok_or(TargetError::Host)?;
        let user = given(&self.user);
        if host.starts_with('-') || user.as_ref().is_some_and(|user| user.starts_with('-')) {
            return Err(TargetError::Option);
        }
        let port = given(&self.port)
            .map(|port| {
                port.parse()
                    .ok()
                    .filter(|&port: &u16| port > 0)
                    .ok_or(TargetError::Port)
            })
            .transpose()?;
        Ok(SshTarget {
            client: self.client,
            host,
            user,
            port,
            identity: given(&self.identity).map(Into::into),
            recordings: given(&self.recordings).ok_or(TargetError::Recordings)?,
            game: given(&self.game).unwrap_or_default(),
        })
    }

    fn zmq(&self) -> Result<ZmqTarget, TargetError> {
        let host = servers::with_scheme(given(&self.host).ok_or(TargetError::Host)?);
        let has_port = host
            .rsplit_once(':')
            .is_some_and(|(_, port)| port.parse::<u16>().is_ok_and(|port| port > 0));
        if host.starts_with("tcp://") && !has_port {
            return Err(TargetError::Address);
        }
        Ok(ZmqTarget {
            host,
            password: self.password.clone(),
        })
    }
}

/// A connection the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    /// What the user calls it.
    pub(crate) name: String,
    pub(crate) target: Target,
}

/// The connection window and what is typed into it.
pub(crate) struct ConnectWindow {
    connections: Connections,
    open: bool,
    kind: Kind,
    own: Vec<String>,
    shared: Vec<String>,
    ssh_hosts: Vec<String>,
    putty_sessions: Vec<String>,
    fields: Fields,
    message: Option<String>,
    /// Whether the host field gets the keyboard in the next frame.
    focus_host: bool,
    /// The name whose deletion waits to be confirmed.
    doomed: Option<String>,
}

impl ConnectWindow {
    pub(crate) fn new(connections: Connections) -> Self {
        Self {
            connections,
            open: false,
            kind: Kind::Recordings,
            own: Vec::new(),
            shared: Vec::new(),
            ssh_hosts: Vec::new(),
            putty_sessions: Vec::new(),
            fields: Fields::default(),
            message: None,
            focus_host: false,
            doomed: None,
        }
    }

    pub(crate) fn open(&mut self, kind: Kind) {
        if self.kind != kind {
            self.switch_to(kind);
        }
        self.open = true;
        self.focus_host = true;
        self.message = None;
        self.doomed = None;
        self.list();
    }

    pub(crate) fn connections(&self) -> &Connections {
        &self.connections
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Draws the window if it is open; returns where to connect to once the user asks for it.
    pub(crate) fn show(&mut self, context: &egui::Context) -> Option<Request> {
        if !self.open {
            return None;
        }
        if context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return None;
        }
        let mut open = true;
        let mut chosen = None;
        egui::Window::new("Connect to a server")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(context.content_rect().center())
            .show(context, |ui| {
                self.kinds(ui);
                let twice = self.known(ui);
                ui.separator();
                let entered = self.form(ui);
                if connect_button(ui) || entered || twice {
                    chosen = self.request();
                }
                ui.separator();
                self.saving(ui);
                if let Some(message) = &self.message {
                    ui.label(message);
                }
            });
        self.open = open && chosen.is_none();
        chosen
    }

    fn kinds(&mut self, ui: &mut egui::Ui) {
        let mut kind = self.kind;
        ui.horizontal(|ui| {
            for (choice, label) in [
                (Kind::Recordings, "Recordings (SSH)"),
                (Kind::Rcon, "Console (rcon)"),
                (Kind::Stats, "Stats feed"),
            ] {
                ui.selectable_value(&mut kind, choice, label);
            }
        });
        ui.separator();
        if kind != self.kind {
            self.switch_to(kind);
            self.list();
        }
    }

    /// Shows what the server with the typed name says about `kind`, empty fields if it says nothing.
    fn switch_to(&mut self, kind: Kind) {
        self.kind = kind;
        self.message = None;
        self.doomed = None;
        let name = core::mem::take(&mut self.fields.name);
        let loaded = [Origin::Own, Origin::ZmqTools]
            .into_iter()
            .find_map(|origin| self.connections.load(origin, &name, kind).ok());
        self.fields = match loaded {
            Some(target) => Fields::of(&name, target),
            None => Fields {
                name,
                ..Fields::default()
            },
        };
    }

    fn list(&mut self) {
        self.own = self.connections.saved(Origin::Own, self.kind);
        self.shared = self.connections.saved(Origin::ZmqTools, self.kind);
        (self.ssh_hosts, self.putty_sessions) = if self.kind == Kind::Recordings {
            (
                self.connections.ssh_hosts(),
                self.connections.putty_sessions(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
    }

    /// Offers the known connections; returns whether one was double-clicked to connect at once.
    fn known(&mut self, ui: &mut egui::Ui) -> bool {
        let mut load = None;
        let mut twice = false;
        if !self.own.is_empty() {
            ui.strong("Saved");
            if let Some((name, double)) = entries(ui, &self.own, &self.fields.name) {
                load = Some((Origin::Own, name));
                twice = double;
            }
            self.deletion(ui);
        }
        if !self.shared.is_empty() {
            ui.strong("From ql_rcon and ql_stats");
            if let Some((name, double)) = entries(ui, &self.shared, &self.fields.name) {
                load = Some((Origin::ZmqTools, name));
                twice = double;
            }
        }
        let mut take = None;
        for (title, hosts, client) in [
            (
                "Hosts in ~/.ssh/config",
                &self.ssh_hosts,
                SshClient::OpenSsh,
            ),
            ("PuTTY sessions", &self.putty_sessions, SshClient::Plink),
        ] {
            if hosts.is_empty() {
                continue;
            }
            ui.strong(title);
            if let Some((host, double)) = entries(ui, hosts, "") {
                take = Some((client, host, double));
            }
        }
        if let Some((origin, name)) = load {
            self.apply(origin, &name);
        }
        if let Some((client, host, double)) = take {
            // Everything else stays with the SSH client, so that changes there keep applying.
            self.fields = Fields {
                client,
                name: host.clone(),
                host,
                recordings: core::mem::take(&mut self.fields.recordings),
                ..Fields::default()
            };
            self.message = None;
            twice = double;
        }
        twice
    }

    /// Draws the fields; returns whether `Enter` was pressed in one of them.
    fn form(&mut self, ui: &mut egui::Ui) -> bool {
        let focus_host = core::mem::take(&mut self.focus_host);
        let putty = self.connections.registry.is_some() || self.fields.client == SshClient::Plink;
        let fields = &mut self.fields;
        let host_hint = match fields.client {
            SshClient::OpenSsh => "host, address or SSH alias",
            SshClient::Plink => "host, address or PuTTY session",
        };
        let game_hint = format!("optional, for maps, default {DEFAULT_GAME_DIRECTORY}");
        let rows: Vec<(&str, &mut String, &str)> = match self.kind {
            Kind::Recordings => Vec::from([
                ("Host", &mut fields.host, host_hint),
                ("User", &mut fields.user, "optional"),
                ("Port", &mut fields.port, "optional"),
                ("Key file", &mut fields.identity, "optional"),
                (
                    "Recordings",
                    &mut fields.recordings,
                    "directory on the server, e.g. ~/.quakelive/27960/demos",
                ),
                ("Game directory", &mut fields.game, &game_hint),
            ]),
            Kind::Rcon => Vec::from([
                (
                    "Host",
                    &mut fields.host,
                    "address and rcon port, e.g. server:28960",
                ),
                ("Password", &mut fields.password, "zmq_rcon_password"),
            ]),
            Kind::Stats => Vec::from([
                (
                    "Host",
                    &mut fields.host,
                    "address and stats port, e.g. server:27960",
                ),
                ("Password", &mut fields.password, "zmq_stats_password"),
            ]),
        };
        let mut entered = false;
        egui::Grid::new("connection").num_columns(2).show(ui, |ui| {
            for (label, text, hint) in rows {
                let is_host = label == "Host";
                let is_password = label == "Password";
                let label = ui.label(label);
                let field = ui
                    .add(
                        egui::TextEdit::singleline(text)
                            .password(is_password)
                            .hint_text(hint)
                            .desired_width(360.0),
                    )
                    .labelled_by(label.id);
                if focus_host && is_host {
                    field.request_focus();
                }
                entered |=
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                ui.end_row();
            }
        });
        if putty && self.kind == Kind::Recordings {
            let mut plink = fields.client == SshClient::Plink;
            ui.checkbox(&mut plink, "Connect with PuTTY (plink)");
            fields.client = if plink {
                SshClient::Plink
            } else {
                SshClient::OpenSsh
            };
        }
        entered
    }

    /// The row that stores what is typed under a name.
    fn saving(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let label = ui.label("Save as");
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.fields.name)
                        .hint_text("name, optional")
                        .desired_width(240.0),
                )
                .labelled_by(label.id);
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let named = !self.fields.name.is_empty();
            if ui.add_enabled(named, egui::Button::new("Save")).clicked() || entered {
                self.save();
            }
        });
    }

    /// Offers to delete the saved connection that is shown, which takes a second click.
    fn deletion(&mut self, ui: &mut egui::Ui) {
        let name = self.fields.name.clone();
        if !self.own.contains(&name) {
            self.doomed = None;
            return;
        }
        ui.horizontal(|ui| {
            let warning = ui.visuals().error_fg_color;
            if self.doomed.as_ref() != Some(&name) {
                if ui.small_button(format!("Delete {name}…")).clicked() {
                    self.doomed = Some(name);
                }
                return;
            }
            ui.colored_label(warning, format!("Delete all of {name} for good?"));
            if ui
                .button(egui::RichText::new("Delete").color(warning))
                .clicked()
            {
                self.delete(&name);
            } else if ui.button("Keep").clicked() {
                self.doomed = None;
            }
        });
    }

    fn apply(&mut self, origin: Origin, name: &str) {
        match self.connections.load(origin, name, self.kind) {
            Ok(target) => {
                self.fields = Fields::of(name, target);
                self.message = None;
            }
            Err(error) => self.message = Some(format!("cannot read {name}: {error}")),
        }
    }

    fn delete(&mut self, name: &str) {
        self.message = Some(match self.connections.delete(name) {
            Ok(()) => format!("Deleted {name}"),
            Err(error) => format!("cannot delete {name}: {error}"),
        });
        self.doomed = None;
        self.list();
    }

    fn target(&mut self) -> Option<Target> {
        self.fields
            .target(self.kind)
            .map_err(|error| self.message = Some(error.to_string()))
            .ok()
    }

    fn request(&mut self) -> Option<Request> {
        let target = self.target()?;
        let name = given(&self.fields.name).unwrap_or_else(|| self.fields.host.trim().into());
        Some(Request { name, target })
    }

    fn save(&mut self) {
        let Some(target) = self.target() else {
            return;
        };
        let name = &self.fields.name;
        self.message = Some(match self.connections.save(name, &target) {
            Ok(()) => format!("Saved {name}"),
            Err(error) => format!("cannot save {name}: {error}"),
        });
        self.list();
    }
}

/// A button for each name, the one shown below highlighted; returns the clicked one and whether it
/// was double-clicked.
fn entries(ui: &mut egui::Ui, names: &[String], shown: &str) -> Option<(String, bool)> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for name in names {
            let entry = egui::Button::new(name).selected(name == shown);
            let entry = ui.add(entry).on_hover_text("Double-click to connect");
            if entry.clicked() {
                clicked = Some((name.clone(), entry.double_clicked()));
            }
        }
    });
    clicked
}

/// The main action of the window, as wide as the window and filled with the accent colour.
fn connect_button(ui: &mut egui::Ui) -> bool {
    let accent = ui.visuals().selection.bg_fill;
    let text = egui::RichText::new("Connect")
        .strong()
        .color(egui::Color32::WHITE);
    let button = egui::Button::new(text)
        .fill(accent)
        .min_size(egui::vec2(0.0, 30.0));
    ui.vertical_centered_justified(|ui| ui.add(button).clicked())
        .inner
}

#[cfg(test)]
mod connect_tests {
    use std::fs;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn fields() -> Fields {
        Fields {
            host: " arena ".into(),
            recordings: "demos".into(),
            ..Fields::default()
        }
    }

    fn recordings_of(host: &str) -> Target {
        Target::Recordings(SshTarget {
            host: host.into(),
            recordings: "demos".into(),
            ..SshTarget::default()
        })
    }

    #[test]
    fn empty_fields_are_left_to_openssh() {
        let target = fields().target(Kind::Recordings);

        assert_eq!(target.ok(), Some(recordings_of("arena")));
    }

    #[rstest]
    #[case::no_host(Kind::Recordings, Fields { host: String::new(), ..fields() }, TargetError::Host)]
    #[case::option_as_host(Kind::Recordings, Fields { host: "-oProxyCommand=x".into(), ..fields() }, TargetError::Option)]
    #[case::option_as_user(Kind::Recordings, Fields { user: "-x".into(), ..fields() }, TargetError::Option)]
    #[case::port_zero(Kind::Recordings, Fields { port: "0".into(), ..fields() }, TargetError::Port)]
    #[case::port_word(Kind::Recordings, Fields { port: "ssh".into(), ..fields() }, TargetError::Port)]
    #[case::no_directory(Kind::Recordings, Fields { recordings: " ".into(), ..fields() }, TargetError::Recordings)]
    #[case::no_address(Kind::Rcon, Fields::default(), TargetError::Host)]
    #[case::no_zmq_port(Kind::Stats, fields(), TargetError::Address)]
    fn incomplete_fields_are_refused(
        #[case] kind: Kind,
        #[case] fields: Fields,
        #[case] error: TargetError,
    ) {
        assert_eq!(fields.target(kind).err(), Some(error));
    }

    #[test]
    fn a_zmq_address_gets_its_scheme() {
        let fields = Fields {
            host: "arena:28960".into(),
            password: "secret".into(),
            ..Fields::default()
        };

        let expected = ZmqTarget {
            host: "tcp://arena:28960".into(),
            password: "secret".into(),
        };
        assert_eq!(fields.target(Kind::Rcon).ok(), Some(Target::Rcon(expected)));
    }

    type Shown = (ConnectWindow, Option<Request>);

    fn harness(window: ConnectWindow) -> Harness<'static, Shown> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_ui_state(
                |ui, (window, chosen): &mut Shown| {
                    if let Some(request) = window.show(ui.ctx()) {
                        *chosen = Some(request);
                    }
                },
                (window, None),
            );
        harness.run();
        harness
    }

    fn click(harness: &mut Harness<'_, Shown>, label: &str) {
        harness.get_by_label(label).click();
        harness.run();
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn the_keyboard_connects_and_closes_the_window() {
        let mut window = ConnectWindow::new(Connections::default());
        window.open(Kind::Recordings);
        let mut harness = harness(window);
        harness.state_mut().0.fields.recordings = "demos".into();

        harness.get_by_label("Host").type_text("arena");
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();

        let chosen = harness.state().1.clone().expect("connected");
        assert_eq!(chosen.name, "arena");
        assert_eq!(chosen.target, recordings_of("arena"));
        harness.state_mut().0.open(Kind::Recordings);
        harness.run();
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness.state().0.is_open());
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_server_of_the_zmq_tools_is_offered_for_its_interfaces() {
        let directory = tempfile::tempdir().expect("a directory");
        fs::write(
            directory.path().join("duel.toml"),
            "[rcon]\nhost = \"192.0.2.1:28960\"\n",
        )
        .expect("written");
        let mut window = ConnectWindow::new(Connections {
            zmq_servers: Some(directory.path().into()),
            ..Connections::default()
        });
        window.open(Kind::Recordings);
        let mut harness = harness(window);
        assert!(harness.query_by_label("duel").is_none());

        click(&mut harness, "Console (rcon)");
        click(&mut harness, "duel");
        assert!(harness.query_by_label("Delete duel…").is_none());
        click(&mut harness, "Connect");

        let chosen = harness.state().1.clone().expect("connected");
        let expected = ZmqTarget {
            host: "tcp://192.0.2.1:28960".into(),
            password: String::new(),
        };
        assert_eq!(chosen.target, Target::Rcon(expected));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_saved_connection_is_deleted_after_a_second_click() {
        let directory = tempfile::tempdir().expect("a directory");
        let connections = Connections {
            servers: Some(directory.path().join("servers")),
            ..Connections::default()
        };
        connections
            .save("duel", &recordings_of("arena"))
            .expect("saved");
        let mut window = ConnectWindow::new(connections.clone());
        window.open(Kind::Recordings);
        let mut harness = harness(window);
        let saved = || connections.saved(Origin::Own, Kind::Recordings);

        click(&mut harness, "duel");
        click(&mut harness, "Delete duel…");
        click(&mut harness, "Keep");
        assert_eq!(saved(), ["duel"]);
        click(&mut harness, "Delete duel…");
        click(&mut harness, "Delete");

        assert_eq!(saved(), Vec::<String>::new());
        assert!(harness.query_by_label("Deleted duel").is_some());
        assert!(harness.query_by_label("Delete duel…").is_none());
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_host_of_openssh_is_completed_saved_and_connected_to() {
        let directory = tempfile::tempdir().expect("a directory");
        let config = directory.path().join("config");
        fs::write(&config, "Host crimson-arena\n").expect("written");
        let connections = Connections {
            servers: Some(directory.path().join("servers")),
            ssh_config: Some(config),
            ..Connections::default()
        };
        let mut window = ConnectWindow::new(connections.clone());
        window.open(Kind::Recordings);
        let mut harness = harness(window);

        click(&mut harness, "crimson-arena");
        click(&mut harness, "Connect");
        assert!(
            harness
                .query_by_label("the directory with the recordings is missing")
                .is_some()
        );
        harness.state_mut().0.fields.recordings = "demos".into();
        click(&mut harness, "Save");
        assert!(harness.query_by_label("Saved crimson-arena").is_some());
        // The saved entry and the host of OpenSSH have the same name now.
        click(&mut harness, "Connect");

        let chosen = harness.state().1.clone().expect("connected");
        assert_eq!(chosen.target, recordings_of("crimson-arena"));
        assert!(!harness.state().0.open);
        let saved = connections.load(Origin::Own, "crimson-arena", Kind::Recordings);
        assert_eq!(saved.expect("saved"), recordings_of("crimson-arena"));
    }

    #[cfg(unix)]
    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn a_session_of_putty_is_connected_to_with_plink() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().expect("a directory");
        let listing = directory.path().join("listing");
        fs::write(&listing, crate::putty::putty_tests::LISTING).expect("written");
        let registry = directory.path().join("reg");
        let script = format!("#!/bin/sh\ncat '{}'\n", listing.display());
        fs::write(&registry, script).expect("written");
        fs::set_permissions(&registry, fs::Permissions::from_mode(0o700)).expect("executable");
        let mut window = ConnectWindow::new(Connections {
            registry: Some(registry),
            ..Connections::default()
        });
        window.open(Kind::Recordings);
        let mut harness = harness(window);

        click(&mut harness, "crimson arena");
        harness.state_mut().0.fields.recordings = "demos".into();
        click(&mut harness, "Connect");

        let chosen = harness.state().1.clone().expect("connected");
        let Target::Recordings(ssh) = chosen.target else {
            panic!("{:?} are no recordings", chosen.target);
        };
        assert_eq!(
            (ssh.client, ssh.host.as_str()),
            (SshClient::Plink, "crimson arena")
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn plink_can_be_chosen_for_a_typed_host() {
        let mut window = ConnectWindow::new(Connections {
            registry: Some("/no/such/program".into()),
            ..Connections::default()
        });
        window.open(Kind::Recordings);
        let mut harness = harness(window);

        click(&mut harness, "Connect with PuTTY (plink)");
        assert_eq!(harness.state().0.fields.client, SshClient::Plink);
        click(&mut harness, "Connect with PuTTY (plink)");

        assert_eq!(harness.state().0.fields.client, SshClient::OpenSsh);
    }
}
