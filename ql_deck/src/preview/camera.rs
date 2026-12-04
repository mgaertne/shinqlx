//! From where the scene is looked at. Directions follow the game: `z` points up, yaw turns counterclockwise
//! from the `x` axis and a positive pitch looks down.

use eframe::egui;
use glam::{
    Mat4, Vec3,
    camera::rh::{proj, view},
};

/// The horizontal field of view in degrees.
const FIELD_OF_VIEW: f32 = 100.0;
const NEAR: f32 = 4.0;
/// Looking straight up or down leaves no direction to the side.
const STEEPEST: f32 = 89.0;
const CHASE_DISTANCE: f32 = 140.0;
const CHASE_HEIGHT: f32 = 24.0;

/// The direction a view with these angles in degrees looks in.
#[must_use]
pub(super) fn direction(pitch: f32, yaw: f32) -> Vec3 {
    let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
    Vec3::new(
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    )
}

/// An eye and where it looks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct View {
    pub(super) eye: Vec3,
    pub(super) pitch: f32,
    pub(super) yaw: f32,
}

impl View {
    /// Behind and a little above someone with the eyes at `eye`.
    pub(super) fn chasing(eye: Vec3, pitch: f32, yaw: f32) -> Self {
        let behind = eye - direction(pitch, yaw) * CHASE_DISTANCE + Vec3::Z * CHASE_HEIGHT;
        Self {
            eye: behind,
            pitch,
            yaw,
        }
    }

    pub(super) fn turned(self, right: f32, down: f32) -> Self {
        Self {
            yaw: (self.yaw - right).rem_euclid(360.0),
            pitch: (self.pitch + down).clamp(-STEEPEST, STEEPEST),
            ..self
        }
    }

    /// Moved by distances along the view, to its right and straight up.
    pub(super) fn moved(self, forward: f32, right: f32, up: f32) -> Self {
        let ahead = direction(self.pitch, self.yaw);
        let side = direction(0.0, self.yaw - 90.0);
        Self {
            eye: self.eye + ahead * forward + side * right + Vec3::Z * up,
            ..self
        }
    }

    /// The directions ahead, to the left and up of the picture, like the axes of the game.
    pub(super) fn axes(&self) -> [Vec3; 3] {
        let ahead = direction(self.pitch.clamp(-STEEPEST, STEEPEST), self.yaw);
        let left = direction(0.0, self.yaw + 90.0);
        [ahead, left, ahead.cross(left)]
    }

    /// What turns positions of the map into positions on a picture of this shape.
    pub(super) fn projection(&self, aspect: f32) -> Mat4 {
        let half = (FIELD_OF_VIEW.to_radians() / 2.0).tan();
        let vertical = 2.0 * (half / aspect).atan();
        let ahead = direction(self.pitch.clamp(-STEEPEST, STEEPEST), self.yaw);
        proj::directx::perspective_infinite_reverse(vertical, aspect, NEAR)
            * view::look_to_mat4(self.eye, ahead, Vec3::Z)
    }

    /// Where a position of the map appears in `area`, `None` behind the eye.
    pub(super) fn on_screen(&self, position: Vec3, area: egui::Rect) -> Option<egui::Pos2> {
        let clip = self.projection(area.aspect_ratio()) * position.extend(1.0);
        (clip.w > NEAR).then(|| {
            let (x, y) = (clip.x / clip.w, clip.y / clip.w);
            egui::pos2(
                area.center().x + x * area.width() / 2.0,
                area.center().y - y * area.height() / 2.0,
            )
        })
    }
}

#[cfg(test)]
mod camera_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn close(left: Vec3, right: Vec3) -> bool {
        left.distance(right) < 0.001
    }

    #[rstest]
    #[case::east(0.0, 0.0, Vec3::X)]
    #[case::north(0.0, 90.0, Vec3::Y)]
    #[case::down(90.0, 0.0, Vec3::NEG_Z)]
    fn angles_are_those_of_the_game(#[case] pitch: f32, #[case] yaw: f32, #[case] expected: Vec3) {
        assert!(close(direction(pitch, yaw), expected));
    }

    #[test]
    fn what_is_ahead_is_in_the_middle_and_what_is_right_on_the_right() {
        let view = View::default();
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));

        let ahead = view.on_screen(Vec3::new(100.0, 0.0, 0.0), area);
        let right = view
            .on_screen(Vec3::new(100.0, -50.0, 0.0), area)
            .expect("ahead");

        assert_eq!(ahead, Some(area.center()));
        assert!(right.x > area.center().x);
        assert_eq!(view.on_screen(Vec3::new(-100.0, 0.0, 0.0), area), None);
    }

    #[test]
    fn turning_and_moving_follow_the_view() {
        let view = View::default().turned(90.0, 200.0);

        assert_eq!((view.yaw, view.pitch), (270.0, STEEPEST));
        let moved = View::default().moved(10.0, 5.0, 2.0);
        assert!(close(moved.eye, Vec3::new(10.0, -5.0, 2.0)));
        let [ahead, left, up] = View::default().turned(0.0, 90.0).axes();
        assert!(close(ahead, direction(STEEPEST, 0.0)) && close(left, Vec3::Y));
        assert!(up.x > 0.9 && up.dot(ahead).abs() < 0.001);
        let chasing = View::chasing(Vec3::ZERO, 0.0, 0.0);
        assert!(close(
            chasing.eye,
            Vec3::new(-CHASE_DISTANCE, 0.0, CHASE_HEIGHT)
        ));
    }
}
