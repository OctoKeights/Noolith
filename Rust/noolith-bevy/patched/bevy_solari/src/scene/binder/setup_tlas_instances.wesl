@group(0) @binding(0) var<storage, read> transforms: array<array<vec4<f32>, 3>>;
@group(0) @binding(1) var<storage, read> blas_refs: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> instances: array<TlasInstance>;
// Noolith: each slot's instance flags (instances.rs).
@group(0) @binding(3) var<storage, read> instance_flags: array<u32>;

struct TlasInstance {
    transform: array<vec4<f32>, 3>,
    custom_data_and_mask: u32,
    sbt_offset_and_flags: u32,
    blas_ref: vec2<u32>,
}

@compute @workgroup_size(64, 1, 1)
fn setup_tlas_instances(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let slot = global_id.x;
    if slot >= arrayLength(&instances) || slot >= arrayLength(&blas_refs) || slot >= arrayLength(&transforms) {
        return;
    }

    // Noolith: the instance's flags in the top byte, the shader binding table offset 0 below
    // them (an alpha-tested instance is FORCE_NO_OPAQUE: Vulkan's
    // VK_GEOMETRY_INSTANCE_FORCE_NO_OPAQUE_BIT_KHR and DXR's
    // D3D12_RAYTRACING_INSTANCE_FLAG_FORCE_NON_OPAQUE).
    var flags = 0u;
    if slot < arrayLength(&instance_flags) {
        flags = instance_flags[slot] << 24u;
    }
    instances[slot] = TlasInstance(
        transforms[slot],
        (slot & 0xFFFFFFu) | 0xFF000000u,
        flags,
        blas_refs[slot],
    );
}
