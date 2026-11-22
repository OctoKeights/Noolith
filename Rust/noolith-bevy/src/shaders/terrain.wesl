// X-Ray's terrain: the port of M_NoolithTerrain (NoolithMaterialBuilder.cpp,
// CreateTerrainMaterial, on the `unreal-last` branch), which follows X-Ray's
// Blender_BmmD and its "impl" shaders. See materials.rs.
//
// The base colour map times four detail textures blended by the terrain
// mask's R, G, B and A, doubled: colour = 2 x base x detail, in gamma space as
// the game works it out. The details' bump maps are blended the same way. The
// details repeat `detail_scale` times across the base texture. On steep ground
// they are projected from the sides as well (triplanar), so they don't
// stretch: the top projection is the game's own mapping, and `uv_per_metre`
// (from the terrain's vertices; 0 = the top projection only) gives the sides
// the same scale.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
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

struct Terrain {
    detail_scale: f32,
    uv_per_metre: f32,
    roughness: f32,
    // Unreal's specular (0.5 is a reflectance of 4%).
    specular: f32,
    // 1 when all four details have bump maps.
    use_detail_bump: u32,
    unused_1: u32,
    unused_2: u32,
    unused_3: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> terrain: Terrain;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var mask_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var detail_r: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var detail_g: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var detail_b: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var detail_a: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var detail_bump_r: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var detail_bump_g: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var detail_bump_b: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var detail_bump_a: texture_2d<f32>;

fn gamma(colour: vec3<f32>) -> vec3<f32> {
    return pow(max(colour, vec3(0.0)), vec3(1.0 / 2.2));
}

// The four details at a place, in gamma space, blended by the mask.
fn details_grad(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, mask: vec4<f32>) -> vec3<f32> {
    return gamma(textureSampleGrad(detail_r, detail_sampler, uv, dx, dy).rgb) * mask.r
        + gamma(textureSampleGrad(detail_g, detail_sampler, uv, dx, dy).rgb) * mask.g
        + gamma(textureSampleGrad(detail_b, detail_sampler, uv, dx, dy).rgb) * mask.b
        + gamma(textureSampleGrad(detail_a, detail_sampler, uv, dx, dy).rgb) * mask.a;
}

// The four details' bumps at a place, blended by the mask, in the tangent
// space of the plane they're projected onto (X-Ray's normal in A, B and G).
fn detail_bumps_grad(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, mask: vec4<f32>) -> vec3<f32> {
    if terrain.use_detail_bump == 0u {
        return vec3(0.0, 0.0, 1.0);
    }
    let normal = (textureSampleGrad(detail_bump_r, detail_sampler, uv, dx, dy).abg * 2.0 - 1.0) * mask.r
        + (textureSampleGrad(detail_bump_g, detail_sampler, uv, dx, dy).abg * 2.0 - 1.0) * mask.g
        + (textureSampleGrad(detail_bump_b, detail_sampler, uv, dx, dy).abg * 2.0 - 1.0) * mask.b
        + (textureSampleGrad(detail_bump_a, detail_sampler, uv, dx, dy).abg * 2.0 - 1.0) * mask.a;
    return normalize(normal + vec3(0.0, 0.0, 0.0001));
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let base = pbr_input.material.base_color.rgb;
    let raw_mask = textureSample(mask_texture, detail_sampler, in.uv);
    let mask = raw_mask / max(dot(raw_mask, vec4(1.0)), 0.0001);

    // The projections: the game's from above, and from the sides along X and
    // along Z, each the way up as the texture's v goes down.
    let n = normalize(pbr_input.world_normal);
    let p = in.world_position.xyz;
    let k = terrain.uv_per_metre * terrain.detail_scale;
    let side_x = select(-1.0, 1.0, n.x >= 0.0);
    let side_z = select(-1.0, 1.0, n.z >= 0.0);
    let top_uv = in.uv * terrain.detail_scale;
    let x_uv = vec2(-p.z * side_x, -p.y) * k;
    let z_uv = vec2(p.x * side_z, -p.y) * k;
    // x: the side along X, y: the top, z: the side along Z.
    var weights = vec3(0.0, 1.0, 0.0);
    if terrain.uv_per_metre > 0.0 {
        let w = pow(abs(n), vec3(6.0));
        weights = w / max(w.x + w.y + w.z, 0.0001);
    }

    let top_dx = dpdx(top_uv);
    let top_dy = dpdy(top_uv);
    let x_dx = dpdx(x_uv);
    let x_dy = dpdy(x_uv);
    let z_dx = dpdx(z_uv);
    let z_dy = dpdy(z_uv);

    var detail = vec3(0.0);
    var top_bump = vec3(0.0, 0.0, 1.0);
    var x_bump = vec3(0.0, 0.0, 1.0);
    var z_bump = vec3(0.0, 0.0, 1.0);
    if weights.y > 0.001 {
        detail += details_grad(top_uv, top_dx, top_dy, mask) * weights.y;
        top_bump = detail_bumps_grad(top_uv, top_dx, top_dy, mask);
    }
    if terrain.uv_per_metre > 0.0 {
        if weights.x > 0.001 {
            detail += details_grad(x_uv, x_dx, x_dy, mask) * weights.x;
            x_bump = detail_bumps_grad(x_uv, x_dx, x_dy, mask);
        }
        if weights.z > 0.001 {
            detail += details_grad(z_uv, z_dx, z_dy, mask) * weights.z;
            z_bump = detail_bumps_grad(z_uv, z_dx, z_dy, mask);
        }
    }
    let colour = 2.0 * gamma(base) * detail;
    pbr_input.material.base_color = vec4(pow(saturate(colour), vec3(2.2)), 1.0);

    // The top's bump is in the mesh's tangent space; the sides' are built on
    // the planes they're projected onto; all blended in the world.
    var top = n;
    @if(VERTEX_TANGENTS) {
        let tbn = pbr_functions::calculate_tbn_mikktspace(pbr_input.world_normal, in.world_tangent);
        top = tbn * top_bump;
    }
    let down = vec3(0.0, -1.0, 0.0);
    let x_normal = n + vec3(0.0, 0.0, -side_x) * x_bump.x + down * x_bump.y;
    let z_normal = n + vec3(side_z, 0.0, 0.0) * z_bump.x + down * z_bump.y;
    pbr_input.N = normalize(
        normalize(top) * weights.y + normalize(x_normal) * weights.x + normalize(z_normal) * weights.z
    );

    pbr_input.material.perceptual_roughness = terrain.roughness;
    pbr_input.material.reflectance = vec3(sqrt(max(terrain.specular, 0.0) * 0.5));

    var out: FragmentOutput;
    @if(PREPASS_PIPELINE) {
        out = deferred_output(in, pbr_input);
    } @else {
        out.color = apply_pbr_lighting(pbr_input);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}
