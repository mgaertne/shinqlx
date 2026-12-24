//! The pictures of the models on the graphics card, and the drawing of what wears them.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use bytemuck::{Pod, Zeroable};
use eframe::wgpu::util::DeviceExt;
use eframe::wgpu::{self};

use super::renderer::{self, Layer, Mix, PipelineKind};
use super::upload::{self, Uploader};
use crate::map::Paint;
use crate::model::Library;

/// What a surface without a picture shows.
const PLAIN: [u8; 4] = [160, 160, 160, 255];

/// A corner of a model.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct Textured {
    pub(super) position: [f32; 3],
    pub(super) normal: [f32; 3],
    pub(super) uv: [f32; 2],
}

/// What a surface is painted with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Picture {
    /// No picture of its own.
    Plain,
    /// The picture with this number in the library.
    Numbered(usize),
}

impl Picture {
    fn number(self) -> Option<usize> {
        match self {
            Self::Plain => None,
            Self::Numbered(number) => Some(number),
        }
    }
}

/// The triangles of a scene that show pictures, three corners for each.
#[derive(Debug, Default)]
pub(super) struct Figures {
    /// What is shaded and takes the paint of its picture.
    pub(super) models: BTreeMap<Picture, Vec<Textured>>,
    /// What adds its light to what is behind.
    pub(super) glows: BTreeMap<Picture, Vec<Textured>>,
}

/// How a picture covers what is behind, in the order of drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Opaque,
    CutOut,
    Blended,
    Glow,
}

impl Style {
    const ALL: [Self; 4] = [Self::Opaque, Self::CutOut, Self::Blended, Self::Glow];

    fn of(paint: Paint) -> Self {
        match paint {
            Paint::Opaque => Self::Opaque,
            Paint::Cutout => Self::CutOut,
            // Models hardly darken what is behind them.
            Paint::Blended | Paint::Filter | Paint::InvertedFilter => Self::Blended,
            Paint::Additive => Self::Glow,
        }
    }

    fn is_seen_through(self) -> bool {
        matches!(self, Self::Blended | Self::Glow)
    }

    fn pipeline_kind(self) -> PipelineKind {
        let seen_through = PipelineKind {
            writes_depth: false,
            ..PipelineKind::OPAQUE
        };
        match self {
            Self::Opaque => PipelineKind {
                fragment: "opaque",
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
            Self::Glow => PipelineKind {
                fragment: "glow",
                mix: Mix::Add,
                ..seen_through
            },
        }
    }
}

struct Piece {
    style: Style,
    picture: Picture,
    buffer: wgpu::Buffer,
    corners: u32,
}

/// The figures of one picture on the graphics card.
pub(super) struct Dressed(Vec<Piece>);

/// Draws models with their pictures.
pub(super) struct Wardrobe {
    pipelines: Vec<(Style, wgpu::RenderPipeline)>,
    pictures: Vec<(Style, wgpu::BindGroup)>,
    plain: wgpu::BindGroup,
}

impl Wardrobe {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &wgpu::BindGroupLayout,
        library: &Library,
    ) -> Self {
        let uploader = Uploader { device, queue };
        let flat = wgpu::TextureViewDimension::D2;
        let layout = upload::picture_layout(device, flat);
        let tiled = upload::sampler(device, wgpu::AddressMode::Repeat, 8);
        let bound = |size, pixels: &[u8]| {
            uploader.bind(&layout, &uploader.material(size, pixels), flat, &tiled)
        };
        let pictures = library
            .textures()
            .iter()
            .map(|texture| {
                let picture = texture.picture().map_or_else(
                    || bound([1, 1], &PLAIN),
                    |picture| bound([picture.width, picture.height], &picture.pixels),
                );
                (Style::of(texture.paint), picture)
            })
            .collect();
        let plain = bound([1, 1], &PLAIN);

        let shader = device.create_shader_module(wgpu::include_wgsl!("wardrobe.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wardrobe"),
            bind_group_layouts: &[Some(camera), Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Textured>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let pipelines = Style::ALL
            .into_iter()
            .map(|style| {
                let kind = style.pipeline_kind();
                let made = renderer::pipeline(device, &pipeline_layout, &shader, &buffers, kind);
                (style, made)
            })
            .collect();
        Self {
            pipelines,
            pictures,
            plain,
        }
    }

    pub(super) fn dressed(&self, device: &wgpu::Device, figures: &Figures) -> Dressed {
        let style = |picture: Picture| {
            picture
                .number()
                .and_then(|number| self.pictures.get(number))
                .map_or(Style::Opaque, |&(style, _)| style)
        };
        let models = figures
            .models
            .iter()
            .map(|(&picture, corners)| (style(picture), picture, corners));
        let glows = figures
            .glows
            .iter()
            .map(|(&picture, corners)| (Style::Glow, picture, corners));
        let pieces = models
            .chain(glows)
            .filter_map(|(style, picture, corners)| {
                let count = u32::try_from(corners.len())
                    .ok()
                    .filter(|&count| count > 0)?;
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("figures"),
                    contents: bytemuck::cast_slice(corners),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                Some(Piece {
                    style,
                    picture,
                    buffer,
                    corners: count,
                })
            })
            .collect();
        Dressed(pieces)
    }

    /// Draws either what hides what is behind it, or what is seen through, which comes last.
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, dressed: &Dressed, layer: Layer) {
        let styles = self
            .pipelines
            .iter()
            .filter(|(style, _)| style.is_seen_through() == (layer == Layer::SeenThrough));
        for (style, pipeline) in styles {
            pass.set_pipeline(pipeline);
            for piece in dressed.0.iter().filter(|piece| piece.style == *style) {
                let picture = piece
                    .picture
                    .number()
                    .and_then(|number| self.pictures.get(number))
                    .map_or(&self.plain, |(_, binding)| binding);
                pass.set_bind_group(1, picture, &[]);
                pass.set_vertex_buffer(0, piece.buffer.slice(..));
                pass.draw(0..piece.corners, 0..1);
            }
        }
    }
}
