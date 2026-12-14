//! The pellets of a shotgun blast, spread as the server traces them.

use core::f64::consts::{FRAC_PI_3, FRAC_PI_4};

use crate::EntityState;

/// The number the game gives the event of a shotgun blast.
pub(crate) const EVENT_SHOTGUN: u32 = 51;
/// How many pellets a blast has.
pub const PELLETS: usize = 20;
/// The distance at which the radius of a ring of pellets is measured.
const PATTERN_DISTANCE: f32 = 8192.0 * 16.0;

/// Where a blast starts and the point that tells its direction.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Aim {
    pub(crate) from: [f32; 3],
    towards: [f32; 3],
}

impl Aim {
    pub(crate) fn of(state: &EntityState) -> Self {
        Self {
            from: state.trajectory().base,
            towards: state.second_origin(),
        }
    }

    /// The directions of the pellets, each of length 1.
    pub(crate) fn pellets(&self) -> [[f32; 3]; PELLETS] {
        let forward = unit(core::array::from_fn(|axis| {
            self.towards[axis] - self.from[axis]
        }));
        let right = perpendicular(forward);
        let up = cross(forward, right);
        core::array::from_fn(|pellet| {
            let (across, above) = offset(pellet);
            unit(core::array::from_fn(|axis| {
                forward[axis] * PATTERN_DISTANCE + right[axis] * across + up[axis] * above
            }))
        })
    }
}

/// How far a pellet lands to the right of and above the middle, at [`PATTERN_DISTANCE`].
fn offset(pellet: usize) -> (f32, f32) {
    let place = pellet as f64;
    let (radius, angle) = match pellet {
        0..6 => (4000.0, (place - 20.0) * FRAC_PI_3),
        // The game adds 30 radians, not degrees.
        6..12 => (8000.0, place * FRAC_PI_3 + 30.0),
        _ => (12000.0, place * FRAC_PI_4),
    };
    ((angle.cos() * radius) as f32, (angle.sin() * radius) as f32)
}

fn unit(vector: [f32; 3]) -> [f32; 3] {
    let length = vector.iter().map(|part| part * part).sum::<f32>().sqrt();
    if length > 0.0 {
        vector.map(|part| part / length)
    } else {
        vector
    }
}

fn cross([ax, ay, az]: [f32; 3], [bx, by, bz]: [f32; 3]) -> [f32; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// The direction the game takes as "right": that of the axis the vector leans on least.
fn perpendicular(forward: [f32; 3]) -> [f32; 3] {
    let (mut least, mut chosen) = (1.0, 0);
    for (axis, part) in forward.iter().enumerate() {
        if part.abs() < least {
            (least, chosen) = (part.abs(), axis);
        }
    }
    let along = forward[chosen];
    unit(core::array::from_fn(|axis| {
        let straight = if axis == chosen { 1.0 } else { 0.0 };
        straight - forward[axis] * along
    }))
}

#[cfg(test)]
mod shotgun_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn ahead() -> Aim {
        Aim {
            from: [10.0, 0.0, 0.0],
            towards: [4106.0, 0.0, 0.0],
        }
    }

    #[test]
    fn the_pellets_form_three_rings_around_the_aim() {
        let radii = ahead()
            .pellets()
            .map(|[x, y, z]| (y.hypot(z) / x * PATTERN_DISTANCE).round() as u32);

        let expected: [u32; PELLETS] = core::array::from_fn(|pellet| match pellet {
            0..6 => 4000,
            6..12 => 8000,
            _ => 12000,
        });
        assert_eq!(radii, expected);
    }

    #[test]
    fn the_first_pellet_of_an_aim_along_x_lands_low_on_the_negative_side() {
        let [x, y, z] = ahead().pellets()[0];

        let landed = [y, z].map(|part| (part / x * PATTERN_DISTANCE).round());

        assert_eq!(landed, [-2000.0, -3464.0]);
    }

    #[test]
    fn right_is_at_a_right_angle_to_the_aim() {
        let forward = unit([3.0, -2.0, 1.0]);

        let right = perpendicular(forward);

        let dot: f32 = forward.iter().zip(right).map(|(a, b)| a * b).sum();
        assert!(dot.abs() < 1e-6, "{dot}");
    }
}
