struct Camera {
    projection: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var tiled: sampler;

struct Corner {
    @builtin(position) screen: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
) -> Corner {
    return Corner(camera.projection * vec4<f32>(position, 1.0), normal, uv);
}

// A soft light from above, bright enough to tell players apart in dark places.
fn lit(corner: Corner, surface: vec3<f32>) -> vec3<f32> {
    let towards = normalize(vec3<f32>(0.35, 0.2, 0.9));
    let facing = dot(corner.normal, towards) / max(length(corner.normal), 0.001);
    return surface * (0.95 + 0.35 * facing);
}

@fragment
fn opaque(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    return vec4<f32>(lit(corner, surface.rgb), 1.0);
}

@fragment
fn cut_out(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    if surface.a < 0.5 {
        discard;
    }
    return vec4<f32>(lit(corner, surface.rgb), 1.0);
}

@fragment
fn blended(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    return vec4<f32>(lit(corner, surface.rgb), surface.a);
}

@fragment
fn glow(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(picture, tiled, corner.uv).rgb, 1.0);
}
