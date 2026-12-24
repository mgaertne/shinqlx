//! The models a recording needs, read from the files of the game.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::map::{AssetSource, MapError, Texture, textures};
use crate::model::animation::Animations;
use crate::model::character::{Character, Gun};
use crate::model::md3::Model;
use crate::model::mesh::{Cover, Mesh};

/// The player model for those whose own one is not there.
const SUBSTITUTE: &str = "sarge";
const PLAIN_SKIN: &str = "default";
const HALVES: [&str; 3] = ["lower", "upper", "head"];
/// The weapons by the numbers the game gives them, as paths without ending.
const GUNS: [(u32, &str); 14] = [
    (1, "models/weapons2/gauntlet/gauntlet"),
    (2, "models/weapons2/machinegun/machinegun"),
    (3, "models/weapons2/shotgun/shotgun"),
    (4, "models/weapons2/grenadel/grenadel"),
    (5, "models/weapons2/rocketl/rocketl"),
    (6, "models/weapons2/lightning/lightning"),
    (7, "models/weapons2/railgun/railgun"),
    (8, "models/weapons2/plasma/plasma"),
    (9, "models/weapons2/bfg/bfg"),
    (10, "models/weapons2/grapple/grapple"),
    (11, "models/weapons/nailgun/nailgun"),
    (12, "models/weapons/proxmine/proxmine"),
    (13, "models/weapons/vulcan/vulcan"),
    (14, "models/weapons3/hmg/hmg"),
];
/// The items that are not weapons, by the numbers the game gives them. The glass around some of
/// them is left out, so that what it holds can be seen.
const ITEMS: [(u32, &str); 42] = [
    (1, "armor/shard"),
    (2, "armor/armor_yel"),
    (3, "armor/armor_red"),
    (4, "armor/armor_grn"),
    (5, "health/small_cross"),
    (6, "health/medium_cross"),
    (7, "health/large_cross"),
    (8, "health/mega_cross"),
    (19, "ammo/shotgunam"),
    (20, "ammo/machinegunam"),
    (21, "ammo/grenadeam"),
    (22, "ammo/plasmaam"),
    (23, "ammo/lightningam"),
    (24, "ammo/rocketam"),
    (25, "ammo/railgunam"),
    (26, "ammo/bfgam"),
    (27, "holdable/teleporter"),
    (28, "holdable/medkit"),
    (29, "instant/quad"),
    (30, "instant/enviro"),
    (31, "instant/haste"),
    (32, "instant/invis"),
    (33, "instant/regen"),
    (34, "instant/flight"),
    (35, "/flags/r_flag"),
    (36, "/flags/b_flag"),
    (37, "kamikazi"),
    (38, "holdable/porter"),
    (39, "holdable/invulnerability"),
    (40, "ammo/nailgunam"),
    (41, "ammo/proxmineam"),
    (42, "ammo/chaingunam"),
    (43, "scout"),
    (44, "guard"),
    (45, "doubler"),
    (46, "ammo"),
    (47, "/flags/n_flag"),
    (55, "ammo/hmgam"),
    (56, "ammo/ammopack"),
    (57, "keys/key_silver"),
    (58, "keys/key_gold"),
    (59, "keys/key_master"),
];
/// The projectiles that are models, by the number of their weapon.
const FLYING_MODELS: [(u32, &str); 3] = [
    (4, "models/ammo/grenade1.md3"),
    (5, "models/ammo/rocket/rocket.md3"),
    (9, "models/weaphits/bfg.md3"),
];
/// The projectiles that are pictures facing the viewer: weapon, picture, radius.
const FLYING_SPRITES: [(u32, &str, f32); 1] = [(8, "sprites/plasmaa", 12.0)];
/// The explosions: weapon, pictures, pictures per second, radius.
const EXPLOSIONS: [(u32, &[&str], f32, f32); 4] = [
    (
        4,
        &[
            "models/weaphits/glboom/glboom_1",
            "models/weaphits/glboom/glboom_2",
            "models/weaphits/glboom/glboom_3",
        ],
        5.0,
        48.0,
    ),
    (
        5,
        &[
            "models/weaphits/rlboom/rlboom_1",
            "models/weaphits/rlboom/rlboom_2",
            "models/weaphits/rlboom/rlboom_3",
            "models/weaphits/rlboom/rlboom_4",
            "models/weaphits/rlboom/rlboom_5",
            "models/weaphits/rlboom/rlboom_6",
            "models/weaphits/rlboom/rlboom_7",
            "models/weaphits/rlboom/rlboom_8",
        ],
        10.0,
        56.0,
    ),
    (8, &["models/weaphits/plasmaboom"], 4.0, 20.0),
    (
        9,
        &[
            "models/weaphits/bfgboom/bfgboom_1",
            "models/weaphits/bfgboom/bfgboom_2",
            "models/weaphits/bfgboom/bfgboom_3",
        ],
        5.0,
        64.0,
    ),
];

/// A player model in one of its skins.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Appearance {
    model: String,
    skin: String,
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_-".contains(character))
}

impl Appearance {
    /// From the model setting of a player like `sarge/bright`. A `uniform` like the color of a team
    /// replaces the skin of the setting.
    pub fn new(setting: &str, uniform: Option<&str>) -> Self {
        let setting = setting.to_ascii_lowercase();
        let (model, skin) = setting.split_once('/').unwrap_or((&setting, PLAIN_SKIN));
        let or = |name: &str, other: &str| if plain_name(name) { name } else { other }.to_string();
        Self {
            model: or(model, SUBSTITUTE),
            skin: uniform.map_or_else(|| or(skin, PLAIN_SKIN), ToString::to_string),
        }
    }

    fn file(&self, name: &str) -> String {
        format!("models/players/{}/{name}", self.model)
    }

    fn skin_file(&self, half: &str, skin: &str) -> String {
        self.file(&format!("{half}_{skin}.skin"))
    }

    /// The same, then with the plain skin, then the substitute.
    fn substitutes(&self) -> [Self; 4] {
        let with = |model: &str, skin: &str| Self {
            model: model.into(),
            skin: skin.into(),
        };
        [
            self.clone(),
            with(&self.model, PLAIN_SKIN),
            with(SUBSTITUTE, &self.skin),
            with(SUBSTITUTE, PLAIN_SKIN),
        ]
    }

    fn files(&self) -> impl Iterator<Item = String> + '_ {
        HALVES
            .into_iter()
            .flat_map(|half| {
                [
                    self.file(&format!("{half}.md3")),
                    self.skin_file(half, &self.skin),
                    self.skin_file(half, PLAIN_SKIN),
                ]
            })
            .chain([self.file("animation.cfg")])
    }
}

/// A projectile in flight.
#[derive(Debug, Clone, PartialEq)]
pub enum Projectile {
    /// A model that points where it flies.
    Model(Mesh),
    /// A glowing picture that faces the viewer.
    Sprite {
        /// The picture.
        cover: Cover,
        /// Half of its width.
        radius: f32,
    },
}

/// The pictures of an explosion.
#[derive(Debug, Clone, PartialEq)]
pub struct Explosion {
    /// The pictures one after the other.
    pub frames: Vec<Cover>,
    /// How many pictures are shown in a second.
    pub rate: f32,
    /// Half of its width.
    pub radius: f32,
}

/// All models and their pictures.
#[derive(Debug, Default)]
pub struct Library {
    textures: Vec<Texture>,
    characters: BTreeMap<Appearance, Character>,
    guns: BTreeMap<u32, Gun>,
    items: BTreeMap<u32, Mesh>,
    projectiles: BTreeMap<u32, Projectile>,
    explosions: BTreeMap<u32, Explosion>,
}

/// A material name as pictures are looked up by.
fn material(name: &str) -> String {
    let name = name.trim().replace('\\', "/").to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((stem, "tga" | "jpg" | "jpeg" | "png")) => stem.into(),
        _ => name,
    }
}

/// The materials of the surfaces a skin file names.
fn skin(content: &[u8]) -> BTreeMap<String, String> {
    String::from_utf8_lossy(content)
        .lines()
        .filter_map(|line| line.split_once(','))
        .map(|(surface, name)| (surface.trim().to_ascii_lowercase(), material(name)))
        .collect()
}

/// A model whose covers are not known yet, with the material of each surface.
struct Unpainted {
    model: Model,
    materials: Vec<Option<String>>,
}

impl Unpainted {
    fn read(files: &BTreeMap<String, Vec<u8>>, path: &str) -> Option<Self> {
        let model = Model::parse(files.get(path)?).ok()?;
        let materials = model
            .surfaces
            .iter()
            .map(|surface| Some(material(&surface.shader)))
            .collect();
        Some(Self { model, materials })
    }

    /// Takes the materials from a skin; a surface it names without one is not drawn.
    fn dressed(mut self, skin: &BTreeMap<String, String>) -> Self {
        for (surface, material) in self.model.surfaces.iter().zip(&mut self.materials) {
            if let Some(chosen) = skin.get(&surface.name) {
                *material =
                    (!chosen.is_empty() && !chosen.ends_with("nodraw")).then(|| chosen.clone());
            }
        }
        self
    }
}

/// Numbers the materials that are used.
#[derive(Default)]
struct Materials {
    names: Vec<String>,
    numbers: BTreeMap<String, usize>,
}

impl Materials {
    fn number(&mut self, name: &str) -> usize {
        if let Some(&number) = self.numbers.get(name) {
            return number;
        }
        let number = self.names.len();
        self.names.push(name.into());
        self.numbers.insert(name.into(), number);
        number
    }

    fn mesh(&mut self, unpainted: Unpainted) -> Mesh {
        let covers = unpainted
            .materials
            .iter()
            .map(|material| match material.as_deref() {
                None => Cover::Nothing,
                Some("") => Cover::Plain,
                Some(name) => Cover::Picture(self.number(name)),
            })
            .collect();
        Mesh {
            model: unpainted.model,
            covers,
        }
    }
}

/// Where the model of an item is: among the power-ups, or else in the folder of all models.
fn item_file(name: &str) -> String {
    match name.strip_prefix('/') {
        Some(elsewhere) => format!("models/{elsewhere}.md3"),
        None => format!("models/powerups/{name}.md3"),
    }
}

fn wanted_files(appearances: &BTreeSet<Appearance>) -> Vec<String> {
    let characters = appearances
        .iter()
        .flat_map(Appearance::substitutes)
        .flat_map(|appearance| appearance.files().collect::<Vec<_>>());
    let guns = GUNS.into_iter().flat_map(|(_, stem)| {
        ["", "_barrel", "_flash", "_hand"].map(|part| format!("{stem}{part}.md3"))
    });
    let flying = FLYING_MODELS.into_iter().map(|(_, path)| path.to_string());
    let items = ITEMS.into_iter().map(|(_, name)| item_file(name));
    let wanted: BTreeSet<String> = characters.chain(guns).chain(flying).chain(items).collect();
    wanted.into_iter().collect()
}

fn character(
    files: &BTreeMap<String, Vec<u8>>,
    appearance: &Appearance,
    materials: &mut Materials,
) -> Option<Character> {
    let mut half = |half: &str| {
        let unpainted = Unpainted::read(files, &appearance.file(&format!("{half}.md3")))?;
        let dress = files.get(&appearance.skin_file(half, &appearance.skin))?;
        Some(materials.mesh(unpainted.dressed(&skin(dress))))
    };
    let [lower, upper, head] = HALVES.map(&mut half);
    Some(Character {
        lower: lower?,
        upper: upper?,
        head: head?,
        animations: Animations::parse(files.get(&appearance.file("animation.cfg"))?),
    })
}

impl Library {
    /// Reads the models of the players with these appearances, of all weapons and projectiles. What
    /// is not there or cannot be read is left out.
    pub fn load(
        appearances: &BTreeSet<Appearance>,
        source: &dyn AssetSource,
    ) -> Result<Self, MapError> {
        let files = source.files(&wanted_files(appearances))?;
        let mut materials = Materials::default();
        let characters = appearances
            .iter()
            .flat_map(Appearance::substitutes)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|appearance| {
                let found = character(&files, &appearance, &mut materials)?;
                Some((appearance, found))
            })
            .collect();
        let mut mesh =
            |path: &str| Unpainted::read(&files, path).map(|unpainted| materials.mesh(unpainted));
        let guns = GUNS
            .into_iter()
            .filter_map(|(weapon, stem)| {
                let gun = Gun {
                    body: mesh(&format!("{stem}.md3"))?,
                    barrel: mesh(&format!("{stem}_barrel.md3")),
                    flash: mesh(&format!("{stem}_flash.md3")),
                    hand: mesh(&format!("{stem}_hand.md3")),
                };
                Some((weapon, gun))
            })
            .collect();
        let items = ITEMS
            .into_iter()
            .filter_map(|(kind, name)| Some((kind, mesh(&item_file(name))?)))
            .collect();
        let mut projectiles: BTreeMap<u32, Projectile> = FLYING_MODELS
            .into_iter()
            .filter_map(|(weapon, path)| Some((weapon, Projectile::Model(mesh(path)?))))
            .collect();
        projectiles.extend(FLYING_SPRITES.map(|(weapon, picture, radius)| {
            let cover = Cover::Picture(materials.number(picture));
            (weapon, Projectile::Sprite { cover, radius })
        }));
        let explosions = EXPLOSIONS
            .into_iter()
            .map(|(weapon, pictures, rate, radius)| {
                let frames = pictures
                    .iter()
                    .map(|picture| Cover::Picture(materials.number(picture)))
                    .collect();
                let explosion = Explosion {
                    frames,
                    rate,
                    radius,
                };
                (weapon, explosion)
            })
            .collect();
        let mut library = Self {
            textures: Vec::new(),
            characters,
            guns,
            items,
            projectiles,
            explosions,
        };
        library.paint(textures(&materials.names, source)?);
        Ok(library)
    }

    /// Keeps the pictures that were found and renumbers the covers.
    fn paint(&mut self, found: Vec<Option<Texture>>) {
        let mut kept = Vec::new();
        let numbers: Vec<Cover> = found
            .into_iter()
            .map(|texture| {
                texture.map_or(Cover::Plain, |texture| {
                    kept.push(texture);
                    Cover::Picture(kept.len() - 1)
                })
            })
            .collect();
        let renumber = |cover: &mut Cover| {
            if let Cover::Picture(number) = *cover {
                *cover = numbers.get(number).copied().unwrap_or(Cover::Plain);
            }
        };
        let characters = self.characters.values_mut().flat_map(|character| {
            [
                &mut character.lower,
                &mut character.upper,
                &mut character.head,
            ]
        });
        let guns = self.guns.values_mut().flat_map(|gun| {
            core::iter::once(&mut gun.body)
                .chain(&mut gun.barrel)
                .chain(&mut gun.flash)
                .chain(&mut gun.hand)
        });
        for mesh in characters.chain(guns).chain(self.items.values_mut()) {
            mesh.covers.iter_mut().for_each(renumber);
        }
        for projectile in self.projectiles.values_mut() {
            match projectile {
                Projectile::Model(mesh) => mesh.covers.iter_mut().for_each(renumber),
                Projectile::Sprite { cover, .. } => renumber(cover),
            }
        }
        for explosion in self.explosions.values_mut() {
            explosion.frames.iter_mut().for_each(renumber);
        }
        self.textures = kept;
    }

    /// The pictures the covers number.
    pub fn textures(&self) -> &[Texture] {
        &self.textures
    }

    /// Whether there is no model at all.
    pub fn is_empty(&self) -> bool {
        self.characters.is_empty() && self.guns.is_empty()
    }

    /// The player model of an appearance or the closest one there is.
    pub fn character(&self, appearance: &Appearance) -> Option<&Character> {
        appearance
            .substitutes()
            .iter()
            .find_map(|appearance| self.characters.get(appearance))
    }

    /// The model of a weapon.
    pub fn gun(&self, weapon: u32) -> Option<&Gun> {
        self.guns.get(&weapon)
    }

    /// The model of an item that is not a weapon.
    pub fn item(&self, kind: u32) -> Option<&Mesh> {
        self.items.get(&kind)
    }

    /// What a weapon shoots, if it can be seen flying.
    pub fn projectile(&self, weapon: u32) -> Option<&Projectile> {
        self.projectiles.get(&weapon)
    }

    /// The explosion of a projectile.
    pub fn explosion(&self, weapon: u32) -> Option<&Explosion> {
        self.explosions.get(&weapon)
    }
}

#[cfg(test)]
mod library_tests {
    use std::io::Cursor;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::model::test_models;

    struct Invented(BTreeMap<String, Vec<u8>>);

    impl AssetSource for Invented {
        fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
            Ok(Vec::new())
        }

        fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
            Ok(names
                .iter()
                .filter_map(|name| Some((name.clone(), self.0.get(name)?.clone())))
                .collect())
        }
    }

    fn picture() -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([7, 7, 7, 255]))
            .write_to(&mut file, image::ImageFormat::Png)
            .expect("encoded");
        file.into_inner()
    }

    fn game() -> Invented {
        let model = test_models::md3(&[], "models/invented/shader.tga", 1);
        let mut files = BTreeMap::new();
        for half in HALVES {
            let folder = "models/players/sarge";
            files.insert(format!("{folder}/{half}.md3"), model.clone());
            files.insert(
                format!("{folder}/{half}_default.skin"),
                b"tag_head,\nBODY, models\\players\\sarge\\Band.tga\n".into(),
            );
            files.insert(format!("{folder}/{half}_red.skin"), b"body,\n".into());
        }
        files.insert("models/players/sarge/animation.cfg".into(), Vec::new());
        files.insert("models/players/sarge/band.png".into(), picture());
        files.insert("models/weapons2/railgun/railgun.md3".into(), model);
        files.insert("sprites/plasmaa.png".into(), picture());
        Invented(files)
    }

    #[rstest]
    #[case::plain("Keel", None, "keel", "default")]
    #[case::with_skin("keel/bright", None, "keel", "bright")]
    #[case::uniform("keel/bright", Some("blue"), "keel", "blue")]
    #[case::not_a_name("../x/..", None, "sarge", "default")]
    fn appearances_come_from_the_setting(
        #[case] setting: &str,
        #[case] uniform: Option<&str>,
        #[case] model: &str,
        #[case] skin: &str,
    ) {
        let appearance = Appearance::new(setting, uniform);

        assert_eq!((&*appearance.model, &*appearance.skin), (model, skin));
    }

    #[test]
    fn what_is_there_is_loaded_and_the_rest_substituted() {
        let wanted = BTreeSet::from([
            Appearance::new("unknown", None),
            Appearance::new("sarge", Some("red")),
        ]);

        let library = Library::load(&wanted, &game()).expect("loaded");

        assert_eq!(library.textures().len(), 2);
        let unknown = library
            .character(&Appearance::new("unknown", None))
            .expect("substituted");
        assert!(matches!(unknown.head.covers[..], [Cover::Picture(_)]));
        let red = library
            .character(&Appearance::new("sarge", Some("red")))
            .expect("loaded");
        assert_eq!(red.head.covers, [Cover::Nothing]);
        assert_eq!(
            library.gun(7).expect("a railgun").body.covers,
            [Cover::Plain]
        );
        assert_eq!(library.gun(5), None);
        assert!(matches!(
            library.projectile(8),
            Some(Projectile::Sprite {
                cover: Cover::Picture(_),
                ..
            })
        ));
        assert_eq!(
            library.explosion(5).expect("listed").frames[0],
            Cover::Plain
        );
    }
}
