//! How the shader scripts move the corners of surfaces, `deformVertexes`.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use super::animation::Wave;
use super::geometry::Vertex;

/// The most changes of the corners one material makes, like the game.
pub const MOST_DEFORMS: usize = 3;

/// A change of the corners of the surfaces of a material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Deform {
    /// Pushes each corner along its normal; the wave is shifted by `spread` for every unit the
    /// corner lies away from the origin, measured as the sum of its coordinates.
    Wave { spread: f64, wave: Wave },
    /// Lets a wave of `height` run along the texture, `width` radians to each width of it.
    Bulge { width: f64, height: f64, speed: f64 },
    /// Shifts all corners in a direction, by how far a wave goes.
    Move { direction: [f64; 3], wave: Wave },
    /// Turns each square to face the eye, `autosprite`.
    Sprite,
    /// Turns each long square around its long axis towards the eye, `autosprite2`.
    LongSprite,
}

fn number(word: &str) -> Option<f64> {
    word.parse().ok().filter(|value: &f64| value.is_finite())
}

impl Deform {
    /// Reads the words after `deformVertexes`; `None` for what is not drawn, like `normal`.
    pub(crate) fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["wave", spread, wave @ ..] => {
                let spread = number(spread)?;
                Some(Self::Wave {
                    // Like the game, which takes a spread of nothing as a very short one.
                    spread: if spread == 0.0 { 100.0 } else { spread.recip() },
                    wave: Wave::parse(wave)?,
                })
            }
            ["bulge", width, height, speed, ..] => Some(Self::Bulge {
                width: number(width)?,
                height: number(height)?,
                speed: number(speed)?,
            }),
            ["move", x, y, z, wave @ ..] => Some(Self::Move {
                direction: [number(x)?, number(y)?, number(z)?],
                wave: Wave::parse(wave)?,
            }),
            ["autosprite", ..] => Some(Self::Sprite),
            ["autosprite2", ..] => Some(Self::LongSprite),
            _ => None,
        }
    }
}

/// What a corner of a square that turns to the eye needs to know about its square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pivot {
    /// For [`Deform::Sprite`]: the middle of the square, half its width, and which corner it is,
    /// counted from the top left of the picture along its top.
    Corner {
        center: [f32; 3],
        radius: f32,
        corner: u8,
    },
    /// For [`Deform::LongSprite`]: the middle of the short side of the corner, how far the corner is
    /// from it to one side, and the long axis.
    Edge {
        middle: [f32; 3],
        reach: f32,
        axis: [f32; 3],
    },
}

fn sub(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    core::array::from_fn(|axis| left[axis] - right[axis])
}

fn length_squared(vector: [f32; 3]) -> f32 {
    vector.iter().map(|value| value * value).sum()
}

fn midpoint(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    core::array::from_fn(|axis| (left[axis] + right[axis]) / 2.0)
}

/// The corners of the squares of `triangles`, six indices for each square as the game expects,
/// with what each needs to turn like `deform`; squares made otherwise are left as they are.
pub fn pivots(vertices: &[Vertex], triangles: &[u32], deform: Deform) -> Vec<(u32, Pivot)> {
    triangles
        .as_chunks::<6>()
        .0
        .iter()
        .filter_map(|square| {
            let corners: BTreeSet<u32> = square.iter().copied().collect();
            let corners: [u32; 4] = Vec::from_iter(corners).try_into().ok()?;
            let [a, b, c, d] = corners.map(|corner| vertices.get(corner as usize));
            let places = [a?, b?, c?, d?];
            match deform {
                Deform::Sprite => Some(facing(corners, places)),
                Deform::LongSprite => Some(turning(corners, places, square)),
                _ => None,
            }
        })
        .flatten()
        .collect()
}

/// Like `AutospriteDeform` of the game, with the corner taken from the picture.
fn facing(corners: [u32; 4], places: [&Vertex; 4]) -> Vec<(u32, Pivot)> {
    let center: [f32; 3] = core::array::from_fn(|axis| {
        places
            .iter()
            .map(|vertex| vertex.position[axis])
            .sum::<f32>()
            / 4.0
    });
    let radius =
        length_squared(sub(places[0].position, center)).sqrt() * core::f32::consts::FRAC_1_SQRT_2;
    let middle: [f32; 2] =
        core::array::from_fn(|axis| places.iter().map(|vertex| vertex.uv[axis]).sum::<f32>() / 4.0);
    corners
        .into_iter()
        .zip(places)
        .map(|(number, vertex)| {
            let corner = match (vertex.uv[0] > middle[0], vertex.uv[1] > middle[1]) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            };
            (
                number,
                Pivot::Corner {
                    center,
                    radius,
                    corner,
                },
            )
        })
        .collect()
}

const EDGES: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

/// Like `Autosprite2Deform` of the game.
fn turning(corners: [u32; 4], places: [&Vertex; 4], square: &[u32]) -> Vec<(u32, Pivot)> {
    let mut edges = EDGES.map(|[from, to]| {
        let length = length_squared(sub(places[from].position, places[to].position));
        ([from, to], length)
    });
    edges.sort_by(|left, right| left.1.total_cmp(&right.1));
    let [short, other] = [edges[0], edges[1]];
    let middles =
        [short, other].map(|([from, to], _)| midpoint(places[from].position, places[to].position));
    let axis = sub(middles[1], middles[0]);
    [short, other]
        .into_iter()
        .zip(middles)
        .flat_map(|(([from, to], length), middle)| {
            let reach = length.sqrt() / 2.0;
            let follows = square
                .windows(2)
                .any(|pair| pair == [corners[from], corners[to]]);
            let reach = if follows { -reach } else { reach };
            [(from, reach), (to, -reach)].map(|(corner, reach)| {
                (
                    corners[corner],
                    Pivot::Edge {
                        middle,
                        reach,
                        axis,
                    },
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod deform_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::map::animation::Form;

    fn sine(base: f64) -> Wave {
        Wave {
            form: Form::Sine,
            base,
            amplitude: 2.0,
            phase: 0.0,
            frequency: 0.5,
        }
    }

    #[rstest]
    #[case::wave("wave 200 sin 0 2 0 0.5", Some(Deform::Wave { spread: 0.005, wave: sine(0.0) }))]
    #[case::wave_without_spread("wave 0 sin 1 2 0 0.5", Some(Deform::Wave { spread: 100.0, wave: sine(1.0) }))]
    #[case::bulge("bulge 3 4 5", Some(Deform::Bulge { width: 3.0, height: 4.0, speed: 5.0 }))]
    #[case::moving("move 0 0 8 sin 0 2 0 0.5", Some(Deform::Move { direction: [0.0, 0.0, 8.0], wave: sine(0.0) }))]
    #[case::sprite("autosprite", Some(Deform::Sprite))]
    #[case::long_sprite("autosprite2", Some(Deform::LongSprite))]
    #[case::normals_are_not_drawn("normal 0.5 2", None)]
    #[case::broken("wave 10 sin 1", None)]
    fn deforms_are_read(#[case] words: &str, #[case] expected: Option<Deform>) {
        let words: Vec<&str> = words.split(' ').collect();

        assert_eq!(Deform::parse(&words), expected);
    }

    fn corner(position: [f32; 3], uv: [f32; 2]) -> Vertex {
        Vertex {
            position,
            uv,
            ..Vertex::default()
        }
    }

    /// A square of 8 by 8 on the `y`-`z` plane, a tall one of 8 by 32 for `long`.
    fn square(height: f32) -> Vec<Vertex> {
        Vec::from([
            corner([0.0, 0.0, height], [0.0, 0.0]),
            corner([0.0, 8.0, height], [1.0, 0.0]),
            corner([0.0, 8.0, 0.0], [1.0, 1.0]),
            corner([0.0, 0.0, 0.0], [0.0, 1.0]),
        ])
    }

    #[test]
    fn a_sprite_knows_its_middle_and_its_corners_by_the_picture() {
        let pivots = pivots(&square(8.0), &[0, 1, 2, 0, 2, 3], Deform::Sprite);

        let corners: Vec<(u32, u8)> = pivots
            .iter()
            .map(|(number, pivot)| match pivot {
                Pivot::Corner { corner, .. } => (*number, *corner),
                Pivot::Edge { .. } => (*number, u8::MAX),
            })
            .collect();
        assert_eq!(corners, [(0, 0), (1, 1), (2, 2), (3, 3)]);
        let Pivot::Corner { center, radius, .. } = pivots[0].1 else {
            panic!("a corner pivot");
        };
        assert_eq!(center, [0.0, 4.0, 4.0]);
        assert!((radius - 4.0).abs() < 1e-4);
    }

    #[test]
    fn a_long_sprite_turns_around_its_long_axis() {
        let pivots = pivots(&square(32.0), &[0, 1, 2, 0, 2, 3], Deform::LongSprite);

        let edges: Vec<(u32, [f32; 3], f32)> = pivots
            .iter()
            .filter_map(|(number, pivot)| match *pivot {
                Pivot::Edge { middle, reach, .. } => Some((*number, middle, reach)),
                Pivot::Corner { .. } => None,
            })
            .collect();
        assert_eq!(
            edges,
            [
                (0, [0.0, 4.0, 32.0], -4.0),
                (1, [0.0, 4.0, 32.0], 4.0),
                (2, [0.0, 4.0, 0.0], -4.0),
                (3, [0.0, 4.0, 0.0], 4.0),
            ]
        );
        assert!(pivots.iter().all(|(_, pivot)| matches!(
            pivot,
            Pivot::Edge { axis, .. } if *axis == [0.0, 0.0, -32.0]
        )));
    }

    #[test]
    fn what_is_no_square_is_left_alone() {
        let triangle = pivots(&square(8.0), &[0, 1, 2, 0, 1, 2], Deform::Sprite);
        let waving = pivots(
            &square(8.0),
            &[0, 1, 2, 0, 2, 3],
            Deform::Bulge {
                width: 1.0,
                height: 1.0,
                speed: 1.0,
            },
        );

        assert_eq!((triangle, waving), (Vec::new(), Vec::new()));
    }
}
