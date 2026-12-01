struct Camera {
    projection: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var lightmaps: texture_2d_array<f32>;
@group(1) @binding(1) var smooth_light: sampler;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var tiled: sampler;

struct Corner {
    @builtin(position) screen: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light_uv: vec2<f32>,
    @location(2) @interpolate(flat) lightmap: i32,
    @location(3) color: vec4<f32>,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light_uv: vec2<f32>,
    @location(3) lightmap: i32,
    @location(4) color: vec4<f32>,
    @location(5) offset: vec3<f32>,
) -> Corner {
    let screen = camera.projection * vec4<f32>(position + offset, 1.0);
    return Corner(screen, uv, light_uv, lightmap, color);
}

// The game doubles the light of its maps and keeps the hue of what gets too bright.
fn lit(corner: Corner, surface: vec3<f32>) -> vec3<f32> {
    let layer = max(corner.lightmap, 0);
    let mapped = textureSampleLevel(lightmaps, smooth_light, corner.light_uv, layer, 0.0).rgb;
    var light = select(mapped, corner.color.rgb, corner.lightmap < 0) * 2.0;
    light /= max(max(light.r, light.g), max(light.b, 1.0));
    return surface * light;
}

@fragment
fn opaque(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    return vec4<f32>(lit(corner, surface.rgb), 1.0);
}

@fragment
fn cut_out(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    let color = lit(corner, surface.rgb);
    if surface.a < 0.5 {
        discard;
    }
    return vec4<f32>(color, 1.0);
}

@fragment
fn glow(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(picture, tiled, corner.uv).rgb, 1.0);
}

@fragment
fn blended(corner: Corner) -> @location(0) vec4<f32> {
    let surface = textureSample(picture, tiled, corner.uv);
    return vec4<f32>(lit(corner, surface.rgb), surface.a);
}

@fragment
fn liquid(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(picture, tiled, corner.uv).rgb, 0.55);
}
