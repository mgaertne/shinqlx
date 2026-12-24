//! What the picture of one moment holds, for the window as well as for a video.

use alloc::format;
use alloc::string::String;

use eframe::egui;
use glam::Vec3;
use ql_sqx::Weapon;
use ql_sqx::scene::{Player, Scene};

use super::load::Loaded;
use super::mesh::{self, Drawing, Shapes};
use super::names::{self, NameStyle};
use super::viewer::{Camera, Viewer};
use super::{camera, hud, pickups, scoreboard, team_status};

/// The height of the line about the followed player that stands in for a switched off display.
const BELOW_THE_LINE: f32 = 36.0;

/// The parts of a picture that are written on: how far down the top left corner, how high the
/// bottom, and how wide the left side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Taken {
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) left: f32,
}

/// How far above a player the name stands.
const NAME_HEIGHT: f32 = 44.0;

fn weapon_name(weapon: Option<Weapon>) -> String {
    weapon.map_or_else(String::new, |weapon| format!("{weapon:?}"))
}

#[must_use]
pub(super) fn color(team: ql_sqx::Team) -> egui::Color32 {
    let [red, green, blue, _] = mesh::team_color(team);
    egui::Color32::from_rgb(red, green, blue)
}

#[must_use]
pub(super) fn state_of(condition: Option<(i16, i16)>) -> String {
    condition.map_or_else(
        || "dead".into(),
        |(health, armor)| format!("{health} / {armor}"),
    )
}

/// One moment of a recording as the camera of a viewer sees it.
pub(super) struct Portrait<'a> {
    pub(super) loaded: &'a Loaded,
    pub(super) viewer: &'a Viewer,
    pub(super) scene: &'a Scene,
}

impl Portrait<'_> {
    /// The player through whose eyes the camera looks.
    fn eyes_of(&self) -> Option<&Player> {
        self.viewer
            .companion(self.scene)
            .filter(|_| self.viewer.camera == Camera::Eyes)
    }

    /// What is drawn beside the map, which is shown with its textures or without.
    pub(super) fn shapes(&self, textured: bool) -> Shapes {
        Drawing {
            geometry: &self.loaded.geometry,
            walls: &self.loaded.walls,
            eyes_of: self.eyes_of().map(|player| player.client),
            aim_of: self
                .viewer
                .companion(self.scene)
                .map(|player| player.client),
            view_directions: self.viewer.view_directions,
            plain_movers: !textured,
            models: self
                .loaded
                .models
                .as_ref()
                .filter(|_| self.viewer.look.models),
            view: self.viewer.view,
        }
        .shapes(self.scene)
    }

    /// Names of the players, the status of the teams, and the display of the followed player. Gives
    /// the parts of the picture all this takes.
    pub(super) fn overlay(&self, painter: &egui::Painter, area: egui::Rect) -> Taken {
        let view = self.viewer.view;
        let look = self.viewer.look;
        let eyes_of = self.eyes_of();
        let status = self.viewer.team_status && self.loaded.has_teams();
        let top = if status {
            let shown = team_status::Shown {
                alive_first: self.viewer.order.alive_first,
                weapons: self.viewer.team_weapons,
            };
            let icons = &self.loaded.icons;
            team_status::draw(painter, area, self.scene, (shown, icons))
        } else {
            area.top()
        };
        let standing = self.scene.standing.as_ref();
        if let Some(standing) = standing.filter(|_| self.viewer.scoreboard) {
            scoreboard::draw(painter, area, standing, self.loaded.has_teams());
        }
        if self.viewer.names {
            for player in &self.scene.players {
                if eyes_of.is_some_and(|own| own.client == player.client) || !player.alive {
                    continue;
                }
                let above = Vec3::from(player.position) + Vec3::Z * NAME_HEIGHT;
                let hidden = !look.glass_walls && !look.players_through_walls && {
                    let towards = Vec3::from(player.eye()) - view.eye;
                    let distance = towards.length();
                    self.loaded
                        .walls
                        .first_hit(
                            view.eye.into(),
                            towards.normalize_or_zero().into(),
                            distance,
                        )
                        .is_some()
                };
                if let Some(position) = view.on_screen(above, area).filter(|_| !hidden) {
                    let style = NameStyle {
                        font: 13.0,
                        ordinary: color(player.team),
                        strength: 1.0,
                    };
                    let galley = names::layout(painter, (&player.colored_name, ""), style);
                    let anchor = (position, egui::Align2::CENTER_BOTTOM);
                    names::paint(painter, anchor, galley, None);
                }
            }
        }
        if eyes_of.is_some() {
            let ahead = view.eye + camera::direction(view.pitch, view.yaw) * 100.0;
            if let Some(center) = view.on_screen(ahead, area) {
                crosshair(painter, center);
            }
        }
        let hud = self.viewer.hud;
        let room = self
            .viewer
            .companion(self.scene)
            .and_then(|player| hud::draw(painter, (area, top), (hud, &self.loaded.icons), player));
        if let Some(room) = room {
            if let Some(player) = self.viewer.companion(self.scene).filter(|own| own.alive) {
                let since = self.scene.at.saturating_sub(pickups::STAYS);
                pickups::draw(
                    painter,
                    (area, area.bottom() - room.bottom),
                    (
                        self.loaded.replay.occurrences(since, self.scene.at),
                        &self.loaded.icons,
                    ),
                    (player.client, self.scene.at),
                );
            }
            return Taken {
                top,
                bottom: room.bottom,
                left: room.left,
            };
        }
        let Some(player) = eyes_of else {
            return Taken {
                top,
                bottom: 0.0,
                left: 0.0,
            };
        };
        let rest = format!(
            "   {}   {}",
            state_of(player.alive.then_some((player.health, player.armor))),
            weapon_name(player.weapon)
        );
        let style = NameStyle {
            font: 18.0,
            ordinary: egui::Color32::WHITE,
            strength: 1.0,
        };
        let galley = names::layout(painter, (&player.colored_name, &rest), style);
        let anchor = area.center_bottom() - egui::vec2(0.0, 12.0);
        names::paint(painter, (anchor, egui::Align2::CENTER_BOTTOM), galley, None);
        Taken {
            top,
            bottom: BELOW_THE_LINE,
            left: 0.0,
        }
    }
}

fn crosshair(painter: &egui::Painter, center: egui::Pos2) {
    let stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
    painter.hline(center.x - 8.0..=center.x - 3.0, center.y, stroke);
    painter.hline(center.x + 3.0..=center.x + 8.0, center.y, stroke);
    painter.vline(center.x, center.y - 8.0..=center.y - 3.0, stroke);
    painter.vline(center.x, center.y + 3.0..=center.y + 8.0, stroke);
}
