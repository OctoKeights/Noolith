// X-Ray's static level wallmarks (`effects\wallmark*`, `Blend::Multiply`) and
// dynamic runtime surface decals (`WallmarksEngine`: bullet holes, blast
// scorch marks, blood splatters, and physics collision scuffs). See
// materials.rs and bullets.rs.
//
// Translucent wallmarks are drawn in the forward pass only. Dynamic decals
// fade out smoothly on the GPU over their final `fade_duration` seconds via
// `globals.time`, and soften at grazing view angles and the outer quad rim so
// flat quads never show harsh square edges on uneven world geometry.
//
// Multiply decals (`MODE_MULTIPLY`, `AlphaMode::Multiply`) modulate the
// already-lit surface behind them without applying scene lighting a second
// time: premultiplying RGB by `coverage` makes `1.0` (or `alpha = 0`) leave the
// wall untouched and fades cleanly to `dst_rgb` as `coverage -> 0`.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

const MODE_MULTIPLY: u32 = 1u;
const DYNAMIC_DECAL: u32 = 4u;

struct Wallmark {
    spawn_time: f32,
    ttl: f32,
    fade_duration: f32,
    flags: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wallmark: Wallmark;

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    var fade = 1.0;
    if wallmark.ttl > 0.0 {
        let age = max(globals.time - wallmark.spawn_time, 0.0);
        fade *= saturate((wallmark.ttl - age) / max(wallmark.fade_duration, 0.001));
    }
    if (wallmark.flags & DYNAMIC_DECAL) != 0u {
        @if(VERTEX_UVS_A) {
            let radial = length((in.uv - vec2(0.5)) * 2.0);
            fade *= 1.0 - smoothstep(0.82, 1.0, radial);
        }
        fade *= smoothstep(0.03, 0.18, abs(dot(pbr_input.N, pbr_input.V)));
    }

    var out: FragmentOutput;
    if (wallmark.flags & MODE_MULTIPLY) != 0u {
        let tex = pbr_input.material.base_color;
        let coverage = saturate(tex.a * fade);
        out.color = vec4(tex.rgb * coverage, coverage);
        return out;
    }

    pbr_input.material.base_color.a = saturate(pbr_input.material.base_color.a * fade);
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
