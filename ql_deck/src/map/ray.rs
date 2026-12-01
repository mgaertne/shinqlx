//! How far one can see.

use alloc::vec::Vec;
use core::ops::Range;

use crate::map::geometry::{Geometry, Model};

/// Closer hits are the surface the ray starts on.
const NEAREST: f32 = 0.01;
/// Boxes with no more triangles are not divided.
const LEAF: usize = 8;

type Vector = [f32; 3];
type Triangle = [Vector; 3];

fn minus(left: Vector, right: Vector) -> Vector {
    core::array::from_fn(|axis| left[axis] - right[axis])
}

fn dot(left: Vector, right: Vector) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn cross([a, b, c]: Vector, [x, y, z]: Vector) -> Vector {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

/// The distance along `direction` at which the ray from `origin` meets the triangle, from either side.
fn distance(origin: Vector, direction: Vector, [first, second, third]: Triangle) -> Option<f32> {
    let (along, across) = (minus(second, first), minus(third, first));
    let normal = cross(direction, across);
    let scale = dot(along, normal);
    if scale.abs() < f32::EPSILON {
        return None;
    }
    let from = minus(origin, first);
    let u = dot(from, normal) / scale;
    let side = cross(from, along);
    let v = dot(direction, side) / scale;
    if !(0.0..=1.0).contains(&u) || v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(across, side) / scale).filter(|&distance| distance > NEAREST)
}

/// A box with sides along the axes.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    low: Vector,
    high: Vector,
}

impl Bounds {
    fn around(triangles: &[Triangle]) -> Self {
        let empty = Self {
            low: [f32::INFINITY; 3],
            high: [f32::NEG_INFINITY; 3],
        };
        triangles
            .iter()
            .flatten()
            .fold(empty, |bounds, corner| Self {
                low: core::array::from_fn(|axis| bounds.low[axis].min(corner[axis])),
                high: core::array::from_fn(|axis| bounds.high[axis].max(corner[axis])),
            })
    }

    /// Whether the ray passes through the box before `reach`.
    fn crossed(&self, origin: Vector, direction: Vector, reach: f32) -> bool {
        let (mut enter, mut leave) = (0.0_f32, reach);
        for axis in 0..3 {
            let near = (self.low[axis] - origin[axis]) / direction[axis];
            let far = (self.high[axis] - origin[axis]) / direction[axis];
            // A ray along a side gives no number, which `min` and `max` pass over.
            enter = enter.max(near.min(far));
            leave = leave.min(near.max(far));
        }
        enter <= leave
    }
}

#[derive(Debug, Clone)]
enum Content {
    Triangles(Range<usize>),
    /// The positions of the two halves among the nodes.
    Halves(usize, usize),
}

#[derive(Debug, Clone)]
struct Node {
    bounds: Bounds,
    content: Content,
}

/// The solid surfaces of a part of a map, sorted into boxes so that a ray only has to look at few of them.
#[derive(Debug, Clone, Default)]
pub struct Walls {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

impl Walls {
    /// The walls of `model`.
    pub fn new(geometry: &Geometry, model: &Model) -> Self {
        let corner = |index: u32| {
            geometry
                .vertices
                .get(index as usize)
                .map(|vertex| vertex.position)
        };
        let (indices, _) = model.solid.as_chunks::<3>();
        let mut walls = Self {
            triangles: indices
                .iter()
                .filter_map(|&[a, b, c]| Some([corner(a)?, corner(b)?, corner(c)?]))
                .collect(),
            nodes: Vec::new(),
        };
        if !walls.triangles.is_empty() {
            walls.divide(0..walls.triangles.len());
        }
        walls
    }

    /// Adds the node of these triangles and returns its position.
    fn divide(&mut self, range: Range<usize>) -> usize {
        let triangles = &mut self.triangles[range.clone()];
        let bounds = Bounds::around(triangles);
        let position = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            content: Content::Triangles(range.clone()),
        });
        if range.len() > LEAF {
            let size = minus(bounds.high, bounds.low);
            let longest = (1..3).fold(0, |longest, axis| {
                if size[axis] > size[longest] {
                    axis
                } else {
                    longest
                }
            });
            let middle =
                |triangle: &Triangle| triangle.iter().map(|corner| corner[longest]).sum::<f32>();
            let half = range.len() / 2;
            triangles
                .select_nth_unstable_by(half, |left, right| middle(left).total_cmp(&middle(right)));
            let first = self.divide(range.start..range.start + half);
            let second = self.divide(range.start + half..range.end);
            self.nodes[position].content = Content::Halves(first, second);
        }
        position
    }

    /// The distance to the first wall from `origin` towards `direction`, a vector of length 1, no farther
    /// than `reach`.
    pub fn first_hit(&self, origin: Vector, direction: Vector, reach: f32) -> Option<f32> {
        let mut nearest = None;
        let mut open: Vec<usize> = Vec::from([0]);
        while let Some(node) = open.pop().and_then(|position| self.nodes.get(position)) {
            let limit = nearest.unwrap_or(reach);
            if !node.bounds.crossed(origin, direction, limit) {
                continue;
            }
            match &node.content {
                Content::Halves(first, second) => open.extend([*first, *second]),
                Content::Triangles(range) => {
                    nearest = self.triangles[range.clone()]
                        .iter()
                        .filter_map(|&triangle| distance(origin, direction, triangle))
                        .filter(|&distance| distance <= limit)
                        .min_by(f32::total_cmp)
                        .or(nearest);
                }
            }
        }
        nearest
    }
}

#[cfg(test)]
mod ray_tests {
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::map::bsp_of_quads;

    fn walls_at(distances: &[f32]) -> Walls {
        let quads: Vec<_> = distances
            .iter()
            .map(|&x| {
                [
                    [x, -50.0, -50.0],
                    [x, 50.0, -50.0],
                    [x, 50.0, 50.0],
                    [x, -50.0, 50.0],
                ]
            })
            .collect();
        let geometry = Geometry::parse(&bsp_of_quads(&quads)).expect("a map");
        Walls::new(&geometry, &geometry.models[0])
    }

    #[rstest]
    #[case::the_near_wall([1.0, 0.0, 0.0], 1000.0, Some(100.0))]
    #[case::too_short([1.0, 0.0, 0.0], 99.0, None)]
    #[case::away([-1.0, 0.0, 0.0], 1000.0, None)]
    #[case::past([0.0, 0.0, 1.0], 1000.0, None)]
    fn a_ray_ends_at_the_first_wall(
        #[case] direction: [f32; 3],
        #[case] reach: f32,
        #[case] expected: Option<f32>,
    ) {
        let walls = walls_at(&[200.0, 100.0]);

        assert_eq!(walls.first_hit([0.0; 3], direction, reach), expected);
    }

    #[test]
    fn the_nearest_of_many_walls_is_found_from_anywhere() {
        let distances: Vec<f32> = (0..100)
            .map(|number| (number * 37 % 100) as f32 * 10.0)
            .collect();
        let walls = walls_at(&distances);

        for start in [-5.0, 5.0, 495.0, 985.0] {
            let ahead = distances
                .iter()
                .copied()
                .filter(|&x| x > start)
                .fold(f32::MAX, f32::min);

            let hit = walls.first_hit([start, 1.0, 2.0], [1.0, 0.0, 0.0], 5000.0);

            assert_eq!(hit, Some(ahead - start));
        }
    }

    #[test]
    fn no_walls_stop_no_ray() {
        assert_eq!(
            Walls::default().first_hit([0.0; 3], [1.0, 0.0, 0.0], 10.0),
            None
        );
    }
}
