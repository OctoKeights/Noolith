// Noolith's surfaces with X-Ray's bump maps, and its glass: the port of the
// base materials of NoolithMaterialBuilder.cpp (CreateBaseMaterial and
// CreateGlassMaterial), on the `unreal-last` branch. See materials.rs.
//
// X-Ray's *_bump keeps the normal in A, B and G and the gloss in R; its
// *_bump# keeps the normal's error in R, G and B. As in X-Ray's sload.h:
// normal = normalize(bump.agb + bump#.rgb - 1), gloss = bump.r squared. In
// X-Ray gloss is the strength of a fixed highlight, not a roughness map, so it
// drives both the specular and the roughness, between their matte and glossy
// values. The specular is Unreal's (0.5 is a reflectance of 4%).

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    pbr_functions::alpha_discard,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

const USE_BUMP: u32 = 1u;
const GLASS: u32 = 2u;

struct Surface {
    specular_matte: f32,
    specular_glossy: f32,
    specular_no_bump: f32,
    roughness_matte: f32,
    roughness_glossy: f32,
    // 1: the bump maps are drawn; 2: it's glass.
    flags: u32,
    // How much of the texture's alpha glass keeps (1 = as the texture).
    glass_opacity: f32,
    unused: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> surface: Surface;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var bump_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var bump_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var bump_error_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var bump_error_sampler: sampler;

// Unreal's specular as Bevy's reflectance: Unreal's F0 is 0.08 x specular,
// Bevy's 0.16 x reflectance squared.
fn reflectance(specular: f32) -> f32 {
    return sqrt(max(specular, 0.0) * 0.5);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    var specular = surface.specular_no_bump;
    var roughness = surface.roughness_matte;
    @if(VERTEX_UVS_A && VERTEX_TANGENTS) {
        if (surface.flags & USE_BUMP) != 0u {
            let bump = textureSample(bump_texture, bump_sampler, in.uv);
            let error = textureSample(bump_error_texture, bump_error_sampler, in.uv);
            let normal = normalize(bump.agb + error.rgb - 1.0);
            let tbn = pbr_functions::calculate_tbn_mikktspace(pbr_input.world_normal, in.world_tangent);
            pbr_input.N = normalize(tbn * normal);
            let gloss = bump.r * bump.r;
            specular = mix(surface.specular_matte, surface.specular_glossy, gloss);
            roughness = mix(surface.roughness_matte, surface.roughness_glossy, gloss);
        }
    }
    // Deferred (only under Solari): the vertex normal, as for the terrain
    // (terrain.wesl). The gloss still counts.
    @if(PREPASS_PIPELINE) {
        pbr_input.N = normalize(pbr_input.world_normal);
    }
    pbr_input.material.perceptual_roughness = roughness;
    pbr_input.material.reflectance = vec3(reflectance(specular));

    // Glass: the texture's alpha as its coverage, never quite clear or quite
    // solid, and more of it at a grazing angle (Unreal's Fresnel).
    if (surface.flags & GLASS) != 0u {
        let facing = 1.0 - saturate(abs(dot(pbr_input.N, pbr_input.V)));
        let fresnel = 0.04 + 0.96 * pow(facing, 5.0);
        let alpha = clamp(pbr_input.material.base_color.a, 0.08, 0.92);
        pbr_input.material.base_color.a = saturate(alpha * surface.glass_opacity + fresnel * 0.25);
    }

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    var out: FragmentOutput;
    @if(PREPASS_PIPELINE) {
        out = deferred_output(in, pbr_input);
    } @else {
        out.color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}
