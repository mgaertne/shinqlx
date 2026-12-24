//! The triangles of the map and of a scene.

use alloc::vec::Vec;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use ql_sqx::scene::{Blast, Player, RailTrail, Scene, Shot};
use ql_sqx::{Team, Weapon};

use super::camera::{self, View};
use super::figures::Dresser;
use super::wardrobe::Figures;
use crate::map::{Geometry, Walls};
use crate::model::Library;

/// A corner as the graphics card takes it. Without a normal it is not shaded.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct Corner {
    pub(super) position: [f32; 3],
    pub(super) normal: [f32; 3],
    pub(super) color: [u8; 4],
}

pub(super) const WALL: [u8; 4] = [150, 156, 168, 255];
pub(super) const LIQUID: [u8; 4] = [40, 110, 200, 90];
const MOVER: [u8; 4] = [170, 140, 100, 255];
const CORPSE: [u8; 4] = [90, 90, 90, 255];
/// How long the line is that shows where someone looks.
const GLANCE: f32 = 96.0;
const LIGHTNING_RANGE: f32 = 768.0;
const FARTHEST_SHOT: f32 = 8192.0;
/// Half the size of the mark where a pellet hits.
const PELLET_MARK: f32 = 2.0;

#[must_use]
pub(super) fn team_color(team: Team) -> [u8; 4] {
    match team {
        Team::Red => [230, 60, 50, 255],
        Team::Blue => [60, 110, 240, 255],
        Team::Free | Team::Spectator => [240, 200, 40, 255],
    }
}

#[must_use]
pub(super) fn weapon_color(weapon: Option<Weapon>) -> [u8; 4] {
    match weapon {
        Some(Weapon::Railgun) => [80, 255, 120, 255],
        Some(Weapon::LightningGun) => [150, 210, 255, 255],
        Some(Weapon::RocketLauncher) => [255, 70, 40, 255],
        Some(Weapon::GrenadeLauncher) => [60, 170, 60, 255],
        Some(Weapon::Plasmagun) => [190, 90, 255, 255],
        Some(Weapon::Shotgun) => [255, 160, 40, 255],
        _ => [255, 240, 170, 255],
    }
}

/// Color and size of an item, by the numbers the game gives the kinds.
fn item_look(kind: u32) -> ([u8; 4], f32) {
    match kind {
        1 => ([120, 200, 120, 255], 5.0),
        2 => ([240, 220, 30, 255], 12.0),
        3 => ([220, 30, 30, 255], 12.0),
        5..=7 => ([60, 200, 90, 255], 7.0),
        8 => ([40, 120, 255, 255], 12.0),
        10 | 12..=16 | 54 => ([200, 200, 210, 255], 9.0),
        19..=25 | 55 => ([140, 130, 100, 255], 5.0),
        29 | 30 => ([230, 60, 230, 255], 14.0),
        _ => ([170, 170, 170, 255], 7.0),
    }
}

/// The corners of a part of the map, moved by `offset`.
pub(super) fn surfaces<'a>(
    geometry: &'a Geometry,
    indices: &'a [u32],
    offset: Vec3,
    color: [u8; 4],
) -> impl Iterator<Item = Corner> + 'a {
    indices
        .iter()
        .filter_map(|&index| geometry.vertices.get(index as usize))
        .map(move |vertex| Corner {
            position: (Vec3::from(vertex.position) + offset).into(),
            normal: vertex.normal,
            color,
        })
}

/// The triangles of a scene.
#[derive(Debug, Default)]
pub(super) struct Shapes {
    /// What takes part in the depth of the picture.
    pub(super) solid: Vec<Corner>,
    /// The players again, for showing them through walls.
    pub(super) hidden_players: Vec<Corner>,
    /// What shows pictures of its own.
    pub(super) figures: Figures,
}

/// Whether a triangle is lit by the direction it faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shading {
    /// Brighter or darker by the way it faces.
    Lit,
    /// The same from every side.
    Flat,
}

fn triangle(into: &mut Vec<Corner>, corners: [Vec3; 3], color: [u8; 4], shading: Shading) {
    let [a, b, c] = corners;
    let normal = match shading {
        Shading::Lit => (b - a).cross(c - a).normalize_or_zero(),
        Shading::Flat => Vec3::ZERO,
    };
    into.extend(corners.map(|corner| Corner {
        position: corner.into(),
        normal: normal.into(),
        color,
    }));
}

/// A box between two corners, turned by `yaw` degrees around its middle.
fn cuboid(into: &mut Vec<Corner>, middle: Vec3, low: Vec3, high: Vec3, yaw: f32, color: [u8; 4]) {
    let ahead = camera::direction(0.0, yaw);
    let left = camera::direction(0.0, yaw + 90.0);
    let corner = |x: bool, y: bool, z: bool| {
        let pick = |take_high: bool, low: f32, high: f32| if take_high { high } else { low };
        middle
            + ahead * pick(x, low.x, high.x)
            + left * pick(y, low.y, high.y)
            + Vec3::Z * pick(z, low.z, high.z)
    };
    let (n, y) = (false, true);
    for [a, b, c, d] in [
        [(n, n, n), (y, n, n), (y, y, n), (n, y, n)],
        [(n, n, y), (n, y, y), (y, y, y), (y, n, y)],
        [(n, n, n), (n, n, y), (y, n, y), (y, n, n)],
        [(n, y, n), (y, y, n), (y, y, y), (n, y, y)],
        [(n, n, n), (n, y, n), (n, y, y), (n, n, y)],
        [(y, n, n), (y, n, y), (y, y, y), (y, y, n)],
    ] {
        let at = |(x, y, z)| corner(x, y, z);
        triangle(into, [at(a), at(b), at(c)], color, Shading::Lit);
        triangle(into, [at(a), at(c), at(d)], color, Shading::Lit);
    }
}

fn cube(into: &mut Vec<Corner>, middle: Vec3, half: f32, color: [u8; 4]) {
    cuboid(
        into,
        middle,
        Vec3::splat(-half),
        Vec3::splat(half),
        45.0,
        color,
    );
}

/// A line of some width that can be seen from every side.
fn beam(into: &mut Vec<Corner>, from: Vec3, to: Vec3, width: f32, color: [u8; 4]) {
    let along = (to - from).normalize_or_zero();
    let side = along.any_orthonormal_vector();
    let other = along.cross(side);
    for across in [side, other] {
        let half = across * (width / 2.0);
        let [a, b, c, d] = [from - half, from + half, to + half, to - half];
        triangle(into, [a, b, c], color, Shading::Flat);
        triangle(into, [a, c, d], color, Shading::Flat);
    }
}

/// How scenes are drawn.
#[derive(Debug, Clone, Copy)]
pub(super) struct Drawing<'a> {
    pub(super) geometry: &'a Geometry,
    /// The walls of the world, where looks and shots end.
    pub(super) walls: &'a Walls,
    /// The player through whose eyes one looks, who is not drawn.
    pub(super) eyes_of: Option<u8>,
    /// The player whose view is followed up to the wall it ends at.
    pub(super) aim_of: Option<u8>,
    /// Whether lines show where the players look.
    pub(super) view_directions: bool,
    /// Whether the moving parts of the map are drawn here, in one color.
    pub(super) plain_movers: bool,
    /// The models to show instead of boxes.
    pub(super) models: Option<&'a Library>,
    /// From where the scene is looked at, which pictures turn towards.
    pub(super) view: View,
}

impl Drawing<'_> {
    /// Where a look or shot ends.
    fn end(&self, from: Vec3, towards: Vec3, range: f32) -> Vec3 {
        let hit = self.walls.first_hit(from.into(), towards.into(), range);
        from + towards * hit.unwrap_or(range)
    }

    pub(super) fn shapes(&self, scene: &Scene) -> Shapes {
        let mut shapes = Shapes::default();
        let dresser = self.models.map(|library| Dresser {
            library,
            view: self.view,
        });
        for player in &scene.players {
            if self.eyes_of != Some(player.client) {
                if !player.hidden {
                    self.body(&mut shapes, scene, player, dresser.as_ref());
                }
            } else if let Some(dresser) = dresser.as_ref().filter(|_| player.alive) {
                dresser.held(&mut shapes.figures, scene, player);
            }
            if player.alive {
                self.view_of(&mut shapes.solid, player);
            }
        }
        for missile in &scene.missiles {
            let shown = dresser
                .as_ref()
                .is_some_and(|dresser| dresser.missile(&mut shapes.figures, scene, missile));
            if !shown {
                cube(
                    &mut shapes.solid,
                    missile.position.into(),
                    6.0,
                    weapon_color(missile.weapon),
                );
            }
        }
        for &item in &scene.items {
            let shown = dresser
                .as_ref()
                .is_some_and(|dresser| dresser.item(&mut shapes.figures, scene, item));
            if !shown {
                let (color, half) = item_look(item.kind);
                cube(&mut shapes.solid, item.position.into(), half, color);
            }
        }
        if let Some(dresser) = &dresser {
            dresser.explosions(&mut shapes.figures, scene);
        }
        for shot in &scene.shots {
            self.shot(&mut shapes.solid, shot);
        }
        for blast in &scene.blasts {
            self.blast(&mut shapes.solid, blast);
        }
        for rail in &scene.rails {
            self.rail(&mut shapes.solid, rail);
        }
        for mover in scene.movers.iter().filter(|_| self.plain_movers) {
            if let Some(model) = self.geometry.models.get(mover.model as usize)
                && mover.model > 0
            {
                shapes.solid.extend(surfaces(
                    self.geometry,
                    &model.solid,
                    mover.offset.into(),
                    MOVER,
                ));
            }
        }
        shapes
    }

    /// A player as a model, else as a box.
    fn body(
        &self,
        shapes: &mut Shapes,
        scene: &Scene,
        player: &Player,
        dresser: Option<&Dresser<'_>>,
    ) {
        if dresser.is_some_and(|dresser| dresser.player(shapes, scene, player)) {
            return;
        }
        let start = shapes.solid.len();
        self.player_box(&mut shapes.solid, player);
        if player.alive {
            shapes
                .hidden_players
                .extend_from_slice(&shapes.solid[start..]);
        }
    }

    fn player_box(&self, into: &mut Vec<Corner>, player: &Player) {
        let position = Vec3::from(player.position);
        let (color, top) = if player.alive {
            let crouching = player.eye_height < 20.0;
            let top = if crouching { 16.0 } else { 32.0 };
            (team_color(player.team), top)
        } else {
            (CORPSE, -16.0)
        };
        let (low, high) = (Vec3::new(-12.0, -12.0, -24.0), Vec3::new(12.0, 12.0, top));
        cuboid(into, position, low, high, player.yaw, color);
    }

    /// Where a player looks, and the lightning while it flashes.
    fn view_of(&self, into: &mut Vec<Corner>, player: &Player) {
        let eye = Vec3::from(player.eye());
        let towards = camera::direction(player.pitch, player.yaw);
        let own_eyes = self.eyes_of == Some(player.client);
        // Slightly below the eyes, so that it can be seen from them.
        let from = if own_eyes { eye - Vec3::Z * 6.0 } else { eye };
        if player.firing && player.weapon == Some(Weapon::LightningGun) {
            let end = self.end(eye, towards, LIGHTNING_RANGE);
            let color = weapon_color(player.weapon);
            beam(into, from, end, 3.0, color);
        } else if self.view_directions && !own_eyes {
            let range = if self.aim_of == Some(player.client) {
                FARTHEST_SHOT
            } else {
                GLANCE
            };
            let end = self.end(eye, towards, range);
            beam(into, from, end, 1.5, [255, 255, 255, 255]);
        }
    }

    fn rail(&self, into: &mut Vec<Corner>, rail: &RailTrail) {
        let width = 4.0 * (1.0 - rail.age) + 0.5;
        let color = weapon_color(Some(Weapon::Railgun));
        beam(into, rail.from.into(), rail.to.into(), width, color);
    }

    /// A thin line for every pellet, with a mark where it meets a wall.
    fn blast(&self, into: &mut Vec<Corner>, blast: &Blast) {
        let muzzle = Vec3::from(blast.from);
        let color = weapon_color(Some(Weapon::Shotgun));
        let width = 1.0 * (1.0 - blast.age) + 0.25;
        for towards in blast.pellets.map(Vec3::from) {
            let hit = self
                .walls
                .first_hit(muzzle.into(), towards.into(), FARTHEST_SHOT);
            let end = muzzle + towards * hit.unwrap_or(FARTHEST_SHOT);
            beam(into, muzzle - Vec3::Z * 6.0, end, width, color);
            if hit.is_some() {
                cube(into, end, PELLET_MARK, color);
            }
        }
    }

    fn shot(&self, into: &mut Vec<Corner>, shot: &Shot) {
        let range = match shot.weapon {
            Some(Weapon::Machinegun | Weapon::HeavyMachinegun) => FARTHEST_SHOT,
            // Projectiles are drawn where they fly, the lightning while it flashes, the pellets of
            // the shotgun as blasts and the railgun as the trails of the game.
            _ => return,
        };
        let eye = Vec3::from(shot.from);
        let end = self.end(eye, camera::direction(shot.pitch, shot.yaw), range);
        let width = 4.0 * (1.0 - shot.age) + 0.5;
        beam(
            into,
            eye - Vec3::Z * 6.0,
            end,
            width,
            weapon_color(shot.weapon),
        );
    }
}

#[cfg(test)]
mod mesh_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::scene::Animation;

    use super::*;
    use crate::map;

    fn wall_at_100() -> Geometry {
        Geometry::parse(&map::bsp_of_quads(&[[
            [100.0, -500.0, -500.0],
            [100.0, 500.0, -500.0],
            [100.0, 500.0, 500.0],
            [100.0, -500.0, 500.0],
        ]]))
        .expect("a map")
    }

    fn walls_of(geometry: &Geometry) -> Walls {
        Walls::new(geometry, &geometry.models[0])
    }

    fn player(client: u8, alive: bool) -> Player {
        Player {
            client,
            name: "Alice".into(),
            colored_name: "Alice".into(),
            team: Team::Red,
            position: [0.0; 3],
            velocity: [0.0; 3],
            pitch: 0.0,
            yaw: 0.0,
            eye_height: 26.0,
            health: 100,
            armor: 0,
            weapon: Some(Weapon::Railgun),
            ammo: Some(10),
            full_ammo: Some(25),
            alive,
            firing: false,
            hidden: false,
            model: "sarge".into(),
            legs: Animation::default(),
            torso: Animation::default(),
            direction: 0,
            weapon_held_for: core::time::Duration::ZERO,
            arsenal: Vec::new(),
            powerups: Vec::new(),
        }
    }

    fn farthest(corners: &[Corner]) -> f32 {
        corners
            .iter()
            .map(|corner| corner.position[0])
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn the_followed_view_ends_at_the_wall() {
        let geometry = wall_at_100();
        let walls = walls_of(&geometry);
        let scene = Scene {
            players: vec![player(0, true)],
            ..Scene::default()
        };
        let drawn = |aim_of| {
            Drawing {
                geometry: &geometry,
                walls: &walls,
                eyes_of: None,
                aim_of,
                view_directions: true,
                plain_movers: true,
                models: None,
                view: View::default(),
            }
            .shapes(&scene)
        };

        assert!(farthest(&drawn(None).solid) < 100.0);
        assert!((farthest(&drawn(Some(0)).solid) - 100.0).abs() < 1.0);
    }

    #[test]
    fn every_pellet_of_a_blast_ends_at_the_wall_with_a_mark() {
        let geometry = wall_at_100();
        let walls = walls_of(&geometry);
        let scene = Scene {
            blasts: vec![Blast {
                from: [0.0; 3],
                pellets: [[1.0, 0.0, 0.0]; 20],
                age: 0.0,
            }],
            ..Scene::default()
        };

        let solid = Drawing {
            geometry: &geometry,
            walls: &walls,
            eyes_of: None,
            aim_of: None,
            view_directions: false,
            plain_movers: true,
            models: None,
            view: View::default(),
        }
        .shapes(&scene)
        .solid;

        // Twelve corners of a line and 36 of a mark for each pellet.
        assert_eq!(solid.len(), 20 * (12 + 36));
        assert!((farthest(&solid) - 100.0).abs() < 2.0 * PELLET_MARK);
    }

    #[test]
    fn view_directions_can_be_left_out() {
        let geometry = wall_at_100();
        let walls = walls_of(&geometry);
        let scene = Scene {
            players: vec![player(0, true)],
            ..Scene::default()
        };
        let corners = |view_directions| {
            Drawing {
                geometry: &geometry,
                walls: &walls,
                eyes_of: None,
                aim_of: None,
                view_directions,
                plain_movers: true,
                models: None,
                view: View::default(),
            }
            .shapes(&scene)
            .solid
            .len()
        };

        // The box of the player stays, the two sides of the line go.
        assert_eq!((corners(false), corners(true)), (36, 48));
    }

    #[test]
    fn the_own_body_is_left_out_and_the_dead_are_not_shown_through_walls() {
        let geometry = wall_at_100();
        let walls = walls_of(&geometry);
        let scene = Scene {
            players: vec![player(0, true), player(1, false)],
            ..Scene::default()
        };
        let shapes = |eyes_of| {
            Drawing {
                geometry: &geometry,
                walls: &walls,
                eyes_of,
                aim_of: None,
                view_directions: true,
                plain_movers: true,
                models: None,
                view: View::default(),
            }
            .shapes(&scene)
        };

        assert_eq!(shapes(None).hidden_players.len(), 36);
        assert_eq!(shapes(Some(0)).hidden_players.len(), 0);
        assert_eq!(shapes(Some(0)).solid.len(), 36);
    }

    #[test]
    fn parts_of_the_map_that_move_are_drawn_where_they_are() {
        let mut geometry = wall_at_100();
        geometry.models.push(geometry.models[0].clone());
        let walls = walls_of(&geometry);
        let scene = Scene {
            movers: vec![ql_sqx::scene::Mover {
                model: 1,
                offset: [50.0, 0.0, 0.0],
            }],
            ..Scene::default()
        };
        let drawing = Drawing {
            geometry: &geometry,
            walls: &walls,
            eyes_of: None,
            aim_of: None,
            view_directions: true,
            plain_movers: true,
            models: None,
            view: View::default(),
        };

        assert_eq!(farthest(&drawing.shapes(&scene).solid), 150.0);
    }
}
