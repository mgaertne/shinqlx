//! The players, weapons, projectiles and explosions of a scene as their models show them.

use core::time::Duration;

use glam::{Affine3A, Mat3, Vec3};
use ql_sqx::scene::{Animation, Effect, Item, Missile, Player, Scene};
use ql_sqx::{Team, Weapon};

use super::camera::{self, View};
use super::mesh::{self, Corner, Shapes};
use super::wardrobe::{Figures, Picture, Textured};
use crate::model::{
    Appearance, Corner as ModelCorner, Cover, Library, Motion, Muzzle, Part, Projectile, Stance,
};

/// How long the muzzle of a weapon lights up after a shot.
const FLASH: Duration = Duration::from_millis(80);
/// Weapons that lie around are shown larger than in the hands.
const PICKUP_SIZE: f32 = 1.5;
const PICKUP_TURNS_PER_SECOND: f32 = 0.35;
const GRENADE_TUMBLES_PER_SECOND: f32 = 1.5;

/// How a player with this model setting looks in this team.
pub(super) fn appearance(model: &str, team: Team) -> Appearance {
    let uniform = match team {
        Team::Red => Some("red"),
        Team::Blue => Some("blue"),
        Team::Free | Team::Spectator => None,
    };
    Appearance::new(model, uniform)
}

/// The number of the weapon an item of this kind is.
fn weapon_item(kind: u32) -> Option<u32> {
    match kind {
        9 => Some(1),
        10 => Some(3),
        11 => Some(2),
        12..=18 => Some(kind - 8),
        50..=52 => Some(kind - 39),
        54 => Some(14),
        _ => None,
    }
}

fn picture(cover: Cover) -> Picture {
    match cover {
        Cover::Picture(number) => Picture::Numbered(number),
        Cover::Nothing | Cover::Plain => Picture::Plain,
    }
}

fn draw_part(figures: &mut Figures, part: &Part<'_>) {
    part.corners(|cover, corner| {
        figures
            .models
            .entry(picture(cover))
            .or_default()
            .push(textured(corner));
    });
}

fn textured(corner: ModelCorner) -> Textured {
    Textured {
        position: corner.position.into(),
        normal: corner.normal.into(),
        uv: corner.uv,
    }
}

/// A glowing square that faces the viewer; `false` without a picture.
fn billboard(figures: &mut Figures, view: View, middle: Vec3, radius: f32, cover: Cover) -> bool {
    let picture = picture(cover);
    if picture == Picture::Plain {
        return false;
    }
    let ahead = camera::direction(view.pitch, view.yaw);
    let right = ahead.cross(Vec3::Z).normalize_or(Vec3::Y);
    let up = right.cross(ahead);
    let corner = |x: f32, y: f32| Textured {
        position: (middle + (right * x + up * y) * radius).into(),
        normal: (-ahead).into(),
        uv: [(x + 1.0) / 2.0, (1.0 - y) / 2.0],
    };
    figures.glows.entry(picture).or_default().extend([
        corner(-1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(-1.0, -1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
    ]);
    true
}

fn motion(animation: Animation) -> Motion {
    Motion {
        animation: animation.number,
        running: animation.running,
    }
}

fn is_firing(scene: &Scene, player: &Player) -> bool {
    player.firing
        || scene.recent.iter().any(|occurrence| {
            occurrence.client == Some(player.client)
                && matches!(occurrence.effect, Effect::Fire(_))
                && scene.at.saturating_sub(occurrence.at) < FLASH
        })
}

/// Draws what has a model.
pub(super) struct Dresser<'a> {
    pub(super) library: &'a Library,
    pub(super) view: View,
}

impl Dresser<'_> {
    /// A player with the weapon in the hands; `false` if there is no model.
    pub(super) fn player(&self, shapes: &mut Shapes, scene: &Scene, player: &Player) -> bool {
        let look = appearance(&player.model, player.team);
        let Some(character) = self.library.character(&look) else {
            return false;
        };
        let stance = Stance {
            legs: motion(player.legs),
            torso: motion(player.torso),
            pitch: player.pitch,
            yaw: player.yaw,
            direction: player.direction,
            alive: player.alive,
            firing: is_firing(scene, player),
        };
        let gun = player
            .weapon
            .and_then(|weapon| self.library.gun(weapon.number()));
        let color = mesh::team_color(player.team);
        for part in character.pose(player.position.into(), &stance, gun) {
            draw_part(&mut shapes.figures, &part);
            if player.alive {
                part.corners(|_, corner| {
                    shapes.hidden_players.push(Corner {
                        position: corner.position.into(),
                        normal: corner.normal.into(),
                        color,
                    });
                });
            }
        }
        true
    }

    /// The weapon as the player sees it whose eyes one looks through.
    pub(super) fn held(&self, figures: &mut Figures, scene: &Scene, player: &Player) {
        let Some(gun) = player
            .weapon
            .and_then(|weapon| self.library.gun(weapon.number()))
        else {
            return;
        };
        let turn = Mat3::from_rotation_z(self.view.yaw.to_radians())
            * Mat3::from_rotation_y(self.view.pitch.to_radians());
        let view = Affine3A::from_translation(self.view.eye) * Affine3A::from_mat3(turn);
        for part in gun.seen(view, Muzzle::from(is_firing(scene, player))) {
            draw_part(figures, &part);
        }
    }

    /// `false` if the projectile has no model or picture.
    pub(super) fn missile(&self, figures: &mut Figures, scene: &Scene, missile: &Missile) -> bool {
        let projectile = missile
            .weapon
            .and_then(|weapon| self.library.projectile(weapon.number()));
        let position = Vec3::from(missile.position);
        match projectile {
            Some(Projectile::Sprite { cover, radius }) => {
                billboard(figures, self.view, position, *radius, *cover)
            }
            Some(Projectile::Model(mesh)) => {
                let velocity = Vec3::from(missile.velocity);
                let yaw = velocity.y.atan2(velocity.x);
                let pitch = -velocity.z.atan2(velocity.truncate().length());
                let tumble =
                    if missile.weapon == Some(Weapon::GrenadeLauncher) && velocity != Vec3::ZERO {
                        scene.at.as_secs_f32() * GRENADE_TUMBLES_PER_SECOND * core::f32::consts::TAU
                    } else {
                        0.0
                    };
                let turn = Mat3::from_rotation_z(yaw) * Mat3::from_rotation_y(pitch + tumble);
                let place = Affine3A::from_translation(position) * Affine3A::from_mat3(turn);
                draw_part(figures, &Part::still(mesh, place));
                true
            }
            None => false,
        }
    }

    /// An item that lies around, turning; `false` without its model.
    pub(super) fn item(&self, figures: &mut Figures, scene: &Scene, item: Item) -> bool {
        let turned = scene.at.as_secs_f32() * PICKUP_TURNS_PER_SECOND * core::f32::consts::TAU;
        let place =
            Affine3A::from_translation(item.position.into()) * Affine3A::from_rotation_z(turned);
        let Some(weapon) = weapon_item(item.kind) else {
            let Some(mesh) = self.library.item(item.kind) else {
                return false;
            };
            draw_part(figures, &Part::still(mesh, place));
            return true;
        };
        let Some(gun) = self.library.gun(weapon) else {
            return false;
        };
        let place = place
            * Affine3A::from_scale(Vec3::splat(PICKUP_SIZE))
            * Affine3A::from_translation(-gun.body.middle());
        for part in gun.parts(Part::still(&gun.body, place), Muzzle::Dark) {
            draw_part(figures, &part);
        }
        true
    }

    /// The explosions of the projectiles that just hit something.
    pub(super) fn explosions(&self, figures: &mut Figures, scene: &Scene) {
        for occurrence in &scene.recent {
            let Effect::Impact(Some(weapon), _) = occurrence.effect else {
                continue;
            };
            let Some(explosion) = self.library.explosion(weapon.number()) else {
                continue;
            };
            let age = scene.at.saturating_sub(occurrence.at).as_secs_f32();
            if let Some(&cover) = explosion.frames.get((age * explosion.rate) as usize) {
                let middle = Vec3::from(occurrence.position);
                billboard(figures, self.view, middle, explosion.radius, cover);
            }
        }
    }
}

#[cfg(test)]
mod figures_tests {
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::string::String;
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::map::{AssetSource, MapError};
    use crate::model;
    use crate::preview::test_scenes;

    /// A game whose only player model is made of one triangle for each half.
    struct Invented;

    impl AssetSource for Invented {
        fn shader_scripts(&self) -> Result<Vec<Vec<u8>>, MapError> {
            Ok(Vec::new())
        }

        fn files(&self, names: &[String]) -> Result<BTreeMap<String, Vec<u8>>, MapError> {
            let content = |name: &str| {
                Some(match name.strip_prefix("models/players/sarge/")? {
                    "lower.md3" => model::md3(&[("tag_torso", [0.0; 3])], "", 1),
                    "upper.md3" => model::md3(&[("tag_head", [0.0; 3])], "", 1),
                    "head.md3" => model::md3(&[], "", 1),
                    "animation.cfg" => Vec::new(),
                    _ => Vec::from(*b"other,picture"),
                })
            };
            Ok(names
                .iter()
                .filter_map(|name| Some((name.clone(), content(name)?)))
                .collect())
        }
    }

    #[test]
    fn the_living_are_also_shown_through_walls() {
        let wanted = BTreeSet::from([appearance("sarge", Team::Free)]);
        let library = Library::load(&wanted, &Invented).expect("loaded");
        let dresser = Dresser {
            library: &library,
            view: View::default(),
        };
        let drawn = |alive| {
            let mut shapes = Shapes::default();
            let player = Player {
                alive,
                team: Team::Free,
                ..test_scenes::player(0)
            };
            assert!(dresser.player(&mut shapes, &Scene::default(), &player));
            let corners: usize = shapes.figures.models.values().map(Vec::len).sum();
            (corners, shapes.hidden_players.len())
        };

        assert_eq!(drawn(true), (9, 9));
        assert_eq!(drawn(false), (9, 0));
    }

    #[rstest]
    #[case::gauntlet(9, Some(1))]
    #[case::shotgun(10, Some(3))]
    #[case::machinegun(11, Some(2))]
    #[case::railgun(15, Some(7))]
    #[case::nailgun(50, Some(11))]
    #[case::heavy_machinegun(54, Some(14))]
    #[case::armor(2, None)]
    fn weapons_that_lie_around_are_known(#[case] kind: u32, #[case] weapon: Option<u32>) {
        assert_eq!(weapon_item(kind), weapon);
    }

    #[test]
    fn a_billboard_faces_the_viewer_and_needs_a_picture() {
        let mut figures = Figures::default();
        let view = View::default();

        assert!(!billboard(
            &mut figures,
            view,
            Vec3::X * 100.0,
            8.0,
            Cover::Plain
        ));
        assert!(billboard(
            &mut figures,
            view,
            Vec3::X * 100.0,
            8.0,
            Cover::Picture(2)
        ));

        let corners = &figures.glows[&Picture::Numbered(2)];
        assert_eq!(corners.len(), 6);
        assert!(corners.iter().all(|corner| corner.position[0] == 100.0));
        assert_eq!(corners[1].position, [100.0, 8.0, 8.0]);
        assert_eq!(corners[1].uv, [0.0, 0.0]);
    }
}
