struct Camera {
    projection: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var sides: texture_2d_array<f32>;
@group(1) @binding(1) var side_sampler: sampler;

struct Corner {
    @builtin(position) @invariant screen: vec4<f32>,
    @location(0) direction: vec3<f32>,
}

@vertex
fn vertex(@location(0) position: vec3<f32>, @location(6) offset: vec3<f32>) -> Corner {
    let placed = position + offset;
    var screen = camera.projection * vec4<f32>(placed, 1.0);
    // Like the game, the sky lies behind everything, so that far scenery shows through it.
    screen.z = 0.0;
    return Corner(screen, placed - camera.eye.xyz);
}

// The sides as the game lays them out (`st_to_vec` in its `tr_sky.c`): right, back, left, front,
// up and down, each seen from inside the box.
@fragment
fn sky_box(corner: Corner) -> @location(0) vec4<f32> {
    let d = corner.direction;
    let a = abs(d);
    var layer = 0;
    var st = vec2<f32>(0.0);
    if a.x >= a.y && a.x >= a.z {
        if d.x > 0.0 {
            layer = 0;
            st = vec2<f32>(-d.y, d.z) / a.x;
        } else {
            layer = 1;
            st = vec2<f32>(d.y, d.z) / a.x;
        }
    } else if a.y >= a.z {
        if d.y > 0.0 {
            layer = 2;
            st = vec2<f32>(d.x, d.z) / a.y;
        } else {
            layer = 3;
            st = vec2<f32>(-d.x, d.z) / a.y;
        }
    } else if d.z > 0.0 {
        layer = 4;
        st = vec2<f32>(-d.y, -d.x) / a.z;
    } else {
        layer = 5;
        st = vec2<f32>(-d.y, d.x) / a.z;
    }
    let uv = vec2<f32>(st.x + 1.0, 1.0 - st.y) * 0.5;
    return vec4<f32>(textureSampleLevel(sides, side_sampler, uv, layer, 0.0).rgb, 1.0);
}
