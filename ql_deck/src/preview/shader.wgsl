struct Camera {
    projection: mat4x4<f32>,
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;

const BACKGROUND: vec3<f32> = vec3<f32>(0.04, 0.05, 0.07);

struct Corner {
    @builtin(position) screen: vec4<f32>,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
) -> Corner {
    return Corner(camera.projection * vec4<f32>(position, 1.0), position, normal, color);
}

// Floors are bright, walls darker the more they face away from the light, far surfaces fade out.
fn lit(corner: Corner) -> vec3<f32> {
    var color = corner.color.rgb;
    if dot(corner.normal, corner.normal) > 0.0 {
        let normal = normalize(corner.normal);
        let light = abs(dot(normal, normalize(vec3<f32>(0.35, 0.2, 0.9))));
        color *= 0.3 + 0.7 * light;
        let distance = length(corner.position - camera.eye.xyz);
        color = mix(color, BACKGROUND, clamp(distance / 6000.0, 0.0, 0.7));
    }
    return color;
}

@fragment
fn shaded(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(lit(corner), corner.color.a);
}

@fragment
fn glass(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(lit(corner), 0.18);
}

@fragment
fn through_walls(corner: Corner) -> @location(0) vec4<f32> {
    return vec4<f32>(corner.color.rgb, 0.35);
}
