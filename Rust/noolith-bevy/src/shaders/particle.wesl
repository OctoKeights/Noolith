// X-Ray particle sprites: the port of M_NoolithParticle, M_NoolithParticleAdd,
// M_NoolithGpuParticle and M_NoolithGpuParticleAdd (NoolithMaterialBuilder.cpp,
// on the `unreal-last` branch). See particles/mod.rs.
//
// Drawn in the forward transparent pass with premultiplied alpha blending
// (`out.rgb + dst.rgb * (1 - out.a)`), so both alpha-blended sprites
// (`rgb = colour * alpha, a = alpha`) and additive sprites (`rgb = colour,
// a = 0`) share one pipeline. A particle colour of 1 has the same luminance as
// a white surface in a sun of 1 (`luminance = SUN_LUX / pi`), exposed with the
// view.
//
// When `FLAG_GPU` is set, the mesh is a static pool of 4-vertex quads (`uv.x`
// = corner 0..3, `uv.y` = quad index) and the vertex shader reads the slot's 6
// `rgba32float` texels from `render_data` (written by `particles_sim.wesl`).

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings::view,
    view_transformations::{position_world_to_clip, direction_view_to_world},
};

const FLAG_ADDITIVE: u32 = 1u;
const FLAG_USE_ALPHA: u32 = 2u;
const FLAG_GPU: u32 = 4u;
const RENDER_WIDTH: u32 = 4096u;

struct ParticleUniform {
    // Scene luminance (cd/m²) of a particle of 1: SUN_LUX / pi.
    luminance: f32,
    flags: u32,
    slot_base: u32,
    _pad: u32,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> particle: ParticleUniform;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var base_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var base_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var render_data: texture_2d<f32>;

fn load_slot_texel(idx: u32) -> vec4<f32> {
    return textureLoad(
        render_data,
        vec2<i32>(i32(idx % RENDER_WIDTH), i32(idx / RENDER_WIDTH)),
        0,
    );
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    out.world_normal = vec3(0.0, 1.0, 0.0);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
        out.instance_index = vertex_in.instance_index;
    }

    if (particle.flags & FLAG_GPU) != 0u {
        @if(VERTEX_UVS_A) {
            let corner = u32(v.uv.x + 0.5);
            let quad = u32(v.uv.y + 0.5);
            let idx = (particle.slot_base + quad) * 6u;
            let p = load_slot_texel(idx);
            if p.w < -0.5 {
                // Unused particle slot: degenerate zero-area clip point.
                out.world_position = vec4(0.0, 0.0, 0.0, 1.0);
                out.position = vec4(0.0, 0.0, 0.0, 0.0);
                out.uv = vec2(0.0);
                @if(VERTEX_COLORS) {
                    out.color = vec4(0.0);
                }
                return out;
            }
            let c = load_slot_texel(idx + 1u);
            let s = load_slot_texel(idx + 2u);
            let cam_right = direction_view_to_world(vec3(1.0, 0.0, 0.0));
            let cam_up = direction_view_to_world(vec3(0.0, 1.0, 0.0));
            let cam_fwd = direction_view_to_world(vec3(0.0, 0.0, -1.0));

            var tv = cam_up;
            var rv = cam_right;
            if p.w > 0.5 {
                tv = load_slot_texel(idx + 3u).xyz;
                if p.w < 1.5 {
                    // Path-aligned (`mode == 1`): in Bevy's right-handed space,
                    // `cam_fwd x tv` matches X-Ray's `T x CamFwd`.
                    let cr = cross(cam_fwd, tv);
                    let len_sq = dot(cr, cr);
                    if len_sq > 1e-16 {
                        rv = cr * inverseSqrt(len_sq);
                    }
                } else {
                    rv = load_slot_texel(idx + 5u).xyz;
                }
            }
            let vr = (tv * s.z + rv * s.w) * s.x;
            let vt = (tv * s.w - rv * s.z) * s.y;
            let a = vt - vr;
            let b = vt + vr;
            var offset = b;
            if corner == 0u {
                offset = -b;
            } else if corner == 1u {
                offset = a;
            } else if corner == 2u {
                offset = -a;
            }
            let world = p.xyz + offset;
            out.world_position = vec4(world, 1.0);
            out.position = position_world_to_clip(world);

            let rect = load_slot_texel(idx + 4u);
            if corner == 0u {
                out.uv = vec2(rect.x, rect.w);
            } else if corner == 1u {
                out.uv = vec2(rect.x, rect.y);
            } else if corner == 2u {
                out.uv = vec2(rect.z, rect.w);
            } else {
                out.uv = vec2(rect.z, rect.y);
            }
            @if(VERTEX_COLORS) {
                out.color = vec4(pow(saturate(c.rgb), vec3(2.2)), saturate(c.a));
            }
            return out;
        }
    }

    // CPU sprites: corners are already in Bevy world space.
    var world = vec3(0.0);
    @if(VERTEX_POSITIONS) {
        world = v.position;
    }
    out.world_position = vec4(world, 1.0);
    out.position = position_world_to_clip(world);
    @if(VERTEX_UVS_A) {
        out.uv = v.uv;
    }
    @if(VERTEX_COLORS) {
        out.color = v.color;
    }
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var uv = vec2(0.0);
    @if(VERTEX_UVS_A) {
        uv = in.uv;
    }
    var vert_color = vec4(1.0);
    @if(VERTEX_COLORS) {
        vert_color = in.color;
    }
    let tex = textureSample(base_texture, base_sampler, uv);
    let scale = particle.luminance * view.exposure;
    if (particle.flags & FLAG_ADDITIVE) != 0u {
        let use_alpha = select(0.0, 1.0, (particle.flags & FLAG_USE_ALPHA) != 0u);
        let weight = mix(1.0, saturate(tex.a * vert_color.a), use_alpha);
        return FragmentOutput(vec4(tex.rgb * vert_color.rgb * weight * scale, 0.0));
    }
    let alpha = saturate(tex.a * vert_color.a);
    return FragmentOutput(vec4(tex.rgb * vert_color.rgb * scale * alpha, alpha));
}
