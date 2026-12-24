//! The visible surfaces of a BSP file of the Quake 3 family (`IBSP`, version 46 or 47).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use derive_more::Display;

const MAGIC: &[u8] = b"IBSP";
const VERSIONS: [u32; 2] = [46, 47];

const LUMP_SHADERS: usize = 1;
const LUMP_MODELS: usize = 7;
const LUMP_VERTICES: usize = 10;
const LUMP_INDICES: usize = 11;
const LUMP_SURFACES: usize = 13;
const LUMP_LIGHTMAPS: usize = 14;

const SHADER_BYTES: usize = 72;
const MODEL_BYTES: usize = 40;
const VERTEX_BYTES: usize = 44;
const SURFACE_BYTES: usize = 104;

const SURFACE_POLYGON: u32 = 1;
const SURFACE_PATCH: u32 = 2;
const SURFACE_MESH: u32 = 3;

const FLAG_SKY: u32 = 0x4;
const FLAG_NO_DRAW: u32 = 0x80;
const FLAG_HINT: u32 = 0x100;
const FLAG_SKIP: u32 = 0x200;
const CONTENT_LIQUIDS: u32 = 0x8 | 0x10 | 0x20;
const TOOL_SHADERS: &str = "textures/common/";

/// How many parts each side of a curved piece is cut into.
const PATCH_STEPS: usize = 6;
/// More than any map needs; a file asking for more is broken.
const MOST_VERTICES: usize = 4_000_000;

/// Why a file gives no geometry.
#[derive(Debug, Display, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BspError {
    /// The file does not start like a map.
    #[display("this is not a map file")]
    NotAMap,
    /// The file is a map of another game.
    #[display("map files of version {_0} are not known")]
    Version(u32),
    /// The file refers to data it does not hold.
    #[display("the map file is damaged")]
    Damaged,
}

impl core::error::Error for BspError {}

/// A corner of a triangle.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vertex {
    /// In game units, `z` points up.
    pub position: [f32; 3],
    /// The direction the surface faces.
    pub normal: [f32; 3],
    /// The place in the texture of the material.
    pub uv: [f32; 2],
    /// The place in the lightmap.
    pub light_uv: [f32; 2],
    /// The number of the lightmap, `None` for a surface that is lit by the colors of its corners.
    pub lightmap: Option<u32>,
    /// The light of the corner for surfaces without a lightmap.
    pub color: [u8; 4],
}

/// Triangles that share a material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    /// The index into [`Geometry::materials`].
    pub material: usize,
    /// The part of [`Model::solid`] or [`Model::liquid`] that holds the triangles.
    pub indices: Range<usize>,
}

/// The triangles of one part of a map, as indices into [`Geometry::vertices`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// Walls, floors and everything else that cannot be looked through.
    pub solid: Vec<u32>,
    /// Water, slime and lava.
    pub liquid: Vec<u32>,
    /// The materials of [`Model::solid`].
    pub solid_batches: Vec<Batch>,
    /// The materials of [`Model::liquid`].
    pub liquid_batches: Vec<Batch>,
    /// Where the sky is seen.
    pub sky: Vec<u32>,
    /// The materials of [`Model::sky`].
    pub sky_batches: Vec<Batch>,
    /// The box around the brushes of the mapper, as the lowest and highest corner, if the file
    /// tells one. It leaves out the far surroundings q3map2 builds from a `_skybox`.
    pub brushes: Option<([f32; 3], [f32; 3])>,
}

/// The surfaces of a map that the game draws, without the invisible helpers of the mappers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Geometry {
    /// The corners of all triangles.
    pub vertices: Vec<Vertex>,
    /// The world first, then the parts that can move, like doors and platforms. The game calls them `*1`
    /// and so on.
    pub models: Vec<Model>,
    /// The names of the shaders or textures the surfaces use, in lower case.
    pub materials: Vec<String>,
    /// Pictures of the light that falls on the surfaces, each [`LIGHTMAP_SIDE`] pixels wide and high with
    /// three bytes for red, green and blue.
    pub lightmaps: Vec<u8>,
}

/// The width and height of a lightmap.
pub const LIGHTMAP_SIDE: usize = 128;

/// The triangles of the materials of one part of a map.
type Sorted = BTreeMap<usize, Vec<u32>>;

fn batched(sorted: Sorted) -> (Vec<u32>, Vec<Batch>) {
    let mut indices = Vec::new();
    let batches = sorted
        .into_iter()
        .map(|(material, triangles)| {
            let start = indices.len();
            indices.extend(triangles);
            Batch {
                material,
                indices: start..indices.len(),
            }
        })
        .collect();
    (indices, batches)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Solid,
    Liquid,
    Sky,
    Unseen,
}

impl Geometry {
    /// Reads the surfaces of a map file.
    pub fn parse(bsp: &[u8]) -> Result<Self, BspError> {
        if bsp.get(..MAGIC.len()) != Some(MAGIC) {
            return Err(BspError::NotAMap);
        }
        let version = number(bsp, MAGIC.len()).ok_or(BspError::NotAMap)?;
        if !VERSIONS.contains(&version) {
            return Err(BspError::Version(version));
        }
        Reader::new(bsp)?.geometry()
    }

    /// The smallest box around the world within its brushes, as its lowest and highest corner;
    /// `None` for an empty map.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let world = self.models.first()?;
        let within = |corner: &[f32; 3]| {
            world.brushes.is_none_or(|(low, high)| {
                (0..3).all(|axis| (low[axis]..=high[axis]).contains(&corner[axis]))
            })
        };
        let mut corners = world
            .solid
            .iter()
            .chain(&world.liquid)
            .filter_map(|&index| self.vertices.get(index as usize))
            .map(|vertex| vertex.position)
            .filter(within);
        let first = corners.next()?;
        Some(corners.fold((first, first), |(low, high), corner| {
            (
                core::array::from_fn(|axis| low[axis].min(corner[axis])),
                core::array::from_fn(|axis| high[axis].max(corner[axis])),
            )
        }))
    }
}

fn shader_name(shader: &[u8]) -> &[u8] {
    shader
        .get(..64)
        .and_then(|name| name.split(|&byte| byte == 0).next())
        .unwrap_or_default()
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?))
}

fn count(bytes: &[u8], at: usize) -> Result<usize, BspError> {
    number(bytes, at)
        .and_then(|number| usize::try_from(number).ok())
        .ok_or(BspError::Damaged)
}

fn decimal(bytes: &[u8], at: usize) -> Result<f32, BspError> {
    number(bytes, at)
        .map(f32::from_bits)
        .filter(|value| value.is_finite())
        .ok_or(BspError::Damaged)
}

/// Real maps hold places in pictures that are no numbers, which only spoil their own corner.
fn lenient(bytes: &[u8], at: usize) -> f32 {
    decimal(bytes, at).unwrap_or_default()
}

fn triple(bytes: &[u8], at: usize) -> Result<[f32; 3], BspError> {
    Ok([
        decimal(bytes, at)?,
        decimal(bytes, at + 4)?,
        decimal(bytes, at + 8)?,
    ])
}

/// The records of `length` entries starting at `first`.
fn records(lump: &[u8], size: usize, first: usize, length: usize) -> Result<&[u8], BspError> {
    let start = first.checked_mul(size).ok_or(BspError::Damaged)?;
    let end = length
        .checked_mul(size)
        .and_then(|bytes| start.checked_add(bytes))
        .ok_or(BspError::Damaged)?;
    lump.get(start..end).ok_or(BspError::Damaged)
}

struct Reader<'a> {
    shaders: &'a [u8],
    models: &'a [u8],
    vertices: &'a [u8],
    indices: &'a [u8],
    surfaces: &'a [u8],
    lightmaps: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bsp: &'a [u8]) -> Result<Self, BspError> {
        let lump = |index: usize| {
            let entry = 8 + index * 8;
            records(bsp, 1, count(bsp, entry)?, count(bsp, entry + 4)?)
        };
        Ok(Self {
            shaders: lump(LUMP_SHADERS)?,
            models: lump(LUMP_MODELS)?,
            vertices: lump(LUMP_VERTICES)?,
            indices: lump(LUMP_INDICES)?,
            surfaces: lump(LUMP_SURFACES)?,
            lightmaps: lump(LUMP_LIGHTMAPS)?,
        })
    }

    fn geometry(&self) -> Result<Geometry, BspError> {
        let vertices = self
            .vertices
            .as_chunks::<VERTEX_BYTES>()
            .0
            .iter()
            .map(|vertex| {
                Ok(Vertex {
                    position: triple(vertex, 0)?,
                    uv: [lenient(vertex, 12), lenient(vertex, 16)],
                    light_uv: [lenient(vertex, 20), lenient(vertex, 24)],
                    normal: triple(vertex, 28)?,
                    lightmap: None,
                    color: [vertex[40], vertex[41], vertex[42], vertex[43]],
                })
            })
            .collect::<Result<Vec<_>, BspError>>()?;
        let lightmap_bytes = LIGHTMAP_SIDE * LIGHTMAP_SIDE * 3;
        let whole_lightmaps = self.lightmaps.len() / lightmap_bytes * lightmap_bytes;
        let mut geometry = Geometry {
            vertices,
            models: Vec::new(),
            materials: self
                .shaders
                .as_chunks::<SHADER_BYTES>()
                .0
                .iter()
                .map(|shader| String::from_utf8_lossy(shader_name(shader)).to_ascii_lowercase())
                .collect(),
            lightmaps: self.lightmaps[..whole_lightmaps].into(),
        };
        for model in self.models.as_chunks::<MODEL_BYTES>().0 {
            let surfaces = records(
                self.surfaces,
                SURFACE_BYTES,
                count(model, 24)?,
                count(model, 28)?,
            )?;
            let mut sorted = [Sorted::new(), Sorted::new(), Sorted::new()];
            for surface in surfaces.as_chunks::<SURFACE_BYTES>().0 {
                self.surface(surface, &mut geometry.vertices, &mut sorted)?;
            }
            let [
                (solid, solid_batches),
                (liquid, liquid_batches),
                (sky, sky_batches),
            ] = sorted.map(batched);
            geometry.models.push(Model {
                solid,
                liquid,
                solid_batches,
                liquid_batches,
                sky,
                sky_batches,
                brushes: triple(model, 0)
                    .ok()
                    .zip(triple(model, 12).ok())
                    .filter(|(low, high)| low.iter().zip(high).all(|(low, high)| low < high)),
            });
        }
        Ok(geometry)
    }

    fn look(&self, shader: usize) -> Result<Look, BspError> {
        let shader = records(self.shaders, SHADER_BYTES, shader, 1)?;
        let name = shader_name(shader);
        let flags = number(shader, 64).ok_or(BspError::Damaged)?;
        let contents = number(shader, 68).ok_or(BspError::Damaged)?;
        let helper = flags & (FLAG_NO_DRAW | FLAG_HINT | FLAG_SKIP) != 0
            || name.starts_with(TOOL_SHADERS.as_bytes());
        Ok(
            if contents & CONTENT_LIQUIDS != 0 && flags & FLAG_NO_DRAW == 0 {
                Look::Liquid
            } else if flags & FLAG_SKY != 0 {
                Look::Sky
            } else if helper {
                Look::Unseen
            } else {
                Look::Solid
            },
        )
    }

    fn surface(
        &self,
        surface: &[u8],
        vertices: &mut Vec<Vertex>,
        [solid, liquid, sky]: &mut [Sorted; 3],
    ) -> Result<(), BspError> {
        let material = count(surface, 0)?;
        let sorted = match self.look(material)? {
            Look::Solid => solid,
            Look::Liquid => liquid,
            Look::Sky => sky,
            Look::Unseen => return Ok(()),
        };
        let triangles = sorted.entry(material).or_default();
        let first = count(surface, 12)?;
        let length = count(surface, 16)?;
        if first
            .checked_add(length)
            .is_none_or(|end| end > self.vertices.len() / VERTEX_BYTES)
        {
            return Err(BspError::Damaged);
        }
        // Negative numbers, which are large as unsigned ones, stand for surfaces without a lightmap.
        let lightmaps = self.lightmaps.len() / (LIGHTMAP_SIDE * LIGHTMAP_SIDE * 3);
        let lightmap = number(surface, 28)
            .filter(|&lightmap| usize::try_from(lightmap).is_ok_and(|index| index < lightmaps));
        for vertex in &mut vertices[first..first + length] {
            vertex.lightmap = lightmap;
        }
        match number(surface, 8).ok_or(BspError::Damaged)? {
            SURFACE_POLYGON | SURFACE_MESH => {
                let indices = records(self.indices, 4, count(surface, 20)?, count(surface, 24)?)?;
                for corner in indices.as_chunks::<4>().0 {
                    let offset = count(corner, 0)?;
                    if offset >= length {
                        return Err(BspError::Damaged);
                    }
                    triangles.push(index(first + offset)?);
                }
                Ok(())
            }
            SURFACE_PATCH => {
                let size = [count(surface, 96)?, count(surface, 100)?];
                patch(vertices, triangles, first..first + length, size)
            }
            _ => Ok(()),
        }
    }
}

fn index(vertex: usize) -> Result<u32, BspError> {
    u32::try_from(vertex).map_err(|_| BspError::Damaged)
}

/// The point at `t`, from 0 to 1, of the curve that the three control points describe.
fn bend([start, control, end]: [Vertex; 3], t: f32) -> Vertex {
    let weights = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
    let mix = |values: [[f32; 3]; 3]| {
        core::array::from_fn(|axis| {
            (0..3)
                .map(|point| weights[point] * values[point][axis])
                .sum()
        })
    };
    let mix_pairs = |values: [[f32; 2]; 3]| {
        core::array::from_fn(|axis| {
            (0..3)
                .map(|point| weights[point] * values[point][axis])
                .sum()
        })
    };
    Vertex {
        position: mix([start.position, control.position, end.position]),
        normal: mix([start.normal, control.normal, end.normal]),
        uv: mix_pairs([start.uv, control.uv, end.uv]),
        light_uv: mix_pairs([start.light_uv, control.light_uv, end.light_uv]),
        lightmap: control.lightmap,
        color: core::array::from_fn(|channel| {
            let values = [start, control, end].map(|point| f32::from(point.color[channel]));
            let mixed: f32 = (0..3).map(|point| weights[point] * values[point]).sum();
            mixed.round() as u8
        }),
    }
}

/// Cuts a curved surface, a grid of control points, into triangles.
fn patch(
    vertices: &mut Vec<Vertex>,
    triangles: &mut Vec<u32>,
    controls: Range<usize>,
    [width, height]: [usize; 2],
) -> Result<(), BspError> {
    let odd_sides = width >= 3 && height >= 3 && width % 2 == 1 && height % 2 == 1;
    if !odd_sides || width.checked_mul(height) != Some(controls.len()) {
        return Err(BspError::Damaged);
    }
    let first = controls.start;
    for row in (0..height - 1).step_by(2) {
        for column in (0..width - 1).step_by(2) {
            let points: [[Vertex; 3]; 3] = core::array::from_fn(|y| {
                core::array::from_fn(|x| vertices[first + (row + y) * width + column + x])
            });
            let start = vertices.len();
            if start > MOST_VERTICES {
                return Err(BspError::Damaged);
            }
            for y in 0..=PATCH_STEPS {
                let down = y as f32 / PATCH_STEPS as f32;
                for x in 0..=PATCH_STEPS {
                    let across = x as f32 / PATCH_STEPS as f32;
                    vertices.push(bend(points.map(|row| bend(row, across)), down));
                }
            }
            let side = PATCH_STEPS + 1;
            for y in 0..PATCH_STEPS {
                for x in 0..PATCH_STEPS {
                    let corner = start + y * side + x;
                    for vertex in [
                        corner,
                        corner + side,
                        corner + 1,
                        corner + 1,
                        corner + side,
                        corner + side + 1,
                    ] {
                        triangles.push(index(vertex)?);
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod geometry_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::map;

    const FLOOR: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [64.0, 0.0, 0.0],
        [64.0, 32.0, 0.0],
        [0.0, 32.0, 0.0],
    ];

    #[test]
    fn the_surfaces_of_the_world_become_triangles() {
        let geometry = Geometry::parse(&map::bsp_of_quads(&[FLOOR, FLOOR])).expect("a map");

        assert_eq!(geometry.models.len(), 1);
        assert_eq!(
            geometry.models[0].solid,
            [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7]
        );
        assert_eq!(geometry.bounds(), Some(([0.0; 3], [64.0, 32.0, 0.0])));
    }

    #[test]
    fn far_surroundings_outside_the_brushes_are_left_out_of_the_bounds() {
        let far = FLOOR.map(|[x, y, z]| [x * 1000.0, y * 1000.0, z]);
        let mut geometry = Geometry::parse(&map::bsp_of_quads(&[FLOOR, far])).expect("a map");
        let everything = geometry.bounds();
        geometry.models[0].brushes = Some(([-1.0; 3], [100.0; 3]));

        assert_eq!(everything, Some(([0.0; 3], [64_000.0, 32_000.0, 0.0])));
        assert_eq!(geometry.bounds(), Some(([0.0; 3], [64.0, 32.0, 0.0])));
    }

    #[test]
    fn sky_surfaces_are_kept_apart() {
        let geometry = Geometry::parse(&map::bsp_with_sky(&[FLOOR], &[FLOOR])).expect("a map");

        let world = &geometry.models[0];
        assert_eq!(
            (world.solid.as_slice(), world.sky.as_slice()),
            ([0, 1, 2, 0, 2, 3].as_slice(), [4, 5, 6, 4, 6, 7].as_slice())
        );
        assert_eq!(
            world.sky_batches,
            [Batch {
                material: 1,
                indices: 0..6
            }]
        );
    }

    #[rstest]
    #[case::empty(Vec::new(), BspError::NotAMap)]
    #[case::other_file(b"PK\x03\x04 something".to_vec(), BspError::NotAMap)]
    #[case::other_game(b"IBSP\x1e\0\0\0".to_vec(), BspError::Version(30))]
    #[case::cut_off(map::bsp_of_quads(&[FLOOR])[..200].to_vec(), BspError::Damaged)]
    fn unusable_files_are_refused(#[case] file: Vec<u8>, #[case] expected: BspError) {
        assert_eq!(Geometry::parse(&file), Err(expected));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: parses a damaged map for every byte"
    )]
    fn damaged_files_never_end_the_program() {
        let map = map::bsp_of_quads(&[FLOOR]);
        for position in 0..map.len() {
            let mut damaged = map.clone();
            damaged[position] = 0xff;

            drop(Geometry::parse(&damaged));
        }
    }

    #[test]
    fn a_curve_passes_through_its_ends_and_bends_towards_the_middle() {
        let at = |x, z| Vertex {
            position: [x, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            ..Vertex::default()
        };
        let mut vertices: Vec<Vertex> = [0.0, 1.0, 2.0]
            .into_iter()
            .flat_map(|_| [at(0.0, 0.0), at(10.0, 10.0), at(20.0, 0.0)])
            .collect();
        let mut triangles = Vec::new();

        patch(&mut vertices, &mut triangles, 0..9, [3, 3]).expect("cut");

        assert_eq!(triangles.len(), PATCH_STEPS * PATCH_STEPS * 6);
        let first_row = &vertices[9..=9 + PATCH_STEPS];
        assert_eq!(first_row[0].position, [0.0, 0.0, 0.0]);
        assert_eq!(first_row[PATCH_STEPS / 2].position, [10.0, 0.0, 5.0]);
        assert_eq!(first_row[PATCH_STEPS].position, [20.0, 0.0, 0.0]);
    }
}
