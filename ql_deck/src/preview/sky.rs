//! The box of the far away surroundings of a map, seen through its sky surfaces.

use alloc::borrow::Cow;
use alloc::vec::Vec;

use eframe::wgpu;
use image::{RgbaImage, imageops};

use super::renderer::{self, Mix, PipelineKind};
use crate::map::Frame;

/// More than the sky boxes of the game have, which keeps a broken one from filling the card.
const LARGEST_SIDE: u32 = 2048;
/// What a side without a picture shows.
const NIGHT: [u8; 4] = [0, 0, 0, 255];

/// The six sides as layers of one size, with that size; a side without a picture is black.
pub(super) fn layers(sides: [Option<&Frame>; 6]) -> (u32, Vec<Vec<u8>>) {
    let side = sides
        .iter()
        .flatten()
        .map(|frame| frame.width.max(frame.height))
        .max()
        .unwrap_or(1)
        .clamp(1, LARGEST_SIDE);
    let pixels = side as usize * side as usize;
    let layers = sides
        .map(|frame| match frame {
            Some(frame) => fitted(frame, side).into_owned(),
            None => NIGHT.repeat(pixels),
        })
        .into();
    (side, layers)
}

fn fitted(frame: &Frame, side: u32) -> Cow<'_, [u8]> {
    if frame.width == side && frame.height == side {
        return Cow::Borrowed(&frame.pixels);
    }
    RgbaImage::from_raw(frame.width, frame.height, frame.pixels.clone()).map_or_else(
        || Cow::Owned(NIGHT.repeat(side as usize * side as usize)),
        |picture| {
            let resized = imageops::resize(&picture, side, side, imageops::FilterType::Triangle);
            Cow::Owned(resized.into_raw())
        },
    )
}

/// The pipeline that draws the box on the sky surfaces, with the vertex buffers of the map.
pub(super) fn pipeline(
    device: &wgpu::Device,
    camera: &wgpu::BindGroupLayout,
    sides: &wgpu::BindGroupLayout,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("sky.wgsl"));
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: &[Some(camera), Some(sides)],
        immediate_size: 0,
    });
    let kind = PipelineKind {
        fragment: "sky_box",
        cull: Some(wgpu::Face::Back),
        mix: Mix::Factors(wgpu::BlendFactor::One, wgpu::BlendFactor::Zero),
        ..PipelineKind::OPAQUE
    };
    renderer::pipeline(device, &layout, &shader, buffers, kind)
}

#[cfg(test)]
mod sky_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn frame(side: u32, value: u8) -> Frame {
        Frame {
            width: side,
            height: side,
            pixels: [value; 4].repeat(side as usize * side as usize),
        }
    }

    #[test]
    fn sides_get_one_size_and_missing_ones_are_black() {
        let small = frame(2, 50);
        let large = frame(4, 200);

        let (side, layers) = layers([Some(&small), Some(&large), None, None, None, None]);

        assert_eq!(side, 4);
        assert!(layers.iter().all(|layer| layer.len() == 4 * 4 * 4));
        assert_eq!(
            (layers[0][0], layers[1][0], layers[2][..4].to_vec()),
            (50, 200, NIGHT.to_vec())
        );
    }
}
