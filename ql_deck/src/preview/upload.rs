//! Puts pictures on the graphics card.

use alloc::borrow::Cow;
use alloc::vec::Vec;

use eframe::wgpu;

use crate::map::LIGHTMAP_SIDE;

/// The next smaller picture of a texture, each pixel the average of up to four.
fn halved(pixels: &[u8], [width, height]: [usize; 2]) -> (Vec<u8>, [usize; 2]) {
    let size = [(width / 2).max(1), (height / 2).max(1)];
    let smaller = (0..size[1])
        .flat_map(|row| (0..size[0]).map(move |column| (row, column)))
        .flat_map(|(row, column)| {
            let rows = [(row * 2).min(height - 1), (row * 2 + 1).min(height - 1)];
            let columns = [(column * 2).min(width - 1), (column * 2 + 1).min(width - 1)];
            core::array::from_fn::<u8, 4, _>(|channel| {
                let sum: u16 = rows
                    .iter()
                    .flat_map(|&row| columns.map(|column| (row * width + column) * 4 + channel))
                    .map(|at| u16::from(pixels.get(at).copied().unwrap_or_default()))
                    .sum();
                u8::try_from(sum / 4).unwrap_or(u8::MAX)
            })
        })
        .collect();
    (smaller, size)
}

fn extent(width: u32, height: u32, layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: layers,
    }
}

fn picture_entries(dimension: wgpu::TextureViewDimension) -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: dimension,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ]
}

/// What a shader sees of one picture and how it reads it.
pub(super) fn picture_layout(
    device: &wgpu::Device,
    dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("picture"),
        entries: &picture_entries(dimension),
    })
}

/// Like [`picture_layout`], with the numbers that move the picture as the third binding.
pub(super) fn moving_picture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let [picture, sampler] = picture_entries(wgpu::TextureViewDimension::D2);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("moving picture"),
        entries: &[
            picture,
            sampler,
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

pub(super) fn sampler(
    device: &wgpu::Device,
    address_mode: wgpu::AddressMode,
    anisotropy_clamp: u16,
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("picture"),
        address_mode_u: address_mode,
        address_mode_v: address_mode,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp,
        ..wgpu::SamplerDescriptor::default()
    })
}

/// Uploads the pictures and binds them for the shader.
pub(super) struct Uploader<'a> {
    pub(super) device: &'a wgpu::Device,
    pub(super) queue: &'a wgpu::Queue,
}

impl Uploader<'_> {
    fn texture(&self, size: wgpu::Extent3d, levels: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    fn write(
        &self,
        texture: &wgpu::Texture,
        (level, layer): (u32, u32),
        [width, height]: [u32; 2],
        pixels: &[u8],
    ) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            extent(width, height, 1),
        );
    }

    pub(super) fn bind(
        &self,
        layout: &wgpu::BindGroupLayout,
        texture: &wgpu::Texture,
        dimension: wgpu::TextureViewDimension,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        self.bind_with(layout, texture, dimension, sampler, None)
    }

    /// Binds for a [`moving_picture_layout`].
    pub(super) fn bind_moving(
        &self,
        layout: &wgpu::BindGroupLayout,
        texture: &wgpu::Texture,
        sampler: &wgpu::Sampler,
        motion: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let flat = wgpu::TextureViewDimension::D2;
        self.bind_with(layout, texture, flat, sampler, Some(motion))
    }

    fn bind_with(
        &self,
        layout: &wgpu::BindGroupLayout,
        texture: &wgpu::Texture,
        dimension: wgpu::TextureViewDimension,
        sampler: &wgpu::Sampler,
        motion: Option<&wgpu::Buffer>,
    ) -> wgpu::BindGroup {
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(dimension),
            ..wgpu::TextureViewDescriptor::default()
        });
        let entries: Vec<wgpu::BindGroupEntry<'_>> = [
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ]
        .into_iter()
        .chain(motion.map(|motion| wgpu::BindGroupEntry {
            binding: 2,
            resource: motion.as_entire_binding(),
        }))
        .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout,
            entries: &entries,
        })
    }

    /// A picture with all its smaller ones, so that far surfaces do not flicker.
    pub(super) fn material(&self, [width, height]: [u32; 2], pixels: &[u8]) -> wgpu::Texture {
        let levels = u32::BITS - width.max(height).max(1).leading_zeros();
        let texture = self.texture(extent(width, height, 1), levels);
        let mut size = [width as usize, height as usize];
        let mut pixels = Cow::Borrowed(pixels);
        for level in 0..levels {
            let [width, height] = size.map(|side| side as u32);
            self.write(&texture, (level, 0), [width, height], &pixels);
            let (smaller, next) = halved(&pixels, size);
            pixels = Cow::Owned(smaller);
            size = next;
        }
        texture
    }

    /// Square pictures of `side` pixels as the layers of one texture.
    pub(super) fn layers(&self, side: u32, layers: &[Vec<u8>]) -> wgpu::Texture {
        let count = u32::try_from(layers.len()).unwrap_or(u32::MAX).max(1);
        let texture = self.texture(extent(side, side, count), 1);
        for (layer, pixels) in (0..count).zip(layers) {
            self.write(&texture, (0, layer), [side, side], pixels);
        }
        texture
    }

    /// All lightmaps as the layers of one texture, at least one.
    pub(super) fn lightmaps(&self, lightmaps: &[u8]) -> (wgpu::Texture, u32) {
        let side = LIGHTMAP_SIDE as u32;
        let (maps, _) = lightmaps.as_chunks::<{ LIGHTMAP_SIDE * LIGHTMAP_SIDE * 3 }>();
        let layers = u32::try_from(maps.len())
            .unwrap_or(u32::MAX)
            .min(self.device.limits().max_texture_array_layers);
        let texture = self.texture(extent(side, side, layers.max(1)), 1);
        for (layer, map) in (0..layers).zip(maps) {
            let pixels: Vec<u8> = map
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[red, green, blue]| [red, green, blue, 255])
                .collect();
            self.write(&texture, (0, layer), [side, side], &pixels);
        }
        (texture, layers)
    }
}

#[cfg(test)]
mod upload_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn smaller_pictures_average_the_larger_ones() {
        let pixels: Vec<u8> = [0, 40, 80, 120, 200, 200]
            .into_iter()
            .flat_map(|value| [value; 4])
            .collect();

        let (smaller, size) = halved(&pixels, [2, 3]);
        let (smallest, last) = halved(&smaller, size);

        assert_eq!((smaller, size), (Vec::from([60; 4]), [1, 1]));
        assert_eq!((smallest, last), (Vec::from([60; 4]), [1, 1]));
    }
}
