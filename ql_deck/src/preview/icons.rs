//! The little pictures of the game, for the head-up display and the team status.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::io::Cursor;

use eframe::egui;
use image::{ImageFormat, ImageReader, Limits};
use ql_sqx::Weapon;
use ql_sqx::scene::Powerup;

use super::pickups;
use crate::map::AssetSource;

pub(super) const HEALTH: &str = "iconh_yellow";
pub(super) const ARMOR: &str = "iconr_yellow";

/// The widest and highest icon that is taken, far more than the game has.
const LARGEST_SIDE: u32 = 512;

pub(super) fn of_weapon(weapon: Weapon) -> Option<&'static str> {
    Some(match weapon {
        Weapon::Gauntlet => "iconw_gauntlet",
        Weapon::Machinegun => "iconw_machinegun",
        Weapon::Shotgun => "iconw_shotgun",
        Weapon::GrenadeLauncher => "iconw_grenade",
        Weapon::RocketLauncher => "iconw_rocket",
        Weapon::LightningGun => "iconw_lightning",
        Weapon::Railgun => "iconw_railgun",
        Weapon::Plasmagun => "iconw_plasma",
        Weapon::Bfg => "iconw_bfg",
        Weapon::GrapplingHook => "iconw_grapple",
        Weapon::Nailgun => "nailgun128",
        Weapon::ProximityLauncher => "proxmine",
        Weapon::Chaingun => "chaingun128",
        Weapon::HeavyMachinegun => "weap_hmg",
        _ => return None,
    })
}

pub(super) fn of_powerup(powerup: Powerup) -> Option<&'static str> {
    Some(match powerup {
        Powerup::Quad => "quad",
        Powerup::BattleSuit => "envirosuit",
        Powerup::Haste => "haste",
        Powerup::Invisibility => "invis",
        Powerup::Regeneration => "regen",
        Powerup::Flight => "flight",
        Powerup::Invulnerability => "invulnerability",
        _ => return None,
    })
}

fn wanted() -> impl Iterator<Item = &'static str> {
    (0..16)
        .filter_map(Weapon::from_number)
        .filter_map(of_weapon)
        .chain(Powerup::ALL.into_iter().filter_map(of_powerup))
        .chain([HEALTH, ARMOR])
        .chain((1..=58).filter_map(pickups::item).map(|(_, icon)| icon))
        .collect::<BTreeSet<_>>()
        .into_iter()
}

fn path(name: &str) -> String {
    format!("icons/{name}.png")
}

fn decode(content: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = ImageReader::with_format(Cursor::new(content), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &picture))
}

/// The icons that were found, by their names.
#[derive(Debug, Default)]
pub(crate) struct Icons(BTreeMap<&'static str, Arc<egui::ColorImage>>);

impl Icons {
    /// Loads those of the icons that are there. Without them the display writes names instead.
    pub(crate) fn load(source: &dyn AssetSource) -> Self {
        let names: Vec<&str> = wanted().collect();
        let paths: Vec<String> = names.iter().map(|name| path(name)).collect();
        let Ok(files) = source.files(&paths) else {
            return Self::default();
        };
        Self(
            names
                .into_iter()
                .filter_map(|name| {
                    let picture = decode(files.get(&path(name))?)?;
                    Some((name, Arc::new(picture)))
                })
                .collect(),
        )
    }

    /// Paints an icon into `area`. Gives `false` where the files of the game lack it.
    pub(super) fn paint(
        &self,
        painter: &egui::Painter,
        name: Option<&'static str>,
        area: egui::Rect,
        tint: egui::Color32,
    ) -> bool {
        let Some(texture) = name.and_then(|name| self.texture(painter.ctx(), name)) else {
            return false;
        };
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), area, whole, tint);
        true
    }

    /// The texture of an icon in a context, uploaded when it is first asked for.
    fn texture(&self, context: &egui::Context, name: &'static str) -> Option<egui::TextureHandle> {
        let picture = self.0.get(name)?;
        let id = egui::Id::unique(("icon of the game", name));
        type Held = (Arc<egui::ColorImage>, egui::TextureHandle);
        if let Some((of, texture)) = context.data(|data| data.get_temp::<Held>(id))
            && Arc::ptr_eq(&of, picture)
        {
            return Some(texture);
        }
        let image = egui::ImageData::Color(Arc::clone(picture));
        let texture = context.load_texture(name, image, egui::TextureOptions::LINEAR);
        let held: Held = (Arc::clone(picture), texture.clone());
        context.data_mut(|data| data.insert_temp(id, held));
        Some(texture)
    }
}

#[cfg(test)]
mod icons_tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::map::MapError;

    struct OneIcon;

    impl AssetSource for OneIcon {
        fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
            Ok(Vec::new())
        }

        fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
            let mut picture = Cursor::new(Vec::new());
            image::RgbaImage::new(2, 2)
                .write_to(&mut picture, ImageFormat::Png)
                .expect("written");
            Ok(names
                .iter()
                .filter(|name| *name == "icons/quad.png")
                .map(|name| (name.clone(), picture.get_ref().clone()))
                .collect())
        }
    }

    #[test]
    fn the_icons_that_are_there_are_taken() {
        let icons = Icons::load(&OneIcon);
        let context = egui::Context::default();

        assert_eq!(Vec::from_iter(icons.0.keys().copied()), ["quad"]);
        let first = icons.texture(&context, "quad").expect("a texture");
        let again = icons.texture(&context, "quad").expect("a texture");
        assert_eq!(first.id(), again.id());
        assert!(icons.texture(&context, HEALTH).is_none());
    }
}
