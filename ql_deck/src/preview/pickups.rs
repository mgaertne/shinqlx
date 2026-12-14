//! Tells what the followed player has just picked up.

use core::time::Duration;

use eframe::egui;
use ql_sqx::scene::{Effect, Occurrence};

use super::icons::Icons;

/// How long the message stays, like in the game.
pub(super) const STAYS: Duration = Duration::from_secs(3);
const FADES: Duration = Duration::from_millis(300);

/// The name and the icon of an item of this kind.
pub(super) fn item(kind: u32) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        1 => ("Armor Shard", "iconr_shard"),
        2 => ("Yellow Armor", "iconr_yellow"),
        3 => ("Red Armor", "iconr_red"),
        4 => ("Green Armor", "iconr_green"),
        5 => ("5 Health", "iconh_green"),
        6 => ("25 Health", "iconh_yellow"),
        7 => ("50 Health", "iconh_red"),
        8 => ("Mega Health", "iconh_mega"),
        9 => ("Gauntlet", "iconw_gauntlet"),
        10 => ("Shotgun", "iconw_shotgun"),
        11 => ("Machine Gun", "iconw_machinegun"),
        12 => ("Grenade Launcher", "iconw_grenade"),
        13 => ("Rocket Launcher", "iconw_rocket"),
        14 => ("Lightning Gun", "iconw_lightning"),
        15 => ("Railgun", "iconw_railgun"),
        16 => ("Plasma Gun", "iconw_plasma"),
        17 => ("BFG10K", "iconw_bfg"),
        18 => ("Grappling Hook", "iconw_grapple"),
        19 => ("Shells", "icona_shotgun"),
        20 => ("Bullets", "icona_machinegun"),
        21 => ("Grenades", "icona_grenade"),
        22 => ("Cells", "icona_plasma"),
        23 => ("Lightning", "icona_lightning"),
        24 => ("Rockets", "icona_rocket"),
        25 => ("Slugs", "icona_railgun"),
        26 => ("BFG Ammo", "icona_bfg"),
        27 => ("Personal Teleporter", "teleporter"),
        28 => ("Medkit", "medkit"),
        29 => ("Quad Damage", "quad"),
        30 => ("Battle Suit", "envirosuit"),
        31 => ("Haste", "haste"),
        32 => ("Invisibility", "invis"),
        33 => ("Regeneration", "regen"),
        34 => ("Flight", "flight"),
        35 => ("Red Flag", "iconf_red"),
        36 => ("Blue Flag", "iconf_blue"),
        37 => ("Kamikaze", "kamikaze"),
        39 => ("Invulnerability", "invulnerability"),
        40 => ("Nails", "ammo_nailgun"),
        41 => ("Proximity Mines", "ammo_proxmine"),
        42 => ("Chaingun Belt", "ammo_chaingun"),
        43 => ("Scout", "scout"),
        44 => ("Guard", "guard"),
        45 => ("Damage", "doubler"),
        46 => ("Armor Regen", "armor_regen"),
        47 => ("Neutral Flag", "iconf_ntrl"),
        48 => ("Red Skull", "skull_red"),
        49 => ("Blue Skull", "skull_blue"),
        50 => ("Nailgun", "nailgun128"),
        51 => ("Prox Launcher", "proxmine"),
        52 => ("Chaingun", "chaingun128"),
        54 => ("Heavy Machinegun", "weap_hmg"),
        55 => ("Heavy Bullets", "ammo_hmg"),
        56 => ("Ammo Pack", "ammo_pack"),
        57 => ("Silver Key", "key_silver"),
        58 => ("Gold Key", "key_gold"),
        _ => return None,
    })
}

/// The kind of item `client` picked up last, with the time since then.
fn latest(occurrences: &[Occurrence], client: u8, time: Duration) -> Option<(u32, Duration)> {
    occurrences.iter().rev().find_map(|occurrence| {
        let Effect::Pickup(kind) = occurrence.effect else {
            return None;
        };
        let age = time.saturating_sub(occurrence.at);
        (occurrence.client == Some(client) && age < STAYS).then_some((kind, age))
    })
}

/// Draws the message above `bottom`, from what happened in the last [`STAYS`] up to `time`.
pub(super) fn draw(
    painter: &egui::Painter,
    (area, bottom): (egui::Rect, f32),
    (occurrences, icons): (&[Occurrence], &Icons),
    (client, time): (u8, Duration),
) {
    let Some((kind, age)) = latest(occurrences, client, time) else {
        return;
    };
    let Some((name, icon)) = item(kind) else {
        return;
    };
    let unit = (area.height() / 480.0).min(area.width() / 640.0);
    let strength = ((STAYS - age).as_secs_f32() / FADES.as_secs_f32()).min(1.0);
    let color = egui::Color32::WHITE.gamma_multiply(strength);
    let shadow = egui::Color32::BLACK.gamma_multiply(strength);
    let font = egui::FontId::proportional(14.0 * unit);
    let galley = painter.layout_no_wrap(name.into(), font.clone(), color);
    let side = 20.0 * unit;
    let gap = 5.0 * unit;
    let left = area.center().x - (side + gap + galley.size().x) / 2.0;
    let middle = bottom - side / 2.0;
    let picture = egui::Rect::from_min_size(
        egui::pos2(left, middle - side / 2.0),
        egui::Vec2::splat(side),
    );
    // Without the icon the name alone tells it.
    icons.paint(painter, Some(icon), picture, color);
    let at = egui::pos2(left + side + gap, middle);
    let below = at + egui::vec2(1.0, 1.0) * unit;
    let align = egui::Align2::LEFT_CENTER;
    painter.text(below, align, name, font.clone(), shadow);
    painter.text(at, align, name, font, color);
}

#[cfg(test)]
mod pickups_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::just_now(0, 5500, Some(24))]
    #[case::gone(0, 8000, None)]
    #[case::of_another(1, 5500, None)]
    fn only_the_latest_own_pickup_is_told(
        #[case] client: u8,
        #[case] time: u64,
        #[case] expected: Option<u32>,
    ) {
        let picked = |at, kind| Occurrence {
            at: Duration::from_millis(at),
            client: Some(0),
            position: [0.0; 3],
            effect: Effect::Pickup(kind),
        };
        let occurrences = [picked(4000, 8), picked(5000, 24)];

        let latest = latest(&occurrences, client, Duration::from_millis(time));

        assert_eq!(latest.map(|(kind, _)| kind), expected);
    }

    #[test]
    fn every_item_of_the_game_has_a_name() {
        let unnamed: Vec<u32> = (1..=58).filter(|&kind| item(kind).is_none()).collect();

        assert_eq!(unnamed, [38, 53]);
    }
}
