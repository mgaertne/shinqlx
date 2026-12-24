//! The picture of a preview inside the window.

use eframe::egui_wgpu::RenderState;
use eframe::{egui, wgpu};
use ql_sqx::scene::Scene;

use super::camera::View;
use super::mesh::Shapes;
use super::renderer::{Canvas, Look, Picture, Renderer, World};
use crate::map::{Geometry, Texture};
use crate::model::Library;

struct Shown {
    canvas: Canvas,
    texture: egui::TextureId,
}

/// Draws with the graphics card of the window.
pub(super) struct Screen {
    state: RenderState,
    renderer: Renderer,
    world: World,
    shown: Option<Shown>,
}

impl Screen {
    pub(super) fn new(
        state: RenderState,
        geometry: &Geometry,
        textures: &[Option<Texture>],
        models: Option<&Library>,
    ) -> Self {
        let renderer = Renderer::new(&state.device, &state.queue);
        Self {
            world: World::new(&renderer, geometry, textures, models),
            renderer,
            state,
            shown: None,
        }
    }

    /// Whether the picture shows the map with textures.
    pub(super) fn shows_textures(&self, look: Look) -> bool {
        look.wants_textures() && self.world.is_painted()
    }

    /// Draws a picture of `size` pixels and returns the texture that holds it.
    pub(super) fn draw(
        &mut self,
        size: [u32; 2],
        view: View,
        (shapes, scene): (&Shapes, &Scene),
        look: Look,
    ) -> egui::TextureId {
        let shown = match self.shown.take() {
            Some(shown) if shown.canvas.size == size => shown,
            old => {
                let canvas = Canvas::new(&self.state.device, size);
                let mut egui_renderer = self.state.renderer.write();
                let filter = wgpu::FilterMode::Linear;
                let texture = match old {
                    Some(old) => {
                        egui_renderer.update_egui_texture_from_wgpu_texture(
                            &self.state.device,
                            &canvas.picture,
                            filter,
                            old.texture,
                        );
                        old.texture
                    }
                    None => egui_renderer.register_native_texture(
                        &self.state.device,
                        &canvas.picture,
                        filter,
                    ),
                };
                Shown { canvas, texture }
            }
        };
        let picture = Picture {
            view,
            world: &self.world,
            shapes,
            look,
            scene,
        };
        self.renderer.draw(&shown.canvas, &picture);
        let texture = shown.texture;
        self.shown = Some(shown);
        texture
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Some(shown) = &self.shown {
            self.state.renderer.write().free_texture(&shown.texture);
        }
    }
}
