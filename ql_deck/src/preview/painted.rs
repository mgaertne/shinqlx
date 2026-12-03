//! The map with the pictures of its materials and with its light.

use alloc::vec::Vec;
use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use eframe::wgpu::{self, util::DeviceExt};
use ql_sqx::scene::Mover;

use super::{
    renderer::{self, Layer, PipelineKind},
    upload::{self, Uploader},
};
use crate::map::{Batch, Geometry, Paint, Texture, Vertex};

/// What a surface without a picture shows.
const PLAIN: [u8; 4] = [128, 128, 128, 255];

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Surface {
    position: [f32; 3],
    uv: [f32; 2],
    light_uv: [f32; 2],
    lightmap: i32,
    color: [u8; 4],
}

impl Surface {
    fn new(vertex: &Vertex, layers: u32) -> Self {
        let lightmap = vertex
            .lightmap
            .filter(|&lightmap| lightmap < layers)
            .and_then(|lightmap| i32::try_from(lightmap).ok());
        Self {
            position: vertex.position,
            uv: vertex.uv,
            light_uv: vertex.light_uv,
            lightmap: lightmap.unwrap_or(-1),
            color: vertex.color,
        }
    }
}

/// How the surfaces of a draw are painted, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Opaque,
    CutOut,
    Blended,
    Additive,
    Liquid,
}

impl Style {
    const SOLID: [Self; 2] = [Self::Opaque, Self::CutOut];
    const TRANSLUCENT: [Self; 3] = [Self::Blended, Self::Additive, Self::Liquid];

    fn of(paint: Paint) -> Self {
        match paint {
            Paint::Opaque => Self::Opaque,
            Paint::Cutout => Self::CutOut,
            Paint::Blended => Self::Blended,
            Paint::Additive => Self::Additive,
        }
    }

    fn pipeline_kind(self) -> PipelineKind {
        let seen_through = PipelineKind {
            writes_depth: false,
            ..PipelineKind::OPAQUE
        };
        match self {
            // Only the front sides, so that one can look into the map from outside.
            Self::Opaque => PipelineKind {
                fragment: "opaque",
                cull: Some(wgpu::Face::Back),
                ..PipelineKind::OPAQUE
            },
            Self::CutOut => PipelineKind {
                fragment: "cut_out",
                ..PipelineKind::OPAQUE
            },
            Self::Blended => PipelineKind {
                fragment: "blended",
                ..seen_through
            },
            Self::Additive => PipelineKind {
                fragment: "glow",
                adds: true,
                ..seen_through
            },
            Self::Liquid => PipelineKind {
                fragment: "liquid",
                ..seen_through
            },
        }
    }
}

struct Draw {
    style: Style,
    material: usize,
    indices: Range<u32>,
}

/// The triangles of the map with their pictures on the graphics card.
pub(super) struct Painted {
    pipelines: Vec<(Style, wgpu::RenderPipeline)>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    lightmaps: wgpu::BindGroup,
    materials: Vec<Option<wgpu::BindGroup>>,
    /// What each model of the map draws.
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
        let flat = wgpu::TextureViewDimension::D2;
        let light_layout = upload::picture_layout(device, array);
        let material_layout = upload::picture_layout(device, flat);
        let tiled = upload::sampler(device, wgpu::AddressMode::Repeat, 8);
        let clamped = upload::sampler(device, wgpu::AddressMode::ClampToEdge, 1);
        let (light_texture, layers) = uploader.lightmaps(&geometry.lightmaps);
        let lightmaps = uploader.bind(&light_layout, &light_texture, array, &clamped);

        let mut materials: Vec<Option<wgpu::BindGroup>> =
            geometry.materials.iter().map(|_| None).collect();
        let mut indices: Vec<u32> = Vec::new();
        let mut models = Vec::new();
        for model in &geometry.models {
            let mut draws = Vec::new();
            let mut add = |batches: &[Batch], corners: &[u32], liquid: bool| {
                for batch in batches {
                    let texture = textures.get(batch.material).and_then(Option::as_ref);
                    let (Some(slot), Some(corners)) = (
                        materials.get_mut(batch.material),
                        corners.get(batch.indices.clone()),
                    ) else {
                        continue;
                    };
                    slot.get_or_insert_with(|| {
                        let picture = texture.map_or_else(
                            || uploader.material([1, 1], &PLAIN),
                            |texture| {
                                uploader.material([texture.width, texture.height], &texture.pixels)
                            },
                        );
                        uploader.bind(&material_layout, &picture, flat, &tiled)
                    });
                    let style = if liquid {
                        Style::Liquid
                    } else {
                        texture.map_or(Style::Opaque, |texture| Style::of(texture.paint))
                    };
                    let start = indices.len() as u32;
                    indices.extend_from_slice(corners);
                    draws.push(Draw {
                        style,
                        material: batch.material,
                        indices: start..indices.len() as u32,
                    });
                }
            };
            add(&model.solid_batches, &model.solid, false);
            add(&model.liquid_batches, &model.liquid, true);
            models.push(draws);
        }
        if indices.is_empty() {
            return None;
        }
        let surfaces: Vec<Surface> = geometry
            .vertices
            .iter()
            .map(|vertex| Surface::new(vertex, layers))
            .collect();
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("map"),
                contents,
                usage,
            })
        };

        let shader = device.create_shader_module(wgpu::include_wgsl!("painted.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("painted"),
            bind_group_layouts: &[Some(camera), Some(&light_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let corner = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Sint32, 4 => Unorm8x4
        ];
        let offset = wgpu::vertex_attr_array![5 => Float32x3];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Surface>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &corner,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<[f32; 3]>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &offset,
            }),
        ];
        let pipelines = Style::SOLID
            .into_iter()
            .chain(Style::TRANSLUCENT)
            .map(|style| {
                let kind = style.pipeline_kind();
                (
                    style,
                    renderer::pipeline(device, &layout, &shader, &buffers, kind),
                )
            })
            .collect();
        Some(Self {
            pipelines,
            vertices: buffer(bytemuck::cast_slice(&surfaces), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            lightmaps,
            materials,
            models,
        })
    }

    /// Where the world and the moving parts of a scene are, for [`Painted::draw`].
    pub(super) fn places(&self, device: &wgpu::Device, movers: &[Mover]) -> Places {
        let (models, offsets): (Vec<usize>, Vec<[f32; 3]>) = core::iter::once((0, [0.0; 3]))
            .chain(
                movers
                    .iter()
                    .filter(|mover| mover.model > 0)
                    .map(|mover| (mover.model as usize, mover.offset)),
            )
            .unzip();
        let offsets = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("places"),
            contents: bytemuck::cast_slice(&offsets),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Places { models, offsets }
    }

    /// Draws either what hides what is behind it, or what is seen through, which comes last.
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, places: &Places, layer: Layer) {
        let styles: &[Style] = if layer == Layer::SeenThrough {
            &Style::TRANSLUCENT
        } else {
            &Style::SOLID
        };
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, places.offsets.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (style, pipeline) in &self.pipelines {
            if !styles.contains(style) {
                continue;
            }
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &self.lightmaps, &[]);
            for (instance, &model) in (0..).zip(&places.models) {
                let draws = self.models.get(model).into_iter().flatten();
                for draw in draws.filter(|draw| draw.style == *style) {
                    if let Some(Some(material)) = self.materials.get(draw.material) {
                        pass.set_bind_group(2, material, &[]);
                        pass.draw_indexed(draw.indices.clone(), 0, instance..instance + 1);
                    }
                }
            }
        }
    }
}

/// The models to draw and where each of them is.
pub(super) struct Places {
    models: Vec<usize>,
    offsets: wgpu::Buffer,
}
