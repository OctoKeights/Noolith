# Bevy's Solari, patched for Noolith

This is `crates/bevy_solari` of Bevy at its `v0.20.1` tag
(https://github.com/bevyengine/bevy), under Bevy's licences (`LICENSE-MIT`,
`LICENSE-APACHE`). Noolith's viewer takes it in place of the crates.io crate, through
`[patch.crates-io]` in `Rust/noolith-bevy/Cargo.toml` (Sam's call, 20 November 2026: a copy in
Noolith rather than a fork of its own).

`Cargo.toml` is Bevy's, its dependencies taken from crates.io instead of Bevy's own folders,
with Bevy's workspace lints written into it. The crate isn't a member of the viewer's
workspace, so it keeps Bevy's formatting and isn't held to the viewer's Clippy.

## What's changed from Bevy's

Every change is marked `Noolith:` in a comment.

- **Alpha-tested surfaces.** Bevy's Solari builds every acceleration structure opaque, and its
  materials keep no alpha, so a leaf or a blade of grass traced would block the rays as a solid
  card. Now a `StandardMaterial` with `AlphaMode::Mask` is traced as Bevy's raster draws it:
  - `scene/binder/assets.rs`: the GPU material keeps the base colour's alpha and the mask's
    cutoff (0 for no test), in what was padding, so its size and layout don't change; the
    alpha-tested materials are tracked, as the emissive ones are, and their instances updated
    when a material becomes alpha-tested or stops being.
  - `scene/binder/instances.rs`: each slot has instance flags too, in a buffer beside its
    acceleration structure reference: `FORCE_NO_OPAQUE` (0x8 on Vulkan and DirectX 12 alike)
    for an alpha-tested instance. (Not a spare bit of the reference: on Mesa's lavapipe the
    addresses are only 64-byte aligned.)
  - `scene/binder/setup_tlas_instances.wesl`, `scene/binder/tlas.rs`, `scene/binder/mod.rs`,
    `scene/binder/bind_group.rs`: the TLAS instance setup reads the flags as its fourth
    binding, and they're uploaded with the references.
  - `scene/bindings.wesl`: `trace_ray` and `trace_ray_previous_frame` confirm a candidate
    triangle only where the base colour's alpha times its texture's at that point is at least
    the cutoff (`passes_alpha_test`), sampled at the top mip as Solari's other textures are.
  - `Cargo.toml`: `bevy_material`, for `AlphaMode`.

  The flag is set where the TLAS is built from instance descriptors on the GPU (Vulkan and
  DirectX 12). The `wgpu-core` build, the only one Metal has, gives instances no flags, so
  there alpha-tested surfaces are still traced solid.

- **The sun's share of the light samples.** Solari chooses a light for a sample by choosing
  a source at random from one array, every source as likely as any other. A level has one sun
  and tens or hundreds of lamps (each an emissive mesh), so the sun, which lights most of
  what's seen by day, was chosen for one sample in tens or hundreds: with Zaton's 44 lamps
  five pixels in six had no sample of the sun in a frame, and the sixth had it six times too
  bright, which is noise the denoiser then has to hide. Now each directional light is in the
  array as many times as there are emissive meshes to each directional light (rounded up to a
  power of two, so that it seldom changes), which gives the directional lights about half the
  samples whatever the number of lamps:
  - `scene/binder/lights.rs`: `directional_sources` works the number out, and the light
    array holds that many sources of each directional light (`LightSourceId::Directional` has
    which one). A source keeps the number above the bit that marks it directional.
  - `scene/sampling.wesl`: `is_directional` tests that bit alone, and `resolve_light_sample`
    divides a directional sample's inverse probability by the number, so the estimate stays
    unbiased. Emissive meshes are sampled as before; their probability already counted every
    source of the array.
- **The alpha test's reads.** `passes_alpha_test` (`scene/bindings.wesl`) runs for every
  alpha-tested triangle a ray meets, so it reads only the material fields it uses, and only
  the triangle's UVs (`load_uvs`) rather than its whole vertices.

## Moving to a new Bevy

Take the new version's `crates/bevy_solari`, put back this file and `Cargo.toml` (with the new
version), apply the changes above again, and update `Rust/noolith-bevy/Cargo.lock`. If Bevy's
Solari has come to do what a change here does, drop the change.
