// X-Ray's water: the port of M_NoolithWater (NoolithMaterialBuilder.cpp,
// CreateWaterMaterial, on the `unreal-last` branch). See materials.rs.
//
// The surface is a sum of 8 wind waves of different lengths (12 m down to
// about 1.2 m) and directions, each moving at the speed real water waves of
// that length move times `wave_speed`, broken into calmer and rougher patches
// that drift; nothing repeats. The waves only bend the light (Unreal's
// SurfaceDisplacement was 0: a moving surface showed the bottom through the
// troughs near the shore). What's under the water is seen through it, bent by
// the waves and coloured by how much water the light passes through. Drawn
// in the forward pass only: see-through surfaces aren't deferred.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Water {
    // The waves' height (1 = Unreal's).
    ripples: f32,
    wave_speed: f32,
    unused_1: f32,
    unused_2: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: Water;

const TAU: f32 = 6.2832;

// The slope of the waves at a place on the water (metres), at a distance.
fn wave_slope(p: vec2<f32>, time: f32, away: f32) -> vec2<f32> {
    let t = time * water.wave_speed;
    // Calmer and rougher patches drifting with the wind.
    let patch = 0.6 + 0.4 * sin(dot(p, vec2(0.031, 0.017)) * TAU + t * 0.05)
        * sin(dot(p, vec2(-0.013, 0.023)) * TAU - t * 0.04);
    var slope = vec2(0.0);
    var wavelength = 12.0;
    for (var i = 0; i < 8; i += 1) {
        let wave = f32(i);
        // The golden angle: directions never line up; mostly along the wind.
        let angle = 0.35 + wave * 2.39996;
        let direction = normalize(vec2(cos(angle), sin(angle)) + vec2(0.9, 0.35));
        let k = TAU / wavelength;
        // Deep water: longer waves are faster.
        let speed = sqrt(9.81 * k);
        // Their height in proportion to their length.
        let height = 0.02 * wavelength;
        slope += direction * (height * k * cos(dot(direction, p) * k - speed * t + wave * 1.618));
        wavelength *= 0.72;
    }
    // Far away the waves blur together into a calmer surface.
    let fade = mix(0.35, 1.0, saturate(1.0 - away / 100.0));
    return slope * (0.35 * water.ripples * patch * fade);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let away = length(in.world_position.xyz - view.world_position);
    let slope = wave_slope(in.world_position.xz, globals.time, away);
    pbr_input.N = normalize(vec3(-slope.x, 1.0, -slope.y));

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
