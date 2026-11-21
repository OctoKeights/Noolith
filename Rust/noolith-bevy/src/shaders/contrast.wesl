// The Contrast setting over the tone-mapped picture: each channel pushed
// away from (or drawn toward) the middle grey of what is on screen, as a
// post-processing injector's contrast is. See picture.rs.

struct Contrast {
    amount: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> contrast: Contrast;

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let colour = textureSample(screen, screen_sampler, position.xy / size);
    // The picture is linear light still: the contrast is in the screen's gamma,
    // about its middle grey.
    let shown = pow(max(colour.rgb, vec3(0.0)), vec3(1.0 / 2.2));
    let pushed = clamp(0.5 + (shown - 0.5) * contrast.amount, vec3(0.0), vec3(1.0));
    return vec4(pow(pushed, vec3(2.2)), colour.a);
}
