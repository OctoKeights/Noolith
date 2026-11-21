// The game scripts' post-process effectors over the picture: X-Ray's
// combine (`CRenderTarget::phase_pp`), as Unreal's NoolithEnvironment.cpp
// set it on its post-process volume. See script_effects.rs.
//
// The picture is seen twice, apart by the duality (a psi field's double
// vision), greyed by `gray` with the grey's weights, times the base colour
// times 2, plus the added colour, and grained by the noise.

struct ScriptPost {
    base: vec3<f32>,
    gray: f32,
    gray_weights: vec3<f32>,
    noise_intensity: f32,
    add: vec3<f32>,
    // The noise's grain (pixels) and its frame (it changes `noise_fps` times
    // a second).
    noise_grain: f32,
    duality: vec2<f32>,
    noise_frame: f32,
    _pad: f32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> post: ScriptPost;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let uv = position.xy / size;
    let one = textureSample(screen, screen_sampler, uv + post.duality);
    let other = textureSample(screen, screen_sampler, uv - post.duality);
    var image = (one.rgb + other.rgb) * 0.5;
    let grey = dot(image, post.gray_weights);
    image = mix(image, vec3(grey), post.gray);
    image = image * post.base * 2.0 + post.add;
    let cell = floor(position.xy / max(post.noise_grain, 1.0));
    let noise = hash(cell + vec2(post.noise_frame * 7.0, post.noise_frame * 13.0)) - 0.5;
    image += vec3(noise * post.noise_intensity);
    return vec4(max(image, vec3(0.0)), one.a);
}
