//! Health and armor of both teams in the upper corners of the picture.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use eframe::egui;
use ql_sqx::scene::Scene;
use ql_sqx::{Team, Weapon};

use super::icons::{self, Icons};
use super::names::{self, NameStyle};
use super::roster::{self, Entry, Order};
use super::{mesh, portrait};

const WIDEST: f32 = 220.0;
const NARROWEST: f32 = 140.0;
/// The part of the width of the picture each side takes at most.
const SHARE: f32 = 0.24;
/// The width the weapon and its ammunition add to the widest list.
const ARMS: f32 = 85.0;
/// The distance of both lists from the top and from their side of the picture.
const MARGIN: f32 = 16.0;
/// Below this the health stands out.
const LOW: i16 = 25;

/// What the lists show.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shown {
    pub(super) alive_first: bool,
    /// The weapons held and their ammunition.
    pub(super) weapons: bool,
}

/// The side of the icon of a weapon.
const ICON: f32 = 16.0;

/// The sizes of the lists, which shrink with the picture.
#[derive(Clone, Copy)]
struct Scale {
    width: f32,
    part: f32,
}

impl Scale {
    fn of(area: egui::Rect, weapons: bool) -> Self {
        let width = (area.width() * SHARE).clamp(NARROWEST, WIDEST);
        let part = (width / WIDEST).max(0.8);
        let arms = if weapons { ARMS * part } else { 0.0 };
        Self {
            width: width + arms,
            part,
        }
    }
}

/// A weapon in the hand and its ammunition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) weapon: Weapon,
    /// What is left, negative for endless.
    pub(super) ammo: Option<i16>,
    /// The most the weapon holds.
    pub(super) full: Option<i16>,
}

impl Held {
    /// What to say about the ammunition.
    #[must_use]
    pub(super) fn ammunition(self) -> String {
        let needs_none = matches!(
            self.weapon,
            Weapon::Gauntlet | Weapon::GrapplingHook | Weapon::Hands
        );
        match self.ammo.filter(|_| !needs_none) {
            None => String::new(),
            Some(..0) => "∞".into(),
            Some(current) => self
                .full
                .map_or_else(|| current.to_string(), |full| format!("{current}/{full}")),
        }
    }
}

/// The short name of a weapon.
#[must_use]
pub(super) fn short_name(weapon: Weapon) -> &'static str {
    match weapon {
        Weapon::Gauntlet => "G",
        Weapon::Machinegun => "MG",
        Weapon::Shotgun => "SG",
        Weapon::GrenadeLauncher => "GL",
        Weapon::RocketLauncher => "RL",
        Weapon::LightningGun => "LG",
        Weapon::Railgun => "RG",
        Weapon::Plasmagun => "PG",
        Weapon::Bfg => "BFG",
        Weapon::GrapplingHook => "GH",
        Weapon::Nailgun => "NG",
        Weapon::ProximityLauncher => "PL",
        Weapon::Chaingun => "CG",
        Weapon::HeavyMachinegun => "HMG",
        _ => "",
    }
}

/// Those of a team, in the order the list of players has them.
fn members(scene: &Scene, team: Team, alive_first: bool) -> Vec<Entry<'_>> {
    let order = Order {
        teams: true,
        alive_first,
    };
    roster::roster(scene, order)
        .into_iter()
        .filter(|entry| entry.team == team)
        .collect()
}

/// Red stands on the left, blue on the right. Gives how far down the left list reaches.
pub(super) fn draw(
    painter: &egui::Painter,
    area: egui::Rect,
    scene: &Scene,
    (shown, icons): (Shown, &Icons),
) -> f32 {
    let mut left_end = area.top();
    let scale = Scale::of(area, shown.weapons);
    let size = egui::vec2(scale.width, 19.0 * scale.part);
    let sides = [
        (Team::Red, area.left() + MARGIN),
        (Team::Blue, area.right() - MARGIN - size.x),
    ];
    for (team, left) in sides {
        let members = members(scene, team, shown.alive_first);
        if members.is_empty() {
            continue;
        }
        let height = size.y * members.len() as f32;
        let corner = egui::pos2(left, area.top() + MARGIN);
        let panel = egui::Rect::from_min_size(corner, egui::vec2(size.x, height));
        painter.rect_filled(panel, 3.0, portrait::color(team).gamma_multiply(0.22));
        for (row, member) in members.iter().enumerate() {
            let line =
                egui::Rect::from_min_size(corner + egui::vec2(0.0, size.y * row as f32), size);
            let held = scene
                .players
                .iter()
                .find(|player| shown.weapons && player.client == member.client)
                .and_then(|player| {
                    Some(Held {
                        weapon: player.weapon?,
                        ammo: player.ammo,
                        full: player.full_ammo,
                    })
                });
            draw_member(painter, line, (member, held), (scale.part, icons));
        }
        if team == Team::Red {
            left_end = panel.bottom();
        }
    }
    left_end
}

fn draw_member(
    painter: &egui::Painter,
    line: egui::Rect,
    (member, held): (&Entry<'_>, Option<Held>),
    (part, icons): (f32, &Icons),
) {
    let font = egui::FontId::proportional(14.0 * part);
    let faint = egui::Color32::from_white_alpha(150);
    let write = |painter: &egui::Painter, x: f32, align, text: &str, color| {
        let position = egui::pos2(x, line.center().y);
        painter.text(position, align, text, font.clone(), color);
    };
    let taken = if held.is_some() { 90.0 + ARMS } else { 90.0 };
    let names = line.with_max_x(line.right() - taken * part);
    let style = NameStyle {
        font: 14.0 * part,
        ordinary: egui::Color32::WHITE,
        strength: if member.condition.is_some() { 1.0 } else { 0.6 },
    };
    let clipped = painter.with_clip_rect(names.intersect(painter.clip_rect()));
    let galley = names::layout(&clipped, (member.colored, ""), style);
    let anchor = egui::pos2(line.left() + 5.0, line.center().y);
    names::paint(&clipped, (anchor, egui::Align2::LEFT_CENTER), galley, None);
    let right = line.right() - 5.0;
    let Some((health, armor)) = member.condition else {
        write(painter, right, egui::Align2::RIGHT_CENTER, "dead", faint);
        return;
    };
    if let Some(held) = held {
        let icon = egui::Rect::from_center_size(
            egui::pos2(right - (160.0 - ICON / 2.0) * part, line.center().y),
            egui::Vec2::splat(ICON * part),
        );
        let weapon = icons::of_weapon(held.weapon);
        if !icons.paint(painter, weapon, icon, egui::Color32::WHITE) {
            let [red, green, blue, _] = mesh::weapon_color(Some(held.weapon));
            let color = egui::Color32::from_rgb(red, green, blue);
            let align = egui::Align2::LEFT_CENTER;
            write(painter, icon.left(), align, short_name(held.weapon), color);
        }
        let at = right - 85.0 * part;
        let align = egui::Align2::RIGHT_CENTER;
        write(painter, at, align, &held.ammunition(), egui::Color32::WHITE);
    }
    let health_color = if health < LOW {
        egui::Color32::from_rgb(255, 90, 70)
    } else {
        egui::Color32::WHITE
    };
    write(
        painter,
        right - 45.0 * part,
        egui::Align2::RIGHT_CENTER,
        &health.to_string(),
        health_color,
    );
    write(
        painter,
        right,
        egui::Align2::RIGHT_CENTER,
        &armor.to_string(),
        egui::Color32::from_rgb(240, 200, 80),
    );
}

#[cfg(test)]
mod team_status_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::scene::Player;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes;

    #[rstest]
    #[case::by_number(false, [0, 2])]
    #[case::alive_first(true, [2, 0])]
    fn a_team_is_listed_like_the_players(#[case] alive_first: bool, #[case] expected: [u8; 2]) {
        let of = |client, team, alive| Player {
            team,
            alive,
            ..test_scenes::player(client)
        };
        let scene = Scene {
            players: vec![
                of(0, Team::Red, false),
                of(1, Team::Blue, true),
                of(2, Team::Red, true),
            ],
            ..Scene::default()
        };

        let red: Vec<u8> = members(&scene, Team::Red, alive_first)
            .iter()
            .map(|entry| entry.client)
            .collect();

        assert_eq!(red, expected);
    }

    #[rstest]
    #[case::some_left(Weapon::RocketLauncher, Some(12), Some(60), "RL", "12/60")]
    #[case::empty(Weapon::LightningGun, Some(0), Some(150), "LG", "0/150")]
    #[case::never_had_any(Weapon::Bfg, Some(0), None, "BFG", "0")]
    #[case::endless(Weapon::Railgun, Some(-1), Some(25), "RG", "∞")]
    #[case::needs_none(Weapon::Gauntlet, Some(-1), None, "G", "")]
    #[case::unknown(Weapon::Machinegun, None, None, "MG", "")]
    fn a_weapon_is_told_with_its_ammunition(
        #[case] weapon: Weapon,
        #[case] ammo: Option<i16>,
        #[case] full: Option<i16>,
        #[case] name: &str,
        #[case] ammunition: &str,
    ) {
        let held = Held { weapon, ammo, full };

        assert_eq!(short_name(weapon), name);
        assert_eq!(held.ammunition(), ammunition);
    }
}
