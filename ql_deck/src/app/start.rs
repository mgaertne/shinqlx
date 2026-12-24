//! What an empty demos tab offers: a folder, the known servers and a new connection.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use eframe::egui;

use crate::connect::Request;
use crate::connections::{Connections, Kind, Origin};

const BUTTON: egui::Vec2 = egui::vec2(110.0, 30.0);

/// A saved server and what it can be connected for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Server {
    name: String,
    links: Vec<(Kind, Origin)>,
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Choice {
    OpenFolder,
    Connect,
    Server(Request),
}

/// The saved servers in alphabetical order; the own configuration wins over the ZMQ tools.
pub(super) fn servers(connections: &Connections) -> Vec<Server> {
    let mut found: BTreeMap<String, Vec<(Kind, Origin)>> = BTreeMap::new();
    for kind in [Kind::Recordings, Kind::Rcon, Kind::Stats] {
        for origin in [Origin::Own, Origin::ZmqTools] {
            for name in connections.saved(origin, kind) {
                let links = found.entry(name).or_default();
                if !links.iter().any(|(known, _)| *known == kind) {
                    links.push((kind, origin));
                }
            }
        }
    }
    found
        .into_iter()
        .map(|(name, links)| Server { name, links })
        .collect()
}

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Recordings => "Recordings",
        Kind::Rcon => "Console",
        Kind::Stats => "Stats feed",
    }
}

fn large(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(text).min_size(BUTTON))
}

/// Draws the start page.
pub(super) fn draw(
    ui: &mut egui::Ui,
    servers: &[Server],
    connections: &Connections,
) -> Option<Choice> {
    let mut choice = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add_space(24.0);
            ui.heading("Recordings of a folder");
            ui.label("Open a folder with recordings (.dm_sqx).");
            if large(ui, "Open folder…").clicked() {
                choice = Some(Choice::OpenFolder);
            }
            ui.add_space(24.0);
            ui.heading("Servers");
            if servers.is_empty() {
                ui.label("No server is saved yet.");
            }
            egui::Grid::new("servers")
                .spacing(egui::vec2(12.0, 8.0))
                .show(ui, |ui| {
                    for server in servers {
                        ui.strong(&server.name);
                        for &(kind, origin) in &server.links {
                            let hint = alloc::format!("{} of {}", title(kind), server.name);
                            if large(ui, title(kind)).on_hover_text(hint).clicked() {
                                choice = connections.load(origin, &server.name, kind).ok().map(
                                    |target| {
                                        Choice::Server(Request {
                                            name: server.name.clone(),
                                            target,
                                        })
                                    },
                                );
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            if large(ui, "New connection…").clicked() {
                choice = Some(Choice::Connect);
            }
        });
    choice
}

#[cfg(test)]
mod start_tests {
    use std::fs;

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn every_saved_server_is_offered_once_with_all_it_can_do() {
        let own = tempfile::tempdir().expect("a directory");
        let shared = tempfile::tempdir().expect("a directory");
        let rcon = "[rcon]\nhost = \"192.0.2.1:28960\"\n";
        fs::write(own.path().join("crimson-arena.toml"), rcon).expect("written");
        let both = "[rcon]\nhost = \"192.0.2.2:28960\"\n[stats]\nhost = \"192.0.2.2:27960\"\n";
        fs::write(shared.path().join("crimson-arena.toml"), both).expect("written");
        let connections = Connections {
            servers: Some(own.path().into()),
            zmq_servers: Some(shared.path().into()),
            ssh_config: None,
            registry: None,
            home: None,
        };

        let found = servers(&connections);

        assert_eq!(
            found,
            [Server {
                name: "crimson-arena".into(),
                links: Vec::from([(Kind::Rcon, Origin::Own), (Kind::Stats, Origin::ZmqTools)]),
            }]
        );
    }
}
