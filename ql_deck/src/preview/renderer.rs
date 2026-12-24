//! Draws a map and a scene into a picture of its own, with the graphics card.

use alloc::vec::Vec;

use eframe::wgpu::util::DeviceExt;
use eframe::wgpu::{self};
use glam::{Mat4, Vec3};
use ql_sqx::scene::Scene;

use super::camera::View;
use super::mesh::{self, Corner, LIQUID, Shapes, WALL};
use super::painted::Painted;
use super::upload::Uploader;
use super::wardrobe::Wardrobe;
use crate::map::{Geometry, Texture};
use crate::model::Library;

/// The format egui shows pictures in.
pub(super) const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Depth runs from 1 at the eye to 0 infinitely far away, which keeps it exact from the next wall
/// to the far surroundings some maps build at a hundred thousand units.
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.04,
    g: 0.05,
    b: 0.07,
    a: 1.0,
};

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CameraData {
    projection: [[f32; 4]; 4],
    eye: [f32; 4],
    ahead: [f32; 4],
    left: [f32; 4],
    up: [f32; 4],
    /// The seconds of the scene, for what moves by itself.
    clock: [f32; 4],
}

/// Triangles on the graphics card.
struct Triangles {
    buffer: wgpu::Buffer,
    corners: u32,
}

/// The triangles of a map, which stay the same.
pub(super) struct World {
    walls: Option<Triangles>,
    liquids: Option<Triangles>,
    painted: Option<Painted>,
    wardrobe: Option<Wardrobe>,
}

/// The pictures that are drawn into, of one size.
pub(super) struct Canvas {
    pub(super) size: [u32; 2],
    pub(super) picture: wgpu::TextureView,
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub(super) struct Renderer {
    walls: wgpu::RenderPipeline,
    moving: wgpu::RenderPipeline,
    liquids: wgpu::RenderPipeline,
    through_walls: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    binding: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// How walls hide what is behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) glass_walls: bool,
    pub(super) players_through_walls: bool,
    pub(super) textures: bool,
    pub(super) models: bool,
}

impl Look {
    /// Whether the map is to be shown with its pictures, if it has any.
    pub(super) fn wants_textures(self) -> bool {
        self.textures && !self.glass_walls
    }
}

/// What one picture shows.
pub(super) struct Picture<'a> {
    pub(super) view: View,
    pub(super) world: &'a World,
    pub(super) shapes: &'a Shapes,
    pub(super) look: Look,
    /// The moment of the recording, for the moving parts of the map and its moving pictures.
    pub(super) scene: &'a Scene,
}

/// What a pass draws: first what hides what is behind it, then what is seen through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    Solid,
    SeenThrough,
}

/// How the colour of a surface meets what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mix {
    /// Covers it as far as the surface is opaque.
    Over,
    /// Adds its light to it.
    Add,
    /// The colour times the first factor plus what is there times the second.
    Factors(wgpu::BlendFactor, wgpu::BlendFactor),
}

impl Mix {
    fn color(self) -> wgpu::BlendComponent {
        let with = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        match self {
            Self::Over => wgpu::BlendState::ALPHA_BLENDING.color,
            Self::Add => with(wgpu::BlendFactor::One, wgpu::BlendFactor::One),
            Self::Factors(source, destination) => with(source, destination),
        }
    }
}

/// How far the game pulls marks on walls towards the eye (`polygonOffset`), so that they do not
/// flicker with the wall.
const PULLED_FORWARD: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 2,
    slope_scale: 1.0,
    clamp: 0.0,
};

#[derive(Clone, Copy)]
pub(super) struct PipelineKind {
    pub(super) fragment: &'static str,
    pub(super) cull: Option<wgpu::Face>,
    pub(super) writes_depth: bool,
    pub(super) compare: wgpu::CompareFunction,
    pub(super) mix: Mix,
    /// Drawn a little in front of where it is, see [`PULLED_FORWARD`].
    pub(super) pulled_forward: bool,
}

impl PipelineKind {
    pub(super) const OPAQUE: Self = Self {
        fragment: "shaded",
        cull: None,
        writes_depth: true,
        compare: wgpu::CompareFunction::GreaterEqual,
        mix: Mix::Over,
        pulled_forward: false,
    };
}

const OPAQUE: PipelineKind = PipelineKind::OPAQUE;

pub(super) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    kind: PipelineKind,
) -> wgpu::RenderPipeline {
    let color = kind.mix.color();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(kind.fragment),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            // Maps name the corners of their front sides clockwise.
            front_face: wgpu::FrontFace::Cw,
            cull_mode: kind.cull,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(kind.writes_depth),
            depth_compare: Some(kind.compare),
            stencil: wgpu::StencilState::default(),
            bias: if kind.pulled_forward {
                PULLED_FORWARD
            } else {
                wgpu::DepthBiasState::default()
            },
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..wgpu::MultisampleState::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(kind.fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR,
                blend: Some(wgpu::BlendState {
                    color,
                    // The picture itself stays opaque.
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn triangles(device: &wgpu::Device, corners: &[Corner]) -> Option<Triangles> {
    let count = u32::try_from(corners.len())
        .ok()
        .filter(|&count| count > 0)?;
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("triangles"),
        contents: bytemuck::cast_slice(corners),
        usage: wgpu::BufferUsages::VERTEX,
    });
    Some(Triangles {
        buffer,
        corners: count,
    })
}

fn draw_all<const N: usize>(
    pass: &mut wgpu::RenderPass<'_>,
    parts: [(&wgpu::RenderPipeline, Option<&Triangles>); N],
) {
    for (pipeline, triangles) in parts {
        if let Some(triangles) = triangles {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, triangles.buffer.slice(..));
            pass.draw(0..triangles.corners, 0..1);
        }
    }
}

impl World {
    pub(super) fn is_painted(&self) -> bool {
        self.painted.is_some()
    }

    pub(super) fn new(
        renderer: &Renderer,
        geometry: &Geometry,
        textures: &[Option<Texture>],
        models: Option<&Library>,
    ) -> Self {
        let wardrobe = models.map(|library| {
            Wardrobe::new(&renderer.device, &renderer.queue, &renderer.layout, library)
        });
        let of = |indices: &[u32], color| {
            let corners: Vec<Corner> =
                mesh::surfaces(geometry, indices, Vec3::ZERO, color).collect();
            triangles(&renderer.device, &corners)
        };
        let world = geometry.models.first();
        Self {
            wardrobe,
            walls: world.and_then(|world| of(&world.solid, WALL)),
            liquids: world.and_then(|world| of(&world.liquid, LIQUID)),
            painted: Painted::new(
                &renderer.device,
                &renderer.queue,
                &renderer.layout,
                geometry,
                textures,
            ),
        }
    }
}

impl Canvas {
    pub(super) fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let [width, height] = size.map(|side| side.clamp(1, 8192));
        let texture = |format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("preview"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        Self {
            size,
            picture: texture(
                COLOR,
                1,
                drawn | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            ),
            samples: texture(COLOR, SAMPLES, drawn),
            depth: texture(DEPTH, SAMPLES, drawn),
        }
    }

    fn aspect(&self) -> f32 {
        self.size[0].max(1) as f32 / self.size[1].max(1) as f32
    }
}

impl Renderer {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<CameraData>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let pipelines = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("preview"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Corner>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let pipeline = |kind| pipeline(device, &pipelines, &shader, &buffers, kind);
        Self {
            // Only the front sides, so that one can look into the map from outside.
            walls: pipeline(PipelineKind {
                cull: Some(wgpu::Face::Back),
                ..OPAQUE
            }),
            moving: pipeline(OPAQUE),
            liquids: pipeline(PipelineKind {
                writes_depth: false,
                ..OPAQUE
            }),
            through_walls: pipeline(PipelineKind {
                fragment: "through_walls",
                writes_depth: false,
                compare: wgpu::CompareFunction::Less,
                ..OPAQUE
            }),
            glass: pipeline(PipelineKind {
                fragment: "glass",
                cull: Some(wgpu::Face::Back),
                writes_depth: false,
                ..OPAQUE
            }),
            camera,
            binding,
            layout,
            device: device.clone(),
            queue: queue.clone(),
        }
    }

    pub(super) fn draw(&self, canvas: &Canvas, picture: &Picture<'_>) {
        let &Picture {
            view,
            world,
            shapes,
            look,
            scene,
        } = picture;
        let uploader = Uploader {
            device: &self.device,
            queue: &self.queue,
        };
        let projection: Mat4 = view.projection(canvas.aspect());
        let [ahead, left, up] = view.axes().map(|axis| axis.extend(0.0).into());
        let camera = CameraData {
            projection: projection.to_cols_array_2d(),
            eye: view.eye.extend(1.0).into(),
            ahead,
            left,
            up,
            clock: [scene.at.as_secs_f32(), 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));
        let moving = triangles(&self.device, &shapes.solid);
        let hidden = (look.players_through_walls && !look.glass_walls)
            .then(|| triangles(&self.device, &shapes.hidden_players))
            .flatten();
        let painted = world
            .painted
            .as_ref()
            .filter(|_| look.wants_textures())
            .map(|painted| (painted, painted.places(&uploader, scene)));
        let walls = world.walls.as_ref();
        let (solid_walls, glass_walls) = if look.glass_walls {
            (None, walls)
        } else if painted.is_some() {
            (None, None)
        } else {
            (walls, None)
        };
        let liquids = world.liquids.as_ref().filter(|_| painted.is_none());
        let figures = world
            .wardrobe
            .as_ref()
            .map(|wardrobe| (wardrobe, wardrobe.dressed(&self.device, &shapes.figures)));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("preview"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &canvas.samples,
                    depth_slice: None,
                    resolve_target: Some(&canvas.picture),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(BACKGROUND),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &canvas.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.binding, &[]);
            if let Some((painted, places)) = &painted {
                painted.draw(&mut pass, places, Layer::Solid);
            }
            draw_all(
                &mut pass,
                [
                    (&self.walls, solid_walls),
                    // Against the walls alone, so players do not shine through each other.
                    (&self.through_walls, hidden.as_ref()),
                    (&self.moving, moving.as_ref()),
                ],
            );
            if let Some((wardrobe, figures)) = &figures {
                wardrobe.draw(&mut pass, figures, Layer::Solid);
            }
            draw_all(
                &mut pass,
                [(&self.glass, glass_walls), (&self.liquids, liquids)],
            );
            if let Some((painted, places)) = &painted {
                painted.draw(&mut pass, places, Layer::SeenThrough);
            }
            if let Some((wardrobe, figures)) = &figures {
                wardrobe.draw(&mut pass, figures, Layer::SeenThrough);
            }
        }
        self.queue.submit([encoder.finish()]);
    }
}
