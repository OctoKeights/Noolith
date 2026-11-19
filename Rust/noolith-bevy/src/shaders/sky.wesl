// The game's sky, drawn into a cube map: the port of M_NoolithSky
// (NoolithMaterialBuilder.cpp, CreateSkyMaterial, on the `unreal-last`
// branch), X-Ray's sky2.ps and clouds.ps. See sky.rs.
//
// A face's texel looks along the direction Bevy's cube maps give it, which
// with their Z turned round (they are left-handed) is the X-Ray direction
// itself: X-Ray's cube maps are sampled with it, as the game does.

struct Sky {
    // The weather's sky_color.
    colour: vec3<f32>,
    // From the first hour's cube map to the second's.
    blend: f32,
    // The weather's clouds_color (a = cover).
    clouds: vec4<f32>,
    // What a sky of 1 is in this cube map (cd/m²).
    scale: vec3<f32>,
    // The weather's sky_rotation (radians).
    rotation: f32,
    // Seconds, for the clouds' drift.
    time: f32,
}

@group(0) @binding(0) var output: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(1) var sky_a: texture_cube<f32>;
@group(0) @binding(2) var sky_b: texture_cube<f32>;
@group(0) @binding(3) var sky_sampler: sampler;
@group(0) @binding(4) var clouds_a: texture_2d<f32>;
@group(0) @binding(5) var clouds_b: texture_2d<f32>;
@group(0) @binding(6) var clouds_sampler: sampler;
@group(0) @binding(7) var<uniform> sky: Sky;

// The direction of a face's texel (uv in 0..1), as Bevy's sample_cube_dir.
fn face_direction(uv: vec2<f32>, face: u32) -> vec3<f32> {
    let c = 2.0 * uv - 1.0;
    var d: vec3<f32>;
    switch face {
        case 0u: { d = vec3(1.0, -c.y, -c.x); }
        case 1u: { d = vec3(-1.0, -c.y, c.x); }
        case 2u: { d = vec3(c.x, 1.0, c.y); }
        case 3u: { d = vec3(c.x, -1.0, -c.y); }
        case 4u: { d = vec3(c.x, -c.y, 1.0); }
        default: { d = vec3(-c.x, -c.y, -1.0); }
    }
    return normalize(d);
}

// The detail level of a texture of `size` drawn into a face of `face`.
fn level(size: u32, face: u32) -> f32 {
    return max(log2(f32(size) / f32(face)), 0.0);
}

// X-Ray's colours are worked out on the screen's gamma: back to it.
fn to_gamma(c: vec4<f32>) -> vec4<f32> {
    return vec4(pow(c.rgb, vec3(1.0 / 2.2)), c.a);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if id.x >= size.x || id.y >= size.y || id.z >= 6u {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    let x = face_direction(uv, id.z);

    // The sky: the two hours' cube maps, turned by the weather about the up
    // axis, blended and tinted.
    let c = cos(sky.rotation);
    let s = sin(sky.rotation);
    let turned = vec3(c * x.x - s * x.z, x.y, s * x.x + c * x.z);
    let sky_level = level(textureDimensions(sky_a).x, size.x);
    let a = textureSampleLevel(sky_a, sky_sampler, turned, sky_level).rgb;
    let b = textureSampleLevel(sky_b, sky_sampler, turned, sky_level).rgb;
    var colour = mix(a, b, sky.blend) * sky.colour;

    // The clouds: each hour's clouds texture at two scales, drifting with
    // the wind, on X-Ray's flattened dome (10 x 0.4 x 10), fading towards
    // the horizon. X-Ray adds and tints them on the screen's gamma; Unreal
    // did it on light already made linear, which darkened them.
    if sky.clouds.a > 0.0 && x.y > 0.0 {
        let p = normalize(vec3(x.x / 10.0, x.y / 0.4, x.z / 10.0));
        let drift = sky.time * 0.1;
        let uv0 = p.xz * 0.7 + vec2(-0.7071068, 0.7071068) * drift * 0.1;
        let uv1 = p.xz * 2.8 + vec2(-0.9238795, 0.3826834) * drift * 0.05;
        let clouds_level = level(textureDimensions(clouds_a).x, size.x);
        let first = to_gamma(textureSampleLevel(clouds_a, clouds_sampler, uv0, clouds_level))
            + to_gamma(textureSampleLevel(clouds_a, clouds_sampler, uv1, clouds_level));
        let second = to_gamma(textureSampleLevel(clouds_b, clouds_sampler, uv0, clouds_level))
            + to_gamma(textureSampleLevel(clouds_b, clouds_sampler, uv1, clouds_level));
        let m = sky.clouds * mix(first, second, sky.blend);
        let cover = saturate(m.a * pow(p.y, 25.0));
        colour = mix(colour, pow(saturate(m.rgb), vec3(2.2)), cover);
    }

    textureStore(output, vec2<i32>(id.xy), i32(id.z), vec4(colour * sky.scale, 1.0));
}
