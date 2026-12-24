//! The model files of the game (`.md3`): surfaces with one set of corners for every frame, and tags that
//! tell where other models are attached.

use alloc::string::String;
use alloc::vec::Vec;

use derive_more::Display;
use glam::{Affine3A, Mat3A, Vec3, Vec3A};

const IDENT: &[u8] = b"IDP3";
const VERSION: i32 = 15;
const NAME: usize = 64;
const MOST_FRAMES: usize = 2048;
const MOST_TAGS: usize = 64;
const MOST_SURFACES: usize = 64;
const MOST_CORNERS: usize = 16_384;
const MOST_TRIANGLES: usize = 32_768;
/// The coordinates of corners are stored in 64th units.
const UNIT: f32 = 1.0 / 64.0;

/// The file is no model that can be read.
#[derive(Debug, Display, Clone, Copy, PartialEq, Eq)]
#[display("the model file is damaged or of an unknown kind")]
pub struct Md3Error;

impl core::error::Error for Md3Error {}

/// A corner of a surface in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Where it is.
    pub position: Vec3,
    /// Which way it faces.
    pub normal: Vec3,
}

/// Triangles that share one picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// The name in lower case, by which skins choose the picture.
    pub name: String,
    /// The material the file names, which may be empty.
    pub shader: String,
    /// Three corners for every triangle.
    pub triangles: Vec<u16>,
    /// Where each corner is on the picture.
    pub uvs: Vec<[f32; 2]>,
    /// The corners of all frames, one frame after the other.
    points: Vec<Point>,
}

impl Surface {
    /// The corners of a frame; a frame behind the last one shows the last one.
    pub fn frame(&self, frame: usize) -> &[Point] {
        let corners = self.uvs.len();
        let last = (self.points.len() / corners.max(1)).saturating_sub(1);
        let start = frame.min(last) * corners;
        self.points.get(start..start + corners).unwrap_or_default()
    }
}

/// A model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// The surfaces.
    pub surfaces: Vec<Surface>,
    tag_names: Vec<String>,
    /// The tags of all frames, one frame after the other.
    tags: Vec<Affine3A>,
}

/// A part of the file, read from its begin.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn at(self, offset: usize) -> Result<Self, Md3Error> {
        self.0.get(offset..).map(Self).ok_or(Md3Error)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], Md3Error> {
        let (taken, rest) = self.0.split_first_chunk::<N>().ok_or(Md3Error)?;
        self.0 = rest;
        Ok(*taken)
    }

    fn int(&mut self) -> Result<i32, Md3Error> {
        self.take().map(i32::from_le_bytes)
    }

    /// A count or an offset, which cannot be negative or more than `most`.
    fn count(&mut self, most: usize) -> Result<usize, Md3Error> {
        usize::try_from(self.int()?)
            .ok()
            .filter(|&count| count <= most)
            .ok_or(Md3Error)
    }

    fn short(&mut self) -> Result<i16, Md3Error> {
        self.take().map(i16::from_le_bytes)
    }

    fn float(&mut self) -> Result<f32, Md3Error> {
        let value = self.take().map(f32::from_le_bytes)?;
        Ok(if value.is_finite() { value } else { 0.0 })
    }

    fn vector(&mut self) -> Result<Vec3A, Md3Error> {
        Ok(Vec3A::new(self.float()?, self.float()?, self.float()?))
    }

    fn name(&mut self) -> Result<String, Md3Error> {
        let raw = self.take::<NAME>()?;
        let end = raw.iter().position(|&byte| byte == 0).unwrap_or(NAME);
        Ok(String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase())
    }
}

/// The direction two angles in 256th turns stand for.
fn normal([longitude, latitude]: [u8; 2]) -> Vec3 {
    let angle = |byte: u8| f32::from(byte) * core::f32::consts::TAU / 255.0;
    let (latitude_sin, latitude_cos) = angle(latitude).sin_cos();
    let (longitude_sin, longitude_cos) = angle(longitude).sin_cos();
    Vec3::new(
        latitude_cos * longitude_sin,
        latitude_sin * longitude_sin,
        longitude_cos,
    )
}

fn surface(file: Bytes<'_>, frames: usize) -> Result<(Surface, usize), Md3Error> {
    let mut header = file;
    if header.take::<4>()? != IDENT {
        return Err(Md3Error);
    }
    let name = header.name()?;
    let _flags = header.int()?;
    if header.count(MOST_FRAMES)? != frames {
        return Err(Md3Error);
    }
    let shaders = header.count(MOST_SURFACES * 4)?;
    let corners = header.count(MOST_CORNERS)?;
    let triangles = header.count(MOST_TRIANGLES)?;
    let length = file.0.len();
    let [at_triangles, at_shaders, at_uvs, at_points, end] = [
        header.count(length)?,
        header.count(length)?,
        header.count(length)?,
        header.count(length)?,
        header.count(length)?,
    ];

    let mut reader = file.at(at_triangles)?;
    let triangles = (0..triangles * 3)
        .map(|_| {
            let corner = reader.count(corners.saturating_sub(1))?;
            u16::try_from(corner).map_err(|_| Md3Error)
        })
        .collect::<Result<_, _>>()?;
    let shader = if shaders > 0 {
        file.at(at_shaders)?.name()?
    } else {
        String::new()
    };
    let mut reader = file.at(at_uvs)?;
    let uvs = (0..corners)
        .map(|_| Ok([reader.float()?, reader.float()?]))
        .collect::<Result<Vec<_>, Md3Error>>()?;
    let mut reader = file.at(at_points)?;
    // The size is checked before anything is reserved for it.
    if reader.0.len() / 8 < corners * frames {
        return Err(Md3Error);
    }
    let points = (0..corners * frames)
        .map(|_| {
            let mut coordinate = || reader.short().map(|value| f32::from(value) * UNIT);
            let position = Vec3::new(coordinate()?, coordinate()?, coordinate()?);
            let normal = normal(reader.take()?);
            Ok(Point { position, normal })
        })
        .collect::<Result<_, Md3Error>>()?;
    if end == 0 {
        return Err(Md3Error);
    }
    let surface = Surface {
        name,
        shader,
        triangles,
        uvs,
        points,
    };
    Ok((surface, end))
}

impl Model {
    /// Reads a model file.
    pub fn parse(content: &[u8]) -> Result<Self, Md3Error> {
        let file = Bytes(content);
        let mut header = file;
        if header.take::<4>()? != IDENT || header.int()? != VERSION {
            return Err(Md3Error);
        }
        let _name = header.name()?;
        let _flags = header.int()?;
        let frames = header.count(MOST_FRAMES)?;
        let tag_count = header.count(MOST_TAGS)?;
        let surface_count = header.count(MOST_SURFACES)?;
        let _skins = header.int()?;
        let _at_frames = header.int()?;
        let at_tags = header.count(content.len())?;
        let mut at_surface = header.count(content.len())?;

        let mut reader = file.at(at_tags)?;
        let mut tag_names = Vec::with_capacity(tag_count);
        let mut tags = Vec::new();
        for frame in 0..frames {
            for _ in 0..tag_count {
                let name = reader.name()?;
                if frame == 0 {
                    tag_names.push(name);
                }
                let origin = reader.vector()?;
                let axes = Mat3A::from_cols(reader.vector()?, reader.vector()?, reader.vector()?);
                tags.push(Affine3A {
                    matrix3: axes,
                    translation: origin,
                });
            }
        }

        let surfaces = (0..surface_count)
            .map(|_| {
                let (surface, length) = surface(file.at(at_surface)?, frames)?;
                at_surface = at_surface.saturating_add(length);
                Ok(surface)
            })
            .collect::<Result<_, Md3Error>>()?;
        Ok(Self {
            surfaces,
            tag_names,
            tags,
        })
    }

    /// Where a tag is between two frames, as seen from the model; `None` if the model has no such tag.
    pub fn tag(&self, name: &str, frames: crate::model::animation::Blend) -> Option<Affine3A> {
        let count = self.tag_names.len();
        let index = self.tag_names.iter().position(|known| known == name)?;
        let last = (self.tags.len() / count).checked_sub(1)?;
        let of = |frame: usize| self.tags.get(frame.min(last) * count + index).copied();
        let (from, to) = (of(frames.from)?, of(frames.to)?);
        let mix = |from: Vec3A, to: Vec3A| from.lerp(to, frames.part);
        let axis = |from: Vec3A, to: Vec3A| mix(from, to).normalize_or_zero();
        Some(Affine3A {
            matrix3: Mat3A::from_cols(
                axis(from.matrix3.x_axis, to.matrix3.x_axis),
                axis(from.matrix3.y_axis, to.matrix3.y_axis),
                axis(from.matrix3.z_axis, to.matrix3.z_axis),
            ),
            translation: mix(from.translation, to.translation),
        })
    }
}

#[cfg(test)]
mod md3_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::model::animation::Blend;
    use crate::model::test_models;

    #[test]
    fn surfaces_and_tags_of_every_frame_are_read() {
        let file = test_models::md3(&[("tag_head", [0.0, 0.0, 8.0])], "models/test/skin.tga", 2);

        let model = Model::parse(&file).expect("a model");

        let [surface] = model.surfaces.as_slice() else {
            panic!("one surface: {:?}", model.surfaces);
        };
        assert_eq!(surface.name, "body");
        assert_eq!(surface.shader, "models/test/skin.tga");
        assert_eq!(surface.triangles, [0, 1, 2]);
        assert_eq!(surface.frame(0)[1].position, Vec3::new(8.0, 0.0, 0.0));
        assert_eq!(surface.frame(1)[1].position, Vec3::new(8.0, 0.0, 1.0));
        assert_eq!(surface.frame(9), surface.frame(1));
        assert!(surface.frame(0)[0].normal.abs_diff_eq(Vec3::Z, 1e-3));
        let half = Blend {
            from: 0,
            to: 1,
            part: 0.5,
        };
        let tag = model.tag("tag_head", half).expect("a tag");
        assert_eq!(tag.translation, Vec3A::new(0.0, 0.0, 8.5));
        assert_eq!(model.tag("tag_flash", half), None);
    }

    #[rstest]
    #[case::empty(0)]
    #[case::header_only(108)]
    #[case::cut_off(300)]
    fn damaged_files_are_refused(#[case] length: usize) {
        let file = test_models::md3(&[("tag_head", [0.0; 3])], "skin", 2);

        assert_eq!(Model::parse(&file[..length]), Err(Md3Error));
    }

    #[test]
    fn a_huge_count_reserves_nothing() {
        let mut file = test_models::md3(&[], "skin", 1);
        file[76..80].copy_from_slice(&i32::MAX.to_le_bytes());

        assert_eq!(Model::parse(&file), Err(Md3Error));
    }
}
