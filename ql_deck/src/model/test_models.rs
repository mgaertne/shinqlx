//! Invented model files for tests.

use alloc::vec::Vec;

fn name(into: &mut Vec<u8>, name: &str) {
    let mut field = [0; 64];
    field[..name.len()].copy_from_slice(name.as_bytes());
    into.extend_from_slice(&field);
}

fn ints(into: &mut Vec<u8>, values: &[usize]) {
    for &value in values {
        into.extend_from_slice(&(value as u32).to_le_bytes());
    }
}

fn floats(into: &mut Vec<u8>, values: &[f32]) {
    for value in values {
        into.extend_from_slice(&value.to_le_bytes());
    }
}

/// A model of one triangle called `body`. In every later frame the triangle and the tags are one unit
/// higher.
pub fn md3(tags: &[(&str, [f32; 3])], shader: &str, frames: usize) -> Vec<u8> {
    let at_tags = 108;
    let at_surface = at_tags + frames * tags.len() * 112;

    let mut file = Vec::from(*b"IDP3");
    ints(&mut file, &[15]);
    name(&mut file, "invented");
    ints(
        &mut file,
        &[0, frames, tags.len(), 1, 0, at_tags, at_tags, at_surface, 0],
    );
    for frame in 0..frames {
        for &(tag, [x, y, z]) in tags {
            name(&mut file, tag);
            floats(&mut file, &[x, y, z + frame as f32]);
            floats(&mut file, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        }
    }

    let (at_shaders, at_triangles, at_uvs, at_points) = (108, 176, 188, 212);
    file.extend_from_slice(b"IDP3");
    name(&mut file, "BODY");
    ints(
        &mut file,
        &[
            0,
            frames,
            1,
            3,
            1,
            at_triangles,
            at_shaders,
            at_uvs,
            at_points,
            at_points + frames * 3 * 8,
        ],
    );
    name(&mut file, shader);
    ints(&mut file, &[0]);
    ints(&mut file, &[0, 1, 2]);
    floats(&mut file, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    for frame in 0..frames {
        for [x, y] in [[0_i16, 0], [8, 0], [0, 8]] {
            for coordinate in [x * 64, y * 64, frame as i16 * 64] {
                file.extend_from_slice(&coordinate.to_le_bytes());
            }
            file.extend_from_slice(&[0, 0]);
        }
    }
    file
}
