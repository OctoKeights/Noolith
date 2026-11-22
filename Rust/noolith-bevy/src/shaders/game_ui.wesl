// Draws X-Ray's 1024x768 UI quads stretched over the camera's viewport.
// Vertex colours are linear RGBA and UI / video textures are sRGB, so their
// product is linear light for both HDR (Rgba16Float before upscaling) and
// sRGB (Camera2d) targets. See game_ui/render.rs.

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@group(0) @binding(0) var ui_texture: texture_2d<f32>;
@group(0) @binding(1) var ui_sampler: sampler;

@vertex
fn vertex(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    let ndc = vec2(position.x / 512.0 - 1.0, 1.0 - position.y / 384.0);
    out.position = vec4(ndc, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(ui_texture, ui_sampler, in.uv) * in.color;
}
