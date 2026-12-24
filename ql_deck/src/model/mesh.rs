//! Models with their pictures, put somewhere in the world.

use alloc::vec::Vec;

use glam::{Affine3A, Vec3};

use crate::model::animation::Blend;
use crate::model::md3::Model;

/// What a surface of a model shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    /// It is not drawn.
    Nothing,
    /// Its picture was not found.
    Plain,
    /// The picture with this number among those of the [`crate::model::Library`].
    Picture(usize),
}

/// A model and what its surfaces show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    /// The model.
    pub model: Model,
    /// One entry for every surface of the model.
    pub covers: Vec<Cover>,
}

/// A corner of a triangle in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Where it is.
    pub position: Vec3,
    /// Which way it faces.
    pub normal: Vec3,
    /// Where it is on the picture.
    pub uv: [f32; 2],
}

/// A mesh at one place, between two of its frames.
#[derive(Debug, Clone, Copy)]
pub struct Part<'a> {
    /// The mesh.
    pub mesh: &'a Mesh,
    /// The frames shown.
    pub frames: Blend,
    /// Where the model is in the world.
    pub place: Affine3A,
}

impl Mesh {
    /// The middle of the box around the first frame.
    pub fn middle(&self) -> Vec3 {
        let points = self
            .model
            .surfaces
            .iter()
            .flat_map(|surface| surface.frame(0))
            .map(|point| point.position);
        points
            .map(|point| (point, point))
            .reduce(|(low, high), (point, _)| (low.min(point), high.max(point)))
            .map_or(Vec3::ZERO, |(low, high)| (low + high) / 2.0)
    }
}

impl<'a> Part<'a> {
    /// A mesh in its first frame.
    pub fn still(mesh: &'a Mesh, place: Affine3A) -> Self {
        Self {
            mesh,
            frames: Blend::default(),
            place,
        }
    }

    /// A part attached to a tag of this one; `None` if there is no such tag.
    pub fn attached<'b>(&self, tag: &str, mesh: &'b Mesh, frames: Blend) -> Option<Part<'b>> {
        let tag = self.mesh.model.tag(tag, self.frames)?;
        Some(Part {
            mesh,
            frames,
            place: self.place * tag,
        })
    }

    /// Gives every corner of every triangle that is drawn, three after the other for a triangle.
    pub fn corners(&self, mut take: impl FnMut(Cover, Corner)) {
        for (surface, &cover) in self.mesh.model.surfaces.iter().zip(&self.mesh.covers) {
            if cover == Cover::Nothing {
                continue;
            }
            let (from, to) = (
                surface.frame(self.frames.from),
                surface.frame(self.frames.to),
            );
            for &index in &surface.triangles {
                let index = usize::from(index);
                let (Some(from), Some(to), Some(&uv)) =
                    (from.get(index), to.get(index), surface.uvs.get(index))
                else {
                    continue;
                };
                let position = from.position.lerp(to.position, self.frames.part);
                let normal = from.normal.lerp(to.normal, self.frames.part);
                take(
                    cover,
                    Corner {
                        position: self.place.transform_point3(position),
                        normal: self.place.transform_vector3(normal).normalize_or_zero(),
                        uv,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod mesh_tests {
    use glam::Vec3A;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::model::test_models;

    fn mesh(cover: Cover) -> Mesh {
        let file = test_models::md3(&[("tag_head", [0.0, 0.0, 8.0])], "skin", 2);
        Mesh {
            model: Model::parse(&file).expect("a model"),
            covers: Vec::from([cover]),
        }
    }

    #[test]
    fn corners_are_between_the_frames_and_where_the_part_is() {
        let mesh = mesh(Cover::Picture(3));
        let part = Part {
            mesh: &mesh,
            frames: Blend {
                from: 0,
                to: 1,
                part: 0.5,
            },
            place: Affine3A::from_translation(Vec3::new(100.0, 0.0, 0.0)),
        };
        let mut seen = Vec::new();

        part.corners(|cover, corner| seen.push((cover, corner.position)));

        assert_eq!(seen.len(), 3);
        assert_eq!(seen[1], (Cover::Picture(3), Vec3::new(108.0, 0.0, 0.5)));
    }

    #[test]
    fn the_middle_is_that_of_the_box_around_the_corners() {
        assert_eq!(mesh(Cover::Plain).middle(), Vec3::new(4.0, 4.0, 0.0));
        assert_eq!(Mesh::default().middle(), Vec3::ZERO);
    }

    #[test]
    fn parts_are_attached_where_the_tag_is_and_hidden_surfaces_stay_hidden() {
        let (body, head) = (mesh(Cover::Plain), mesh(Cover::Nothing));
        let part = Part::still(&body, Affine3A::from_translation(Vec3::X));

        let attached = part
            .attached("tag_head", &head, Blend::default())
            .expect("a tag");

        assert_eq!(attached.place.translation, Vec3A::new(1.0, 0.0, 8.0));
        assert!(
            part.attached("tag_weapon", &head, Blend::default())
                .is_none()
        );
        attached.corners(|_, _| panic!("nothing is drawn"));
    }
}
