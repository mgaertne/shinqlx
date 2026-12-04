struct Camera {
    projection: mat4x4<f32>,
    eye: vec4<f32>,
    ahead: vec4<f32>,
    left: vec4<f32>,
    up: vec4<f32>,
    clock: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var lightmaps: texture_2d_array<f32>;
@group(1) @binding(1) var smooth_light: sampler;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var picture_sampler: sampler;

// Each pair of rows makes new texture coordinates from s, t and 1, with a turbulence between them.
// The modes: light (0 none, 1 surface, 2 corners), opacity of the corners (0 or 1), texture
// coordinates (0 texture, 1 lightmap, 2 environment, 3 clouds) and alpha test (0 none, 1 above 0,
// 2 below half, 3 at least half).
// Each deform takes three rows: its kind (0 none, 1 wave, 2 bulge, 3 move, 4 sprite, 5 long
// sprite) with three numbers, the form, base, amplitude and phase of its wave, and the frequency.
struct Motion {
    before_s: vec4<f32>,
    before_t: vec4<f32>,
    after_s: vec4<f32>,
    after_t: vec4<f32>,
    turbulence: vec4<f32>,
    tint: vec4<f32>,
    modes: vec4<u32>,
    deforms: array<vec4<f32>, 9>,
}

@group(2) @binding(2) var<uniform> motion: Motion;

struct Corner {
    // The same in every stage, so that later stages meet the depth of the first exactly.
    @builtin(position) @invariant screen: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light_uv: vec2<f32>,
    @location(2) @interpolate(flat) lightmap: i32,
    @location(3) color: vec4<f32>,
    @location(4) direction: vec3<f32>,
    @location(5) position: vec3<f32>,
}

// Like `MakeSkyVec` in `tr_sky.c`: where the view meets a dome of the cloud height above
// a world of radius 4096 below the eye.
fn clouds(direction: vec3<f32>) -> vec2<f32> {
    let world = 4096.0;
    let height = motion.turbulence.z;
    let d = normalize(direction);
    let reach = -d.z * world + sqrt(d.z * d.z * world * world + 2.0 * world * height + height * height);
    let met = normalize(d * reach + vec3<f32>(0.0, 0.0, world));
    return acos(clamp(met.xy, vec2<f32>(-1.0), vec2<f32>(1.0))) / 3.14159265;
}

// The game ripples by the place of the corner on the map, one cycle every 1024 units.
fn moved(uv: vec2<f32>, position: vec3<f32>) -> vec2<f32> {
    let st = vec3<f32>(uv, 1.0);
    var rippled = vec2<f32>(dot(motion.before_s.xyz, st), dot(motion.before_t.xyz, st));
    let place = vec2<f32>(position.x + position.z, position.y) / 1024.0 + motion.turbulence.y;
    rippled += sin(place * 6.2831853) * motion.turbulence.x;
    let again = vec3<f32>(rippled, 1.0);
    return vec2<f32>(dot(motion.after_s.xyz, again), dot(motion.after_t.xyz, again));
}

// Like the game: the eye mirrored at the surface.
fn mirrored(position: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    let viewer = normalize(camera.eye.xyz - position);
    let reflected = normal * 2.0 * dot(normal, viewer) - viewer;
    return vec2<f32>(0.5 + reflected.y * 0.5, 0.5 - reflected.z * 0.5);
}

fn lattice(whole: f32) -> f32 {
    return fract(sin(whole * 127.1) * 43758.5453) * 2.0 - 1.0;
}

fn noise(time: f32) -> f32 {
    let whole = floor(time);
    let part = time - whole;
    return mix(lattice(whole), lattice(whole + 1.0), part * part * (3.0 - 2.0 * part));
}

// Like `Wave::at` of the Rust side, with the phase moved by `shift`.
fn wave(shape: vec4<f32>, frequency: f32, shift: f32) -> f32 {
    let time = camera.clock.x;
    let turn = shape.w + shift + time * frequency;
    let part = fract(turn);
    var value = 0.0;
    switch u32(shape.x) {
        case 0u: {
            value = sin(turn * 6.2831853);
        }
        case 1u: {
            value = select(-1.0, 1.0, part < 0.5);
        }
        case 2u: {
            value = abs(4.0 * fract(turn - 0.25) - 2.0) - 1.0;
        }
        case 3u: {
            value = part;
        }
        case 4u: {
            value = 1.0 - part;
        }
        default: {
            value = noise((time + shape.w + shift) * frequency);
        }
    }
    return shape.y + value * shape.z;
}

struct Deformed {
    position: vec3<f32>,
    uv: vec2<f32>,
}

// Like `RB_DeformTessGeometry` in the game's `tr_shade_calc.c`.
fn deformed(
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    pivot: vec4<f32>,
    pivot_axis: vec4<f32>,
) -> Deformed {
    var result = Deformed(position, uv);
    for (var number = 0u; number < 3u; number++) {
        let head = motion.deforms[number * 3u];
        let shape = motion.deforms[number * 3u + 1u];
        let frequency = motion.deforms[number * 3u + 2u].x;
        switch u32(head.x) {
            case 1u: {
                let shift = (position.x + position.y + position.z) * head.y;
                result.position += normal * wave(shape, frequency, shift);
            }
            case 2u: {
                let height = sin(uv.x * head.y + camera.clock.x * head.w) * head.z;
                result.position += normal * height;
            }
            case 3u: {
                result.position += head.yzw * wave(shape, frequency, 0.0);
            }
            case 4u: {
                if pivot_axis.w > 0.0 {
                    // Corners from the top left along the top, like `RB_AddQuadStampExt`.
                    let corner = u32(pivot_axis.x);
                    let across = select(1.0, -1.0, corner == 1u || corner == 2u);
                    let upward = select(1.0, -1.0, corner >= 2u);
                    let side = (camera.left.xyz * across + camera.up.xyz * upward) * pivot.w;
                    result.position = pivot.xyz + side;
                    result.uv = vec2<f32>(select(0.0, 1.0, across < 0.0), select(0.0, 1.0, upward < 0.0));
                }
            }
            case 5u: {
                if pivot_axis.w > 0.0 {
                    let minor = normalize(cross(pivot_axis.xyz, camera.ahead.xyz));
                    result.position = pivot.xyz + minor * pivot.w;
                }
            }
            default: {}
        }
    }
    return result;
}

@vertex
fn vertex(
    @location(0) original: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) original_uv: vec2<f32>,
    @location(3) light_uv: vec2<f32>,
    @location(4) lightmap: i32,
    @location(5) color: vec4<f32>,
    @location(6) offset: vec3<f32>,
    @location(7) pivot: vec4<f32>,
    @location(8) pivot_axis: vec4<f32>,
) -> Corner {
    let changed = deformed(original, normal, original_uv, pivot, pivot_axis);
    let position = changed.position;
    let uv = changed.uv;
    let placed = position + offset;
    var screen = camera.projection * vec4<f32>(placed, 1.0);
    // The clouds lie behind everything, like the box of the sky.
    if motion.modes.z == 3u {
        screen.z = 0.0;
    }
    var st = uv;
    switch motion.modes.z {
        case 1u: {
            st = light_uv;
        }
        case 2u: {
            st = mirrored(placed, normal);
        }
        default: {}
    }
    let direction = placed - camera.eye.xyz;
    return Corner(screen, moved(st, position), light_uv, lightmap, color, direction, position);
}

// The game doubles the light of its maps and keeps the hue of what gets too bright.
fn brightened(light: vec3<f32>) -> vec3<f32> {
    let doubled = light * 2.0;
    return doubled / max(max(doubled.r, doubled.g), max(doubled.b, 1.0));
}

fn surface_light(corner: Corner) -> vec3<f32> {
    let layer = max(corner.lightmap, 0);
    let mapped = textureSampleLevel(lightmaps, smooth_light, corner.light_uv, layer, 0.0).rgb;
    return brightened(select(mapped, corner.color.rgb, corner.lightmap < 0));
}

@fragment
fn stage(corner: Corner) -> @location(0) vec4<f32> {
    var uv = corner.uv;
    // The dome bends too much to be spread between the corners of the large sky surfaces.
    if motion.modes.z == 3u {
        uv = moved(clouds(corner.direction), corner.position);
    }
    let sampled = textureSample(picture, picture_sampler, uv) * motion.tint;
    var color = sampled.rgb;
    var opacity = sampled.a;
    switch motion.modes.x {
        case 1u: {
            color *= surface_light(corner);
        }
        case 2u: {
            color *= brightened(corner.color.rgb);
        }
        default: {}
    }
    if motion.modes.y == 1u {
        opacity *= corner.color.a;
    }
    switch motion.modes.w {
        case 1u: {
            if opacity <= 0.0 {
                discard;
            }
        }
        case 2u: {
            if opacity >= 0.5 {
                discard;
            }
        }
        case 3u: {
            if opacity < 0.5 {
                discard;
            }
        }
        default: {}
    }
    return vec4<f32>(color, opacity);
}
