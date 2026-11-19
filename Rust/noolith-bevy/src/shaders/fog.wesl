// X-Ray's fog over the level lit by Solari: the port of Unreal's height fog
// as NoolithEnvironment.cpp set it from the weather. See fog.rs.
//
// Linear, as Bevy's distance fog draws it under its own lighting: none at
// `start` metres from the camera, full at `end`, in the fog's colour. The
// sky (nothing in the depth) has none, as in X-Ray.

struct Fog {
    // The fog's colour, as the view's light (exposed).
    colour: vec3<f32>,
    start: f32,
    end: f32,
    // The camera's near plane, and its projection's x and y scales.
    near: f32,
    scale: vec2<f32>,
    // The size of the part of the view the level was drawn in (pixels).
    viewport: vec2<f32>,
}

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var<uniform> fog: Fog;

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = fog.viewport;
    let pixel = vec2<i32>(position.xy);
    let d = textureLoad(depth, pixel, 0);
    if d <= 0.0 {
        return vec4(0.0);
    }
    // Bevy's projection is reversed and infinite: depth = near / distance
    // along the view.
    let along = fog.near / d;
    let ndc = vec2(position.x / size.x * 2.0 - 1.0, 1.0 - position.y / size.y * 2.0);
    let away = along * length(vec3(ndc / fog.scale, 1.0));
    let amount = 1.0 - clamp((fog.end - away) / max(fog.end - fog.start, 0.001), 0.0, 1.0);
    // Blended over the light already drawn (premultiplied).
    return vec4(fog.colour * amount, amount);
}
