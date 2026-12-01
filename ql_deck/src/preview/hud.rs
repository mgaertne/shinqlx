//! The head-up display of the followed player, with the choices the game offers for it: its size
//! like `cg_hudFiles`, the place of the weapon bar like `cg_weaponBar` and its items like
//! `cg_drawFullWeaponBar`. Its measures are those of a picture that is 480 high.

use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::time::Duration;

use eframe::egui;
use ql_sqx::{
    Weapon,
    scene::{ActivePowerup, Player},
};

use super::{
    icons::{self, Icons},
    names::{self, NameStyle},
    team_status,
};

/// Everyone is offered these in most games.
const COMMON: [Weapon; 9] = [
    Weapon::Gauntlet,
    Weapon::Machinegun,
    Weapon::Shotgun,
    Weapon::GrenadeLauncher,
    Weapon::RocketLauncher,
    Weapon::LightningGun,
    Weapon::Railgun,
    Weapon::Plasmagun,
    Weapon::HeavyMachinegun,
];
/// Health below this stands out.
const LOW_HEALTH: i16 = 25;
/// Ammunition of this part of the most or less is little, like `cg_lowAmmoWarningPercentile`.
const LOW_AMMUNITION: i32 = 5;
/// The size of a place of the weapon bar that shows its count beside the icon.
const WIDE_SLOT: egui::Vec2 = egui::vec2(48.0, 20.0);
/// The size of a place of the classic weapon bar, with the count above the icon.
const TALL_SLOT: egui::Vec2 = egui::vec2(30.0, 36.0);

const WARNING: egui::Color32 = egui::Color32::from_rgb(255, 90, 70);
const FAINT: egui::Color32 = egui::Color32::from_rgba_premultiplied(70, 70, 70, 70);
const HEALTH_BAR: egui::Color32 = egui::Color32::from_rgb(190, 45, 40);
const ARMOR_BAR: egui::Color32 = egui::Color32::from_rgb(200, 160, 30);

/// How large the display is, or whether there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Style {
    Off,
    #[default]
    Normal,
    Small,
    Large,
}

impl Style {
    pub(super) const ALL: [Self; 4] = [Self::Off, Self::Normal, Self::Small, Self::Large];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Normal => "Normal",
            Self::Small => "Small",
            Self::Large => "Large",
        }
    }

    pub(super) fn next(self) -> Self {
        match self {
            Self::Off => Self::Normal,
            Self::Normal => Self::Small,
            Self::Small => Self::Large,
            Self::Large => Self::Off,
        }
    }

    fn measures(self) -> Option<Measures> {
        let (digits, panels) = match self {
            Self::Off => return None,
            Self::Normal => (28.0, true),
            Self::Small => (20.0, false),
            Self::Large => (40.0, false),
        };
        Some(Measures { digits, panels })
    }
}

#[derive(Debug, Clone, Copy)]
struct Measures {
    /// The height of the large numbers.
    digits: f32,
    /// Whether bars behind the numbers tell how much is left.
    panels: bool,
}

/// Where the weapons are listed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum WeaponBar {
    Off,
    #[default]
    Left,
    Right,
    Bottom,
    Classic,
}

impl WeaponBar {
    pub(super) const ALL: [Self; 5] = [
        Self::Off,
        Self::Left,
        Self::Right,
        Self::Bottom,
        Self::Classic,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Bottom => "Bottom",
            Self::Classic => "Classic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Hud {
    pub(super) style: Style,
    pub(super) weapon_bar: WeaponBar,
    /// Whether the weapon bar also has places for weapons the player does not own.
    pub(super) every_weapon: bool,
    /// How long the weapon bar stays after a change of the weapon, `None` for always.
    pub(super) bar_stays: Option<Duration>,
    /// Whether the held weapon and its ammunition are shown between health and armor.
    pub(super) held_weapon: bool,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            style: Style::default(),
            weapon_bar: WeaponBar::default(),
            every_weapon: true,
            bar_stays: None,
            held_weapon: true,
        }
    }
}

impl Hud {
    /// The choices for how long the weapon bar stays.
    pub(super) const STAYS: [Option<Duration>; 5] = [
        None,
        Some(Duration::from_secs(1)),
        Some(Duration::from_secs(2)),
        Some(Duration::from_secs(3)),
        Some(Duration::from_secs(5)),
    ];

    pub(super) fn stay_title(stays: Option<Duration>) -> String {
        stays.map_or_else(
            || "Always".into(),
            |stays| format!("{} s after a change", stays.as_secs()),
        )
    }

    fn bar_shows(self, held_for: Duration) -> bool {
        self.bar_stays.is_none_or(|stays| held_for < stays)
    }
}

/// The parts of the picture the display takes, from its bottom and from its left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Room {
    pub(super) bottom: f32,
    pub(super) left: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Supply {
    Empty,
    Little,
    Enough,
}

fn supply(ammo: i16, full: Option<i16>) -> Supply {
    let little = full.is_some_and(|full| i32::from(ammo) * LOW_AMMUNITION <= i32::from(full));
    match ammo {
        0 => Supply::Empty,
        1.. if little => Supply::Little,
        _ => Supply::Enough,
    }
}

fn count(ammo: i16) -> String {
    if ammo < 0 {
        "∞".into()
    } else {
        ammo.to_string()
    }
}

fn needs_ammunition(weapon: Weapon) -> bool {
    !matches!(
        weapon,
        Weapon::Gauntlet | Weapon::GrapplingHook | Weapon::Hands
    )
}

/// A place of the weapon bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    weapon: Weapon,
    owned: bool,
    held: bool,
    /// The ammunition and the most of it, for a weapon that uses any.
    ammunition: Option<(i16, Option<i16>)>,
}

fn slots(player: &Player, every_weapon: bool) -> Vec<Slot> {
    (0..16)
        .filter_map(Weapon::from_number)
        .filter_map(|weapon| {
            let armament = player.arsenal.iter().find(|owned| owned.weapon == weapon);
            let owned = armament.is_some_and(|armament| armament.owned);
            let offered = every_weapon && COMMON.contains(&weapon);
            (owned || offered).then(|| Slot {
                weapon,
                owned,
                held: player.weapon == Some(weapon),
                ammunition: needs_ammunition(weapon).then(|| {
                    armament.map_or((0, None), |armament| (armament.ammo, armament.full_ammo))
                }),
            })
        })
        .collect()
}

/// The size of a place of a weapon bar that is a line.
fn line_slot(classic: bool) -> egui::Vec2 {
    if classic { TALL_SLOT } else { WIDE_SLOT }
}

/// Draws in the measures of the display.
struct Board<'a> {
    painter: &'a egui::Painter,
    icons: &'a Icons,
    unit: f32,
}

impl Board<'_> {
    fn text(
        &self,
        at: egui::Pos2,
        align: egui::Align2,
        text: &str,
        size: f32,
        color: egui::Color32,
    ) {
        let font = egui::FontId::proportional(size * self.unit);
        let shadow = egui::Color32::from_black_alpha(color.a());
        let below = at + egui::vec2(1.0, 1.0) * self.unit;
        self.painter.text(below, align, text, font.clone(), shadow);
        self.painter.text(at, align, text, font, color);
    }

    /// An icon of the game, or the words for it where the game's files lack it.
    fn icon(&self, name: Option<&'static str>, otherwise: &str, area: egui::Rect, strong: bool) {
        let tint = if strong { egui::Color32::WHITE } else { FAINT };
        if !self.icons.paint(self.painter, name, area, tint) {
            let size = area.height() / self.unit * 0.55;
            let align = egui::Align2::CENTER_CENTER;
            self.text(area.center(), align, otherwise, size, tint);
        }
    }

    /// An icon with a large number beside it, around `middle`.
    fn readout(
        &self,
        middle: egui::Pos2,
        measures: Measures,
        (name, otherwise): (Option<&'static str>, &str),
        (number, color): (&str, egui::Color32),
        bar: Option<(i16, egui::Color32)>,
    ) {
        let digits = measures.digits * self.unit;
        let panel = egui::Rect::from_center_size(middle, egui::vec2(3.4, 1.2) * digits);
        if measures.panels {
            self.painter
                .rect_filled(panel, 3.0, egui::Color32::from_black_alpha(120));
            if let Some((value, color)) = bar {
                let part = |points: i16| f32::from(points.clamp(0, 100)) / 100.0;
                let mut full = panel;
                full.set_width(panel.width() * part(value));
                self.painter
                    .rect_filled(full, 3.0, color.gamma_multiply(0.6));
                let mut beyond = panel.with_min_y(panel.bottom() - 3.0 * self.unit);
                beyond.set_width(panel.width() * part(value.saturating_sub(100)));
                self.painter.rect_filled(beyond, 0.0, color);
            }
        }
        let side = digits * 0.9;
        let icon = egui::Rect::from_center_size(
            middle - egui::vec2(digits * 1.05, 0.0),
            egui::Vec2::splat(side),
        );
        self.icon(name, otherwise, icon, true);
        let at = middle + egui::vec2(digits * 0.45, 0.0);
        let align = egui::Align2::CENTER_CENTER;
        self.text(at, align, number, measures.digits, color);
    }

    fn slot(&self, area: egui::Rect, slot: Slot, classic: bool) {
        let behind = if slot.held {
            egui::Color32::from_white_alpha(45)
        } else {
            egui::Color32::from_black_alpha(100)
        };
        self.painter.rect_filled(area, 3.0, behind);
        if slot.held {
            let stroke = egui::Stroke::new(1.0 * self.unit, egui::Color32::WHITE);
            self.painter
                .rect_stroke(area, 3.0, stroke, egui::StrokeKind::Inside);
        }
        let side = 17.0 * self.unit;
        let middle = if classic {
            area.center_bottom() - egui::vec2(0.0, side * 0.5 + 2.0 * self.unit)
        } else {
            area.left_center() + egui::vec2(side * 0.5 + 3.0 * self.unit, 0.0)
        };
        let icon = egui::Rect::from_center_size(middle, egui::Vec2::splat(side));
        let usable = slot.owned
            && slot
                .ammunition
                .is_none_or(|(ammo, full)| supply(ammo, full) != Supply::Empty);
        let (short, _) = team_status::arms((slot.weapon, None, None));
        self.icon(icons::of_weapon(slot.weapon), short, icon, usable);
        let Some((ammo, full)) = slot.ammunition else {
            return;
        };
        let color = match supply(ammo, full) {
            _ if !slot.owned => FAINT,
            Supply::Enough => egui::Color32::WHITE,
            Supply::Little | Supply::Empty => WARNING,
        };
        let (at, align) = if classic {
            let at = area.center_top() + egui::vec2(0.0, 2.0 * self.unit);
            (at, egui::Align2::CENTER_TOP)
        } else {
            let at = area.right_center() - egui::vec2(4.0 * self.unit, 0.0);
            (at, egui::Align2::RIGHT_CENTER)
        };
        self.text(at, align, &count(ammo), 12.0, color);
    }

    /// The weapon bar at a side, below what is `taken` at the top.
    fn column(&self, area: egui::Rect, taken: f32, slots: &[Slot], right: bool) {
        let size = WIDE_SLOT * self.unit;
        let step = size.y + 2.0 * self.unit;
        let height = step * slots.len() as f32;
        let centered = area.top() + area.height() * 0.43 - height / 2.0;
        let top = centered.max(taken + 8.0 * self.unit);
        let left = if right {
            area.right() - size.x - 4.0 * self.unit
        } else {
            area.left() + 4.0 * self.unit
        };
        for (row, &slot) in slots.iter().enumerate() {
            let corner = egui::pos2(left, top + step * row as f32);
            self.slot(egui::Rect::from_min_size(corner, size), slot, false);
        }
    }

    /// The weapon bar as a line that ends at `bottom`.
    fn line(&self, area: egui::Rect, bottom: f32, slots: &[Slot], classic: bool) {
        let size = line_slot(classic) * self.unit;
        let step = size.x + 2.0 * self.unit;
        let left = area.center().x - step * slots.len() as f32 / 2.0;
        for (place, &slot) in slots.iter().enumerate() {
            let corner = egui::pos2(left + step * place as f32, bottom - size.y);
            self.slot(egui::Rect::from_min_size(corner, size), slot, classic);
        }
    }

    /// The running power-ups at the right side, with the seconds they still last.
    fn powerups(&self, area: egui::Rect, inset: f32, powerups: &[ActivePowerup]) {
        let side = 28.0 * self.unit;
        for (row, active) in powerups.iter().enumerate() {
            let corner = egui::pos2(
                area.right() - inset - 8.0 * self.unit - side,
                area.center().y + (side + 4.0 * self.unit) * row as f32,
            );
            let icon = egui::Rect::from_min_size(corner, egui::Vec2::splat(side));
            let words = format!("{:?}", active.powerup);
            self.icon(icons::of_powerup(active.powerup), &words, icon, true);
            let seconds = active.left.as_millis().div_ceil(1000).to_string();
            let at = icon.left_center() - egui::vec2(5.0 * self.unit, 0.0);
            let align = egui::Align2::RIGHT_CENTER;
            self.text(at, align, &seconds, 20.0, egui::Color32::WHITE);
        }
    }
}

/// Draws the display of a player, with what is `taken` at the top left left free. Gives the room it
/// takes, or `None` if it is switched off.
pub(super) fn draw(
    painter: &egui::Painter,
    (area, taken): (egui::Rect, f32),
    (hud, icons): (Hud, &Icons),
    player: &Player,
) -> Option<Room> {
    let measures = hud.style.measures()?;
    let unit = (area.height() / 480.0).min(area.width() / 640.0);
    let board = Board {
        painter,
        icons,
        unit,
    };
    let digits = measures.digits * unit;
    let middle = egui::pos2(area.center().x, area.bottom() - 6.0 * unit - digits * 0.6);
    let mut top = middle.y - digits * 0.6;
    let mut room_left = 0.0;
    if player.alive {
        let apart = egui::vec2(digits * 3.7, 0.0);
        let health_color = if player.health <= LOW_HEALTH {
            WARNING
        } else {
            egui::Color32::WHITE
        };
        board.readout(
            middle - apart,
            measures,
            (Some(icons::HEALTH), "+"),
            (&player.health.to_string(), health_color),
            Some((player.health, HEALTH_BAR)),
        );
        board.readout(
            middle + apart,
            measures,
            (Some(icons::ARMOR), "A"),
            (&player.armor.to_string(), egui::Color32::WHITE),
            Some((player.armor, ARMOR_BAR)),
        );
        if let Some(weapon) = player.weapon.filter(|_| hud.held_weapon) {
            let ammunition = player.ammo.filter(|_| needs_ammunition(weapon));
            let (number, color) = ammunition.map_or_else(
                || (String::new(), egui::Color32::WHITE),
                |ammo| {
                    let color = match supply(ammo, player.full_ammo) {
                        Supply::Enough => egui::Color32::WHITE,
                        Supply::Little | Supply::Empty => WARNING,
                    };
                    (count(ammo), color)
                },
            );
            let (short, _) = team_status::arms((weapon, None, None));
            board.readout(
                middle,
                measures,
                (icons::of_weapon(weapon), short),
                (&number, color),
                None,
            );
        }
        let slots = slots(player, hud.every_weapon);
        let listed = hud.bar_shows(player.weapon_held_for);
        let beside = (WIDE_SLOT.x + 4.0) * unit;
        let mut inset = 0.0;
        match hud.weapon_bar {
            WeaponBar::Off => {}
            // The room stays taken while the bar is away, so that nothing else jumps.
            WeaponBar::Left => {
                if listed {
                    board.column(area, taken, &slots, false);
                }
                room_left = beside;
            }
            WeaponBar::Right => {
                if listed {
                    board.column(area, taken, &slots, true);
                }
                inset = beside;
            }
            WeaponBar::Bottom | WeaponBar::Classic => {
                let classic = hud.weapon_bar == WeaponBar::Classic;
                top -= 4.0 * unit;
                if listed {
                    board.line(area, top, &slots, classic);
                }
                top -= line_slot(classic).y * unit;
            }
        }
        board.powerups(area, inset, &player.powerups);
    }
    let name = egui::pos2(area.center().x, top - 3.0 * unit);
    let style = NameStyle {
        font: 14.0 * board.unit,
        ordinary: egui::Color32::WHITE,
        strength: 1.0,
    };
    let suffix = if player.alive { "" } else { "   dead" };
    let galley = names::layout(board.painter, (&player.colored_name, suffix), style);
    let shadow = egui::vec2(1.0, 1.0) * board.unit;
    let anchor = (name, egui::Align2::CENTER_BOTTOM);
    names::paint(board.painter, anchor, galley, Some(shadow));
    Some(Room {
        bottom: area.bottom() - name.y + 18.0 * unit,
        left: room_left,
    })
}

#[cfg(test)]
mod hud_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::scene::Armament;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes::player;

    #[rstest]
    #[case::none(0, Some(25), Supply::Empty)]
    #[case::a_fifth(5, Some(25), Supply::Little)]
    #[case::more(6, Some(25), Supply::Enough)]
    #[case::most_unknown(1, None, Supply::Enough)]
    #[case::endless(-1, Some(25), Supply::Enough)]
    fn little_ammunition_stands_out(
        #[case] ammo: i16,
        #[case] full: Option<i16>,
        #[case] expected: Supply,
    ) {
        assert_eq!(supply(ammo, full), expected);
    }

    fn armed() -> Player {
        let armament = |weapon, ammo| Armament {
            weapon,
            owned: weapon != Weapon::Plasmagun,
            ammo,
            full_ammo: Some(25),
        };
        Player {
            arsenal: vec![
                armament(Weapon::Gauntlet, -1),
                armament(Weapon::Railgun, 10),
                armament(Weapon::Plasmagun, 30),
                armament(Weapon::Chaingun, 40),
            ],
            ..player(0)
        }
    }

    #[test]
    fn the_weapon_bar_can_keep_to_the_owned_weapons() {
        let owned = slots(&armed(), false);

        let weapons: Vec<Weapon> = owned.iter().map(|slot| slot.weapon).collect();
        assert_eq!(
            weapons,
            [Weapon::Gauntlet, Weapon::Railgun, Weapon::Chaingun]
        );
        assert_eq!(owned[0].ammunition, None);
        assert_eq!(
            owned[1],
            Slot {
                weapon: Weapon::Railgun,
                owned: true,
                held: true,
                ammunition: Some((10, Some(25))),
            }
        );
    }

    #[test]
    fn the_full_weapon_bar_has_a_place_for_every_common_weapon() {
        let every = slots(&armed(), true);

        assert_eq!(every.len(), COMMON.len() + 1);
        assert_eq!(every.iter().filter(|slot| slot.owned).count(), 3);
    }

    #[rstest]
    #[case::always(None, 60_000, true)]
    #[case::just_changed(Some(2), 500, true)]
    #[case::long_held(Some(2), 2000, false)]
    fn the_weapon_bar_stays_as_long_as_wanted(
        #[case] stays: Option<u64>,
        #[case] held_for: u64,
        #[case] expected: bool,
    ) {
        let hud = Hud {
            bar_stays: stays.map(Duration::from_secs),
            ..Hud::default()
        };

        assert_eq!(hud.bar_shows(Duration::from_millis(held_for)), expected);
    }

    #[rstest]
    #[case::off(Style::Off, WeaponBar::Left, None)]
    #[case::left(Style::Normal, WeaponBar::Left, Some(true))]
    #[case::right(Style::Small, WeaponBar::Right, Some(false))]
    #[case::bottom(Style::Large, WeaponBar::Bottom, Some(false))]
    #[case::classic(Style::Normal, WeaponBar::Classic, Some(false))]
    #[cfg_attr(
        miri,
        ignore = "the font rasterizer of egui casts bytes to u32, which panics with the minimal alignment of Miri"
    )]
    fn the_display_tells_the_room_it_takes(
        #[case] style: Style,
        #[case] weapon_bar: WeaponBar,
        #[case] takes_the_left: Option<bool>,
    ) {
        let context = egui::Context::default();
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
        let hud = Hud {
            style,
            weapon_bar,
            every_weapon: true,
            ..Hud::default()
        };
        let mut room = None;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            let icons = Icons::default();
            room = draw(&painter, (area, 0.0), (hud, &icons), &armed());
        });

        output.textures_delta.clear();
        assert_eq!(room.map(|room| room.left > 0.0), takes_the_left);
        assert_eq!(output.shapes.is_empty(), style == Style::Off);
    }
}
