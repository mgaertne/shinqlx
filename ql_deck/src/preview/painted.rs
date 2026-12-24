//! The map with the pictures of its materials and with its light, drawn stage by stage like the
//! game does.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::iter;
use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use eframe::wgpu::util::DeviceExt;
use eframe::wgpu::{self};
use ql_sqx::scene::Scene;

use super::renderer::{self, Layer, Mix, PipelineKind};
use super::sky;
use super::upload::{self, Uploader};
use crate::map::{
    self, Affine, AlphaTest, Animation, Batch, Blend, Coordinates, Cull, Deform, Factor, Form,
    Frame, Geometry, Light, Look, MOST_DEFORMS, Moment, Pivot, Sky, Stage, Texture, Vertex, Wave,
};

/// What a surface without a picture shows.
const PLAIN: [u8; 4] = [128, 128, 128, 255];
/// What a stage without a picture shows, which its light and colour make the most of.
const WHITE: [u8; 4] = [255; 4];

const CORNER: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2, 4 => Sint32, 5 => Unorm8x4,
    7 => Float32x4, 8 => Float32x4
];
const OFFSET: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![6 => Float32x3];

/// The corners of the map and the place of each model drawn.
fn buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Surface>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &CORNER,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<[f32; 3]>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &OFFSET,
        }),
    ]
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Surface {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    light_uv: [f32; 2],
    lightmap: i32,
    color: [u8; 4],
    /// For squares that turn to the eye, see [`Surface::turning`]; nothing else for the others.
    pivot: [f32; 4],
    pivot_axis: [f32; 4],
}

impl Surface {
    /// Marks the corner as one of a square that turns, as `painted.wgsl` reads it.
    fn turning(&mut self, pivot: Pivot) {
        let ([x, y, z], spread, axis) = match pivot {
            Pivot::Corner {
                center,
                radius,
                corner,
            } => (center, radius, [f32::from(corner), 0.0, 0.0]),
            Pivot::Edge {
                middle,
                reach,
                axis,
            } => (middle, reach, axis),
        };
        let [a, b, c] = axis;
        self.pivot = [x, y, z, spread];
        self.pivot_axis = [a, b, c, 1.0];
    }

    fn new(vertex: &Vertex, layers: u32) -> Self {
        let lightmap = vertex
            .lightmap
            .filter(|&lightmap| lightmap < layers)
            .and_then(|lightmap| i32::try_from(lightmap).ok());
        Self {
            position: vertex.position,
            normal: vertex.normal,
            uv: vertex.uv,
            light_uv: vertex.light_uv,
            lightmap: lightmap.unwrap_or(-1),
            color: vertex.color,
            pivot: [0.0; 4],
            pivot_axis: [0.0; 4],
        }
    }
}

/// The deforms of a material as `painted.wgsl` reads them: three rows each, the kind with its
/// numbers, then the form, base, amplitude and phase of its wave, then the frequency.
fn deform_rows(deforms: &[Deform]) -> [[f32; 4]; 3 * MOST_DEFORMS] {
    let wave_rows = |wave: &Wave| {
        let form = match wave.form {
            Form::Sine => 0.0,
            Form::Square => 1.0,
            Form::Triangle => 2.0,
            Form::Sawtooth => 3.0,
            Form::InverseSawtooth => 4.0,
            Form::Noise => 5.0,
        };
        let [base, amplitude, phase, frequency] =
            [wave.base, wave.amplitude, wave.phase, wave.frequency].map(|value| value as f32);
        ([form, base, amplitude, phase], [frequency, 0.0, 0.0, 0.0])
    };
    let mut rows = [[0.0; 4]; 3 * MOST_DEFORMS];
    for (deform, place) in deforms.iter().zip(rows.as_chunks_mut::<3>().0) {
        let (kind, numbers, (shape, frequency)) = match deform {
            Deform::Wave { spread, wave } => (1.0, [*spread, 0.0, 0.0], wave_rows(wave)),
            Deform::Bulge {
                width,
                height,
                speed,
            } => (2.0, [*width, *height, *speed], ([0.0; 4], [0.0; 4])),
            Deform::Move { direction, wave } => (3.0, *direction, wave_rows(wave)),
            Deform::Sprite => (4.0, [0.0; 3], ([0.0; 4], [0.0; 4])),
            Deform::LongSprite => (5.0, [0.0; 3], ([0.0; 4], [0.0; 4])),
        };
        let [a, b, c] = numbers.map(|value| value as f32);
        *place = [[kind, a, b, c], shape, frequency];
    }
    rows
}

fn turns(deform: &Deform) -> bool {
    matches!(deform, Deform::Sprite | Deform::LongSprite)
}

/// What the shader needs to draw a stage at one [`Moment`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Motion {
    before: [[f32; 4]; 2],
    after: [[f32; 4]; 2],
    /// The amplitude of the turbulence, where in its cycle it is, and the height of the clouds.
    turbulence: [f32; 4],
    /// What colour and opacity are multiplied with.
    tint: [f32; 4],
    /// The light, whether the corners give opacity, the texture coordinates and the alpha test,
    /// as numbered in `painted.wgsl`.
    modes: [u32; 4],
    /// See [`deform_rows`].
    deforms: [[f32; 4]; 3 * MOST_DEFORMS],
}

fn modes(stage: &Stage<usize>) -> [u32; 4] {
    let light = match stage.light {
        Light::None => 0,
        Light::Surface => 1,
        Light::Corners => 2,
    };
    let coordinates = match stage.coordinates {
        Coordinates::Texture => 0,
        Coordinates::Lightmap => 1,
        Coordinates::Environment => 2,
        Coordinates::Clouds => 3,
    };
    let alpha_test = match stage.alpha_test {
        None => 0,
        Some(AlphaTest::AboveZero) => 1,
        Some(AlphaTest::BelowHalf) => 2,
        Some(AlphaTest::AtLeastHalf) => 3,
    };
    [
        light,
        u32::from(stage.corner_opacity),
        coordinates,
        alpha_test,
    ]
}

impl Motion {
    /// The same motion at another moment.
    fn at(self, moment: &Moment) -> Self {
        let rows = |Affine(rows): Affine| {
            rows.map(|[s, t, added]| [s as f32, t as f32, added as f32, 0.0])
        };
        let [amplitude, turn] = moment.turbulence.map(|value| value as f32);
        let [red, green, blue] = moment.color.map(|value| value as f32);
        Self {
            before: rows(moment.before),
            after: rows(moment.after),
            turbulence: [amplitude, turn, self.turbulence[2], 0.0],
            tint: [red, green, blue, moment.opacity as f32],
            ..self
        }
    }
}

fn factor(factor: Factor) -> wgpu::BlendFactor {
    match factor {
        Factor::Zero => wgpu::BlendFactor::Zero,
        Factor::One => wgpu::BlendFactor::One,
        Factor::SourceColor => wgpu::BlendFactor::Src,
        Factor::OneMinusSourceColor => wgpu::BlendFactor::OneMinusSrc,
        Factor::SourceAlpha => wgpu::BlendFactor::SrcAlpha,
        Factor::OneMinusSourceAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
        Factor::DestinationColor => wgpu::BlendFactor::Dst,
        Factor::OneMinusDestinationColor => wgpu::BlendFactor::OneMinusDst,
        Factor::DestinationAlpha => wgpu::BlendFactor::DstAlpha,
        Factor::OneMinusDestinationAlpha => wgpu::BlendFactor::OneMinusDstAlpha,
        Factor::SourceAlphaSaturated => wgpu::BlendFactor::SrcAlphaSaturated,
    }
}

/// What decides the pipeline a stage is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Setup {
    blend: Option<Blend>,
    depth_write: bool,
    depth_equal: bool,
    cull: Cull,
    pulled_forward: bool,
}

impl Setup {
    fn kind(self) -> PipelineKind {
        let (source, destination) = self.blend.map_or((Factor::One, Factor::Zero), |blend| {
            (blend.source, blend.destination)
        });
        PipelineKind {
            fragment: "stage",
            cull: match self.cull {
                Cull::Back => Some(wgpu::Face::Back),
                Cull::Front => Some(wgpu::Face::Front),
                Cull::None => None,
            },
            writes_depth: self.depth_write,
            compare: if self.depth_equal {
                wgpu::CompareFunction::Equal
            } else {
                wgpu::CompareFunction::GreaterEqual
            },
            mix: Mix::Factors(factor(source), factor(destination)),
            pulled_forward: self.pulled_forward,
        }
    }
}

/// Where the pictures of a drawn stage are bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binding {
    /// In place of the material, after the lightmaps.
    Stage,
    /// In place of the lightmaps, for the box of the sky.
    SkyBox,
}

/// A stage on the graphics card.
struct Drawn {
    pipeline: usize,
    binding: Binding,
    /// One binding for each of its pictures, at least one.
    frames: Vec<wgpu::BindGroup>,
    /// `None` for one that never moves.
    motion: Option<wgpu::Buffer>,
    animation: Animation,
    /// What stays the same at every moment.
    still: Motion,
}

impl Drawn {
    /// Moves the stage to how it looks after `seconds` and tells the number of its picture.
    fn show(&self, queue: &wgpu::Queue, seconds: f64) -> usize {
        let Some(buffer) = self.motion.as_ref().filter(|_| !self.animation.is_still()) else {
            return 0;
        };
        let moment = self.animation.at(seconds, self.frames.len());
        let motion = self.still.at(&moment);
        queue.write_buffer(buffer, 0, bytemuck::bytes_of(&motion));
        moment.frame
    }
}

/// A material on the graphics card.
struct Material {
    stages: Vec<Drawn>,
    solid: bool,
    sort: u8,
}

/// Makes the materials and the pipelines they need.
struct Workshop<'a> {
    uploader: Uploader<'a>,
    camera: &'a wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    sky_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    tiled: wgpu::Sampler,
    clamped: wgpu::Sampler,
    white: wgpu::Texture,
    setups: BTreeMap<Setup, usize>,
    sky_pipeline: Option<usize>,
    pipelines: Vec<wgpu::RenderPipeline>,
}

impl Workshop<'_> {
    fn add(&mut self, pipeline: wgpu::RenderPipeline) -> usize {
        self.pipelines.push(pipeline);
        self.pipelines.len() - 1
    }

    fn pipeline(&mut self, setup: Setup) -> usize {
        if let Some(&number) = self.setups.get(&setup) {
            return number;
        }
        let device = self.uploader.device;
        let layout = &self.pipeline_layout;
        let pipeline = renderer::pipeline(device, layout, &self.shader, &buffers(), setup.kind());
        let number = self.add(pipeline);
        self.setups.insert(setup, number);
        number
    }

    /// The box of a sky, `None` if it has no pictures.
    fn sky_box(&mut self, sky: &Sky<usize>, frames: &[Frame]) -> Option<Drawn> {
        let sides = sky.sides.map(|side| frames.get(side?));
        if sides.iter().all(Option::is_none) {
            return None;
        }
        let (side, layers) = sky::layers(sides);
        let texture = self.uploader.layers(side, &layers);
        let array = wgpu::TextureViewDimension::D2Array;
        let binding = self
            .uploader
            .bind(&self.sky_layout, &texture, array, &self.clamped);
        let pipeline = match self.sky_pipeline {
            Some(number) => number,
            None => {
                let device = self.uploader.device;
                let pipeline = sky::pipeline(device, self.camera, &self.sky_layout, &buffers());
                let number = self.add(pipeline);
                self.sky_pipeline = Some(number);
                number
            }
        };
        Some(Drawn {
            pipeline,
            binding: Binding::SkyBox,
            frames: Vec::from([binding]),
            motion: None,
            animation: Animation::default(),
            still: Motion::zeroed(),
        })
    }

    fn stage(
        &mut self,
        stage: &Stage<usize>,
        setup: Setup,
        pictures: &[wgpu::Texture],
        (cloud_height, deforms): (f32, &[Deform]),
    ) -> Drawn {
        let still = Motion {
            turbulence: [0.0, 0.0, cloud_height, 0.0],
            modes: modes(stage),
            deforms: deform_rows(deforms),
            ..Motion::zeroed()
        };
        let first = still.at(&stage.animation.at(0.0, 1));
        let motion = self
            .uploader
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("motion"),
                contents: bytemuck::bytes_of(&first),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let sampler = if stage.clamped {
            &self.clamped
        } else {
            &self.tiled
        };
        let shown: Vec<&wgpu::Texture> = if stage.frames.is_empty() {
            Vec::from([&self.white])
        } else {
            stage
                .frames
                .iter()
                .filter_map(|&frame| pictures.get(frame))
                .collect()
        };
        let frames = shown
            .into_iter()
            .map(|picture| {
                self.uploader
                    .bind_moving(&self.material_layout, picture, sampler, &motion)
            })
            .collect();
        Drawn {
            pipeline: self.pipeline(setup),
            binding: Binding::Stage,
            frames,
            motion: Some(motion),
            animation: stage.animation.clone(),
            still,
        }
    }

    fn material(
        &mut self,
        look: &Look<usize>,
        pictures: &[wgpu::Texture],
        frames: &[Frame],
    ) -> Material {
        let sky_box = look.sky.as_ref().and_then(|sky| self.sky_box(sky, frames));
        let cloud_height = look.sky.as_ref().map_or(0.0, |sky| sky.cloud_height);
        let layers: Vec<Drawn> = look
            .stages
            .iter()
            .map(|stage| {
                let setup = Setup {
                    blend: stage.blend,
                    depth_write: stage.depth_write,
                    depth_equal: stage.depth_equal,
                    // The game turns the squares to the eye, whatever side they showed before.
                    cull: if look.deforms.iter().any(turns) {
                        Cull::None
                    } else {
                        look.cull
                    },
                    pulled_forward: look.pulled_forward,
                };
                self.stage(stage, setup, pictures, (cloud_height, &look.deforms))
            })
            .collect();
        let stages = sky_box.into_iter().chain(layers).collect();
        Material {
            stages,
            solid: look.is_solid(),
            sort: look.sort,
        }
    }

    /// The material as the map draws it, also for liquids and materials without pictures.
    fn texture(&mut self, texture: Option<&Texture>, liquid: bool) -> Material {
        let Some(texture) = texture else {
            let plain = [self.uploader.material([1, 1], &PLAIN)];
            let look = if liquid {
                Look::liquid(0)
            } else {
                Look::implicit(0)
            };
            return self.material(&look, &plain, &[]);
        };
        let pictures: Vec<wgpu::Texture> = texture
            .pictures
            .iter()
            .map(|frame| {
                self.uploader
                    .material([frame.width, frame.height], &frame.pixels)
            })
            .collect();
        match texture.shown {
            Some(shown) if liquid && texture.look.implicit => {
                self.material(&Look::liquid(shown), &pictures, &texture.pictures)
            }
            _ => self.material(&texture.look, &pictures, &texture.pictures),
        }
    }
}

/// Tells the corners of the squares of materials that turn to the eye about their squares.
fn turn_squares(surfaces: &mut [Surface], geometry: &Geometry, textures: &[Option<Texture>]) {
    let batches = geometry.models.iter().flat_map(|model| {
        let solid = model
            .solid_batches
            .iter()
            .map(|batch| (batch, &model.solid));
        let liquid = model
            .liquid_batches
            .iter()
            .map(|batch| (batch, &model.liquid));
        solid.chain(liquid)
    });
    for (batch, triangles) in batches {
        let Some(texture) = textures.get(batch.material).and_then(Option::as_ref) else {
            continue;
        };
        let Some(&deform) = texture.look.deforms.iter().find(|deform| turns(deform)) else {
            continue;
        };
        let triangles = triangles.get(batch.indices.clone()).unwrap_or_default();
        for (number, pivot) in map::pivots(&geometry.vertices, triangles, deform) {
            if let Some(surface) = surfaces.get_mut(number as usize) {
                surface.turning(pivot);
            }
        }
    }
}

struct Draw {
    material: usize,
    indices: Range<u32>,
}

/// The triangles of the map with their pictures on the graphics card.
pub(super) struct Painted {
    pipelines: Vec<wgpu::RenderPipeline>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    lightmaps: wgpu::BindGroup,
    materials: Vec<Option<Material>>,
    /// What each model of the map draws, in the order of the sorts of the materials.
    models: Vec<Vec<Draw>>,
}

impl Painted {
    /// `None` if no material of the map has a picture.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &wgpu::BindGroupLayout,
        geometry: &Geometry,
        textures: &[Option<Texture>],
    ) -> Option<Self> {
        if textures.iter().all(Option::is_none) || geometry.vertices.is_empty() {
            return None;
        }
        let uploader = Uploader { device, queue };
        let array = wgpu::TextureViewDimension::D2Array;
        let light_layout = upload::picture_layout(device, array);
        let material_layout = upload::moving_picture_layout(device);
        let smooth = upload::sampler(device, wgpu::AddressMode::ClampToEdge, 1);
        let (light_texture, layers) = uploader.lightmaps(&geometry.lightmaps);
        let lightmaps = uploader.bind(&light_layout, &light_texture, array, &smooth);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("painted"),
            bind_group_layouts: &[Some(camera), Some(&light_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let mut workshop = Workshop {
            white: uploader.material([1, 1], &WHITE),
            uploader,
            camera,
            material_layout,
            sky_layout: upload::picture_layout(device, array),
            sky_pipeline: None,
            pipeline_layout,
            shader: device.create_shader_module(wgpu::include_wgsl!("painted.wgsl")),
            tiled: upload::sampler(device, wgpu::AddressMode::Repeat, 8),
            clamped: upload::sampler(device, wgpu::AddressMode::ClampToEdge, 8),
            setups: BTreeMap::new(),
            pipelines: Vec::new(),
        };
        let mut materials: Vec<Option<Material>> =
            geometry.materials.iter().map(|_| None).collect();
        let mut indices: Vec<u32> = Vec::new();
        let models: Vec<Vec<Draw>> = geometry
            .models
            .iter()
            .map(|model| {
                let mut draws = Vec::new();
                let mut add = |batches: &[Batch], corners: &[u32], liquid: bool| {
                    for batch in batches {
                        let (Some(slot), Some(corners)) = (
                            materials.get_mut(batch.material),
                            corners.get(batch.indices.clone()),
                        ) else {
                            continue;
                        };
                        let texture = textures.get(batch.material).and_then(Option::as_ref);
                        slot.get_or_insert_with(|| workshop.texture(texture, liquid));
                        let start = indices.len() as u32;
                        indices.extend_from_slice(corners);
                        draws.push(Draw {
                            material: batch.material,
                            indices: start..indices.len() as u32,
                        });
                    }
                };
                add(&model.solid_batches, &model.solid, false);
                add(&model.liquid_batches, &model.liquid, true);
                add(&model.sky_batches, &model.sky, false);
                draws
            })
            .collect();
        if indices.is_empty() {
            return None;
        }
        let models = models
            .into_iter()
            .map(|mut draws| {
                let sort = |draw: &Draw| {
                    let material = materials.get(draw.material).and_then(Option::as_ref);
                    (material.map_or(0, |material| material.sort), draw.material)
                };
                draws.sort_by_key(sort);
                draws
            })
            .collect();
        let mut surfaces: Vec<Surface> = geometry
            .vertices
            .iter()
            .map(|vertex| Surface::new(vertex, layers))
            .collect();
        turn_squares(&mut surfaces, geometry, textures);
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("map"),
                contents,
                usage,
            })
        };
        Some(Self {
            pipelines: workshop.pipelines,
            vertices: buffer(bytemuck::cast_slice(&surfaces), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            lightmaps,
            materials,
            models,
        })
    }

    /// Where the world and the moving parts of a scene are and how its materials look, for
    /// [`Painted::draw`].
    pub(super) fn places(&self, uploader: &Uploader<'_>, scene: &Scene) -> Places {
        let seconds = scene.at.as_secs_f64();
        let frames = self
            .materials
            .iter()
            .map(|material| {
                material
                    .iter()
                    .flat_map(|material| &material.stages)
                    .map(|stage| stage.show(uploader.queue, seconds))
                    .collect()
            })
            .collect();
        let (models, offsets): (Vec<usize>, Vec<[f32; 3]>) = iter::once((0, [0.0; 3]))
            .chain(
                scene
                    .movers
                    .iter()
                    .filter(|mover| mover.model > 0)
                    .map(|mover| (mover.model as usize, mover.offset)),
            )
            .unzip();
        let offsets = uploader
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("places"),
                contents: bytemuck::cast_slice(&offsets),
                usage: wgpu::BufferUsages::VERTEX,
            });
        Places {
            models,
            offsets,
            frames,
        }
    }

    /// Draws either what hides what is behind it, or what is seen through, which comes last.
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, places: &Places, layer: Layer) {
        let solid = layer == Layer::Solid;
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, places.offsets.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_bind_group(1, &self.lightmaps, &[]);
        let mut current = None;
        for (instance, &model) in (0..).zip(&places.models) {
            for draw in self.models.get(model).into_iter().flatten() {
                let Some(Some(material)) = self.materials.get(draw.material) else {
                    continue;
                };
                if material.solid != solid {
                    continue;
                }
                let shown = places.frames.get(draw.material);
                for (number, stage) in material.stages.iter().enumerate() {
                    let frame = shown.and_then(|shown| shown.get(number)).copied();
                    let (Some(pipeline), Some(frame)) = (
                        self.pipelines.get(stage.pipeline),
                        stage.frames.get(frame.unwrap_or_default()),
                    ) else {
                        continue;
                    };
                    if current != Some(stage.pipeline) {
                        pass.set_pipeline(pipeline);
                        current = Some(stage.pipeline);
                    }
                    match stage.binding {
                        Binding::Stage => pass.set_bind_group(2, frame, &[]),
                        Binding::SkyBox => pass.set_bind_group(1, frame, &[]),
                    }
                    pass.draw_indexed(draw.indices.clone(), 0, instance..instance + 1);
                    if stage.binding == Binding::SkyBox {
                        pass.set_bind_group(1, &self.lightmaps, &[]);
                    }
                }
            }
        }
    }
}

/// The models to draw and where each of them is, and the picture each stage of each material
/// shows.
pub(super) struct Places {
    models: Vec<usize>,
    offsets: wgpu::Buffer,
    frames: Vec<Vec<usize>>,
}
