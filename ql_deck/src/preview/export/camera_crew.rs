//! Draws the pictures of a video beside the window and reads them back.

use alloc::format;
use alloc::vec::Vec;
use std::sync::mpsc;

use eframe::egui_wgpu::RenderState;
use eframe::{egui, egui_wgpu, wgpu};

use super::ExportError;
use crate::preview::captions;
use crate::preview::load::Loaded;
use crate::preview::portrait::Portrait;
use crate::preview::renderer::{COLOR, Canvas, Picture, Renderer, World};
use crate::preview::talk::Talk;
use crate::preview::viewer::Viewer;

/// The height the names and numbers are laid out for.
const LAID_OUT: f32 = 720.0;

/// A texture that can be copied into memory.
struct Film {
    texture: wgpu::Texture,
    copy: wgpu::Buffer,
    size: [u32; 2],
}

impl Film {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("film"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let copy = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("film"),
            size: u64::from(padded_row(size[0])) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            texture,
            copy,
            size,
        }
    }

    /// Copies the texture after what `encoder` does and returns its pixels, row after row.
    fn develop(
        &self,
        state: &RenderState,
        mut encoder: wgpu::CommandEncoder,
        before: Vec<wgpu::CommandBuffer>,
    ) -> Result<Vec<u8>, ExportError> {
        let [width, height] = self.size;
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.copy,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row(width)),
                    rows_per_image: Some(height),
                },
            },
            extent(self.size),
        );
        state
            .queue
            .submit(before.into_iter().chain([encoder.finish()]));
        let failed = |error: &dyn core::fmt::Display| ExportError::Graphics(format!("{error}"));
        let (sender, mapped) = mpsc::channel();
        self.copy.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver waits below.
            drop(sender.send(result));
        });
        state
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| failed(&error))?;
        mapped
            .recv()
            .map_err(|error| failed(&error))?
            .map_err(|error| failed(&error))?;
        let pixels = {
            let view = self
                .copy
                .get_mapped_range(..)
                .map_err(|error| failed(&error))?;
            view.chunks_exact(padded_row(width) as usize)
                .flat_map(|row| &row[..width as usize * 4])
                .copied()
                .collect()
        };
        self.copy.unmap();
        Ok(pixels)
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// The bytes of a row in the copy, whose rows have to begin at multiples of 256.
fn padded_row(width: u32) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// The map, and what is needed to draw it with the names above the players.
pub(in crate::preview) struct CameraCrew {
    state: RenderState,
    renderer: Renderer,
    world: World,
    canvas: Canvas,
    film: Film,
    context: egui::Context,
    painter: egui_wgpu::Renderer,
    picture: egui::TextureId,
}

impl CameraCrew {
    pub(in crate::preview) fn new(state: RenderState, loaded: &Loaded, size: [u32; 2]) -> Self {
        let renderer = Renderer::new(&state.device, &state.queue);
        let world = World::new(
            &renderer,
            &loaded.geometry,
            &loaded.textures,
            loaded.models.as_ref(),
        );
        let canvas = Canvas::new(&state.device, size);
        let mut painter =
            egui_wgpu::Renderer::new(&state.device, COLOR, egui_wgpu::RendererOptions::default());
        let picture = painter.register_native_texture(
            &state.device,
            &canvas.picture,
            wgpu::FilterMode::Linear,
        );
        Self {
            film: Film::new(&state.device, size),
            context: egui::Context::default(),
            state,
            renderer,
            world,
            canvas,
            painter,
            picture,
        }
    }

    /// The pixels of what the viewer sees now.
    pub(in crate::preview) fn shoot(
        &mut self,
        loaded: &Loaded,
        viewer: &Viewer,
        captions: Option<Talk>,
    ) -> Result<Vec<u8>, ExportError> {
        let scene = loaded.replay.scene(viewer.playback.time);
        let portrait = Portrait {
            loaded,
            viewer,
            scene: &scene,
        };
        let textured = viewer.look.wants_textures() && self.world.is_painted();
        let shapes = portrait.shapes(textured);
        self.renderer.draw(
            &self.canvas,
            &Picture {
                view: viewer.view,
                world: &self.world,
                shapes: &shapes,
                look: viewer.look,
                scene: &scene,
            },
        );

        let size = self.film.size;
        let pixels_per_point = size[1] as f32 / LAID_OUT;
        let area = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size[0] as f32, size[1] as f32) / pixels_per_point,
        );
        let mut input = egui::RawInput {
            screen_rect: Some(area),
            ..egui::RawInput::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(pixels_per_point);
        let picture = self.picture;
        let output = self.context.run_ui(input, |ui| {
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(picture, area, whole, egui::Color32::WHITE);
            let taken = portrait.overlay(&painter, area);
            if let Some(talk) = captions {
                let said = (loaded.replay.messages(), talk);
                let at = (viewer.playback.time, viewer.watched());
                captions::draw(&painter, (area, taken), said, at);
            }
        });
        self.paint(output)
    }

    fn paint(&mut self, mut output: egui::FullOutput) -> Result<Vec<u8>, ExportError> {
        let RenderState { device, queue, .. } = &self.state;
        for (id, changes) in &output.textures_delta.set {
            for change in changes {
                self.painter.update_texture(device, queue, *id, change);
            }
        }
        let jobs = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: self.film.size,
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let before = self
            .painter
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let target = self
            .film
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("film"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        self.painter.render(&mut pass, &jobs, &screen);
        drop(pass);
        let pixels = self.film.develop(&self.state, encoder, before);
        for id in &output.textures_delta.free {
            self.painter.free_texture(id);
        }
        // egui insists that what was applied is taken out.
        output.textures_delta.clear();
        pixels
    }
}

#[cfg(test)]
mod camera_crew_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(1280, 5120)]
    #[case(1366, 5632)]
    fn rows_of_the_copy_are_aligned(#[case] width: u32, #[case] expected: u32) {
        assert_eq!(padded_row(width), expected);
    }
}
