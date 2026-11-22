// GPU texture enhance pass: the WGSL port of `Shaders/NoolithTextures.usf`
// (`Source/NoolithGpu/Private/NoolithGpuTextures.cpp` on `unreal-last`).
//
// Steps match `noolith_data::texture_enhance`:
// 1. `upscale_cs`: 4x4 Catmull-Rom bicubic upscale (wrapping, as game textures tile).
// 2. `sharpen_cs`: 3x3 unsharp mask and contrast lift around 0.5 on colour textures.
// 3. `downsample_cs`: 2x2 box-filtered mip chain.
// 4. `compress_cs`: range-fit BC1, BC3, BC4 and BC5 4x4 block compression.

struct EnhanceParams {
    src_size: vec2<u32>,
    dst_size: vec2<u32>,
    scale: u32,
    format: u32,
    word_offset: u32,
    _pad0: u32,
    amount: f32,
    contrast: f32,
    _pad1: vec2<f32>,
}

@group(0) @binding(0) var<storage, read> src_pixels: array<u32>;
@group(0) @binding(1) var<storage, read_write> dst_image: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> src_image: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> out_words: array<u32>;
@group(0) @binding(4) var<uniform> params: EnhanceParams;

fn src_texel(p_in: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(params.src_size);
    let p = ((p_in % size) + size) % size;
    let idx = u32(p.y) * params.src_size.x + u32(p.x);
    let v = src_pixels[idx];
    return vec4<f32>(
        f32(v & 0xFFu),
        f32((v >> 8u) & 0xFFu),
        f32((v >> 16u) & 0xFFu),
        f32(v >> 24u),
    ) / 255.0;
}

fn cubic_weights(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    );
}

@compute @workgroup_size(8, 8, 1)
fn upscale_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let dst_size = params.src_size * params.scale;
    if id.x >= dst_size.x || id.y >= dst_size.y {
        return;
    }
    let s = (vec2<f32>(f32(id.x), f32(id.y)) + 0.5) / f32(params.scale) - 0.5;
    let base = vec2<i32>(floor(s));
    let wx = cubic_weights(s.x - f32(base.x));
    let wy = cubic_weights(s.y - f32(base.y));
    var acc = vec4<f32>(0.0);
    for (var j: i32 = 0; j < 4; j = j + 1) {
        for (var k: i32 = 0; k < 4; k = k + 1) {
            acc = acc + wx[k] * wy[j] * src_texel(base + vec2<i32>(k - 1, j - 1));
        }
    }
    dst_image[id.y * dst_size.x + id.x] = saturate(acc);
}

@compute @workgroup_size(8, 8, 1)
fn sharpen_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = params.src_size;
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let k = array<f32, 3>(0.25, 0.5, 0.25);
    let sx = i32(size.x);
    let sy = i32(size.y);
    var blur = vec3<f32>(0.0);
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        let y = u32((i32(id.y) + sy + dy) % sy);
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let x = u32((i32(id.x) + sx + dx) % sx);
            blur = blur + k[dx + 1] * k[dy + 1] * src_image[y * size.x + x].rgb;
        }
    }
    let c = src_image[id.y * size.x + id.x];
    var v = c.rgb + params.amount * (c.rgb - blur);
    v = vec3<f32>(0.5) + (v - vec3<f32>(0.5)) * params.contrast;
    dst_image[id.y * size.x + id.x] = vec4<f32>(saturate(v), c.a);
}

@compute @workgroup_size(8, 8, 1)
fn downsample_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let src_size = params.src_size;
    let dst_size = params.dst_size;
    if id.x >= dst_size.x || id.y >= dst_size.y {
        return;
    }
    var acc = vec4<f32>(0.0);
    for (var j: u32 = 0u; j < 2u; j = j + 1u) {
        let y = min(src_size.y - 1u, id.y * 2u + j);
        for (var i: u32 = 0u; i < 2u; i = i + 1u) {
            let x = min(src_size.x - 1u, id.x * 2u + i);
            acc = acc + src_image[y * src_size.x + x];
        }
    }
    dst_image[id.y * dst_size.x + id.x] = acc * 0.25;
}

fn quantize_565(c: vec3<f32>) -> u32 {
    let q = vec3<u32>(round(saturate(c) * vec3<f32>(31.0, 63.0, 31.0)));
    return (q.r << 11u) | (q.g << 5u) | q.b;
}

fn expand_565(c: u32) -> vec3<f32> {
    return vec3<f32>(
        f32((c >> 11u) & 31u),
        f32((c >> 5u) & 63u),
        f32(c & 31u),
    ) / vec3<f32>(31.0, 63.0, 31.0);
}

fn encode_bc1(p: array<vec3<f32>, 16>) -> vec2<u32> {
    var lo = p[0];
    var hi = p[0];
    for (var i: u32 = 1u; i < 16u; i = i + 1u) {
        lo = min(lo, p[i]);
        hi = max(hi, p[i]);
    }
    let inset = (hi - lo) / 16.0;
    lo = saturate(lo + inset);
    hi = saturate(hi - inset);
    var c0 = quantize_565(hi);
    var c1 = quantize_565(lo);
    if c0 < c1 {
        let tmp = c0;
        c0 = c1;
        c1 = tmp;
    }
    if c0 == c1 {
        return vec2<u32>(c0 | (c1 << 16u), 0u);
    }
    let e0 = expand_565(c0);
    let e1 = expand_565(c1);
    let axis = e0 - e1;
    let len2 = max(dot(axis, axis), 1e-8);
    var indices: u32 = 0u;
    for (var j: u32 = 0u; j < 16u; j = j + 1u) {
        let r = u32(clamp(round(dot(p[j] - e1, axis) / len2 * 3.0), 0.0, 3.0));
        var idx: u32 = 3u;
        if r == 3u {
            idx = 0u;
        } else if r == 0u {
            idx = 1u;
        } else if r == 2u {
            idx = 2u;
        }
        indices = indices | (idx << (2u * j));
    }
    return vec2<u32>(c0 | (c1 << 16u), indices);
}

fn encode_bc4(v: array<f32, 16>) -> vec2<u32> {
    var lo = v[0];
    var hi = v[0];
    for (var i: u32 = 1u; i < 16u; i = i + 1u) {
        lo = min(lo, v[i]);
        hi = max(hi, v[i]);
    }
    let a0 = u32(round(saturate(hi) * 255.0));
    let a1 = u32(round(saturate(lo) * 255.0));
    var block = vec2<u32>(a0 | (a1 << 8u), 0u);
    if a0 == a1 {
        return block;
    }
    let f0 = f32(a0) / 255.0;
    let f1 = f32(a1) / 255.0;
    for (var j: u32 = 0u; j < 16u; j = j + 1u) {
        let r = u32(clamp(round((v[j] - f1) / (f0 - f1) * 7.0), 0.0, 7.0));
        var idx: u32 = 8u - r;
        if r == 7u {
            idx = 0u;
        } else if r == 0u {
            idx = 1u;
        }
        let bit_pos = 3u * j;
        if bit_pos + 3u <= 16u {
            block.x = block.x | (idx << (16u + bit_pos));
        } else if bit_pos >= 16u {
            block.y = block.y | (idx << (bit_pos - 16u));
        } else {
            block.x = block.x | (idx << (16u + bit_pos));
            block.y = block.y | (idx >> (16u - bit_pos));
        }
    }
    return block;
}

@compute @workgroup_size(8, 8, 1)
fn compress_cs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = params.src_size;
    let blocks = (size + vec2<u32>(3u, 3u)) / 4u;
    if id.x >= blocks.x || id.y >= blocks.y {
        return;
    }
    var rgb: array<vec3<f32>, 16>;
    var red: array<f32, 16>;
    var green: array<f32, 16>;
    var alpha: array<f32, 16>;
    for (var j: u32 = 0u; j < 16u; j = j + 1u) {
        let x = min(size.x - 1u, id.x * 4u + (j & 3u));
        let y = min(size.y - 1u, id.y * 4u + (j >> 2u));
        let c = src_image[y * size.x + x];
        rgb[j] = c.rgb;
        red[j] = c.r;
        green[j] = c.g;
        alpha[j] = c.a;
    }
    let block_idx = id.y * blocks.x + id.x;
    let base = params.word_offset;
    if params.format == 1u {
        let b = encode_bc1(rgb);
        out_words[base + block_idx * 2u + 0u] = b.x;
        out_words[base + block_idx * 2u + 1u] = b.y;
    } else if params.format == 4u {
        let b = encode_bc4(red);
        out_words[base + block_idx * 2u + 0u] = b.x;
        out_words[base + block_idx * 2u + 1u] = b.y;
    } else if params.format == 5u {
        let u = encode_bc4(red);
        let v = encode_bc4(green);
        out_words[base + block_idx * 4u + 0u] = u.x;
        out_words[base + block_idx * 4u + 1u] = u.y;
        out_words[base + block_idx * 4u + 2u] = v.x;
        out_words[base + block_idx * 4u + 3u] = v.y;
    } else {
        let a = encode_bc4(alpha);
        let col = encode_bc1(rgb);
        out_words[base + block_idx * 4u + 0u] = a.x;
        out_words[base + block_idx * 4u + 1u] = a.y;
        out_words[base + block_idx * 4u + 2u] = col.x;
        out_words[base + block_idx * 4u + 3u] = col.y;
    }
}
