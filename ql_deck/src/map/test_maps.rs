//! Invented map files for tests.

use alloc::vec::Vec;

fn put(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn length(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

const SKY_FLAG: u32 = 0x4;

fn shader(name: &[u8], flags: u32) -> Vec<u8> {
    let mut shader = name.to_vec();
    shader.resize(64, 0);
    put(&mut shader, flags);
    put(&mut shader, 0);
    shader
}

/// A map file whose world consists of flat squares, each given by its four corners in order.
pub fn bsp_of_quads(quads: &[[[f32; 3]; 4]]) -> Vec<u8> {
    bsp_with_sky(quads, &[])
}

/// Like [`bsp_of_quads`], with squares through which `textures/test/sky` is seen.
pub fn bsp_with_sky(quads: &[[[f32; 3]; 4]], sky: &[[[f32; 3]; 4]]) -> Vec<u8> {
    let shaders = [
        shader(b"textures/test/wall", 0),
        shader(b"textures/test/sky", SKY_FLAG),
    ]
    .concat();
    let walls = quads.iter().map(|quad| (quad, 0));
    let skies = sky.iter().map(|quad| (quad, 1));
    let all: Vec<(&[[f32; 3]; 4], u32)> = walls.chain(skies).collect();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut surfaces = Vec::new();
    for (number, (corners, material)) in all.iter().enumerate() {
        for corner in *corners {
            let mut vertex = Vec::new();
            for value in corner {
                put(&mut vertex, value.to_bits());
            }
            vertex.resize(44, 0);
            vertices.extend(vertex);
        }
        let first_index = length(indices.len() / 4);
        for offset in [0, 1, 2, 0, 2, 3] {
            put(&mut indices, offset);
        }
        let mut surface = Vec::new();
        for value in [*material, 0, 1, length(number * 4), 4, first_index, 6] {
            put(&mut surface, value);
        }
        surface.resize(104, 0);
        surfaces.extend(surface);
    }
    let mut model = Vec::from([0; 24]);
    put(&mut model, 0);
    put(&mut model, length(all.len()));
    model.resize(40, 0);

    let mut lumps: [Vec<u8>; 17] = Default::default();
    lumps[1] = shaders;
    lumps[7] = model;
    lumps[10] = vertices;
    lumps[11] = indices;
    lumps[13] = surfaces;
    let mut bsp = b"IBSP".to_vec();
    put(&mut bsp, 47);
    let mut offset = 8 + lumps.len() * 8;
    for lump in &lumps {
        put(&mut bsp, length(offset));
        put(&mut bsp, length(lump.len()));
        offset += lump.len();
    }
    bsp.extend(lumps.concat());
    bsp
}
