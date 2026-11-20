@group(0) @binding(0) var<storage, read> transforms: array<array<vec4<f32>, 3>>;
@group(0) @binding(1) var<storage, read> blas_refs: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> instances: array<TlasInstance>;

struct TlasInstance {
    transform: array<vec4<f32>, 3>,
    custom_data_and_mask: u32,
    sbt_offset_and_flags: u32,
    blas_ref: vec2<u32>,
}

// Noolith: the lowest bit of a reference marks an instance with an alpha test (GpuBlasRef in
// instances.rs). Such an instance is made non-opaque, so the rays leave its triangles to
// trace_ray's alpha test. The flag is Vulkan's VK_GEOMETRY_INSTANCE_FORCE_NO_OPAQUE_BIT_KHR and
// DXR's D3D12_RAYTRACING_INSTANCE_FLAG_FORCE_NON_OPAQUE, both 0x8, in the top byte.
const ALPHA_TESTED = 1u;
const FORCE_NO_OPAQUE = 0x8u << 24u;

@compute @workgroup_size(64, 1, 1)
fn setup_tlas_instances(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let slot = global_id.x;
    if slot >= arrayLength(&instances) || slot >= arrayLength(&blas_refs) || slot >= arrayLength(&transforms) {
        return;
    }

    let blas_ref = blas_refs[slot];
    let alpha_tested = (blas_ref.x & ALPHA_TESTED) != 0u;
    instances[slot] = TlasInstance(
        transforms[slot],
        (slot & 0xFFFFFFu) | 0xFF000000u,
        select(0u, FORCE_NO_OPAQUE, alpha_tested),
        vec2(blas_ref.x & ~ALPHA_TESTED, blas_ref.y),
    );
}
