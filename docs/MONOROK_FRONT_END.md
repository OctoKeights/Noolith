# The Monorok front end

Decided on 25 November 2026: Bevy, Solari and Avian are replaced by the **Monorok Engine**
(https://github.com/OctoKeights/Monorok) in `Rust/noolith-monorok`. Monorok is our own clean-room
Safe Rust engine (Vulkan 1.3 ray-traced lighting, Jolt-style 6-DOF rigid-body and virtual
character physics, spatial 3D audio with FDN reverb, `UiTree` layout and `SpriteBatcher`), giving
the entire Noolith repository **zero crates.io dependencies**.

- **Reference branches:**
  - `bevy-last` (`9b8f60b`) preserves the completed Bevy + Solari + Avian front end
    (`Rust/noolith-bevy`; see `docs/BEVY_FRONT_END.md`).
  - `unreal-last` (`48f6052`) preserves the last commit with the C++/Unreal front end
    (`Source/Noolith/`).
  - Never commit to `bevy-last` or `unreal-last`.
- **Unified workspace:** because Monorok has zero crates.io dependencies, `Rust/noolith-monorok`
  is a member of the single `Rust/Cargo.toml` workspace alongside `noolith-data`,
  `noolith-script`, `noolith-game`, `noolith-converter` and `noolith-parity`.

## Rules of the port

- **The core decides, Monorok draws and simulates.**
  - `noolith-data`, `noolith-game` and `noolith-script` stay completely free of Monorok types and
    third-party crates; `cargo test` checks X-Ray's formats, physics shells, animations, ballistics,
    anomalies, A-Life, LuaJIT scripts and UI windows headlessly.
  - `noolith-monorok` (`#![forbid(unsafe_code)]`) turns their outputs into Monorok entities,
    meshes, materials, lights, Jolt bodies/joints, 48 kHz spatial audio emitters and UI sprites,
    and feeds input back.
- **Coordinate spaces (`Rust/noolith-monorok/src/space.rs`):**
  - Converted assets on disk use Unreal space: centimetres, left-handed (`+X` forward, `+Y` right,
    `+Z` up).
  - Core game rules (`noolith-game`, `noolith-script`) use X-Ray space: metres, left-handed (`+X`
    right, `+Y` up, `+Z` forward).
  - Monorok uses right-handed metres (`+X` right, `+Y` up, `-Z` forward — `MATH-002`).
  - Every conversion between Unreal/X-Ray space and Monorok space lives in
    `Rust/noolith-monorok/src/space.rs` alone.
- **Pinned git dependencies (`Rust/Cargo.toml`):**
  - `monorok` (`https://github.com/OctoKeights/Monorok`, pinned by `rev`), alongside
    `rustb-vorbis`, `rustbcx`, `theora_nrp` and `ogg_nrp`.
  - Changes to Monorok go into `OctoKeights/Monorok`, then `rev` advances in `Rust/Cargo.toml`.

## Module map (`Rust/noolith-monorok/src/`)

| Module | Unreal (`unreal-last`) / Bevy (`bevy-last`) origin | Responsibility on Monorok |
|---|---|---|
| `main.rs` | `NoolithGameMode`, `main.rs` | CLI options, `Engine::run_windowed` / `run_headless`, `AppState` (`Menu`, `Loading`, `Playing`), frame pipeline |
| `space.rs` | `space.rs` | All Unreal (cm, LH) & X-Ray (m, LH) <-> Monorok (m, RH `-Z` forward) coordinate/matrix/camera conversions |
| `keys.rs` | `keys.rs` | All 100 physical Monorok `KeyCode`s and 5 `MouseButton`s -> X-Ray DirectInput `DIK_*` codes |
| `log.rs` | Bevy `tracing` macros | Timestamped, level-filtered (`NOOLITH_LOG` / `RUST_LOG`) `log_error!`, `log_warn!`, `log_info!`, `log_debug!`, `log_trace!` |
| `shell.rs` | `NoolithSettings`, `NoolithConversion`, `shell.rs` | `Settings.ini`, background game conversion subprocess, `Progress`, `LoadTimes`, on-screen status lines |
| `ui.rs` | `ui.rs` | Immediate-style `UiDriver` over Monorok's `UiTree` & `SpriteBatcher` (buttons, sliders, scroll lists, text input) |
| `menu.rs`, `game_menu.rs`, `loading.rs` | `NoolithMenuGameMode`, `NoolithLevelMenu`, `NoolithLoadingScreen` | Launcher (`Play`, `Install`, `Settings`, `Quit`), in-level settings overlay, background `LevelScene` loader & fade-in |
| `console.rs` | `NoolithDebugHUD`, `NoolithTestBootstrap`, `console.rs` | Interactive `` ` `` console, `ArrowUp`/`ArrowDown` history, Tab completion, `noolith.*` commands/settings, `ShownTexture` preview |
| `test_run.rs`, `benchmark.rs` | `test_run.rs`, `benchmark.rs` | `--screenshot`, `noolith.Shot`, unattended `noolith.Test` level sequences, `--benchmark` frame timing |
| `textures.rs`, `materials.rs` | `NoolithTextureLoader`, `NoolithMaterialBuilder` | Native `BC1`–`BC7` (`UNORM` & `SRGB`, up to `4096x4096`, `1..=13` mips) bindless 2D texture streaming (`gBindlessTextures[2048]`, zero CPU `BC7` unpack), `TextureKind::Cube` right-handed `6x1` sky cubemap strips, `1024x1024` mipmapped `*_bump` + `*_bump#` normal maps, 4-layer terrain splats + triplanar cliffs, soft Multiply/Lit-Alpha decals (`particle_blend_mode = 4/5`), animated 8-wave golden-angle water & shoreline fade, `RuntimeMaterialDesc` optical lobes |
| `scene.rs`, `level.rs` | `NoolithLevelActor`, `NoolithMeshLoader` | `.nmesh` static/skinned/collision parsing, worker-thread `merge_static_pieces` (`480` static chunks), `ActiveLevel` entities, RT-safe `HomRasterizer` (`level.hom`) distant occlusion (retaining nearby `< 60 m` shadow-casting roofs/walls in `gSceneTlas`) |
| `grass.rs` | `NoolithGrass` | Pre-allocated deformable `level.details` pools (`warm_up`, worker-thread 16 m block streaming, and weather + anomaly vortex wind blade bending with zero `topology_generation` churn) |
| `lamps.rs`, `torch.rs` | `NoolithLamp`, `NoolithTorch` | Ray-traced `PointLight` & `SpotLight` spawning, irradiance-sorted `ACTIVE_LIGHT_BUDGET = 48` (deterministic `<= 64` direct-light path), head-mounted player `[torch_definition]` |
| `environment.rs` | `NoolithEnvironment`, `sky.rs`, `fog.rs`, `exposure.rs` | Weather & day-night cycle mapped onto `SceneEnvironment` sun, wind velocity (`wind_direction` / `wind_velocity` -> foliage flutter, water waves, & grass sway), dual `sky2` cubemaps (`gSkyCubemapStripA/B`) + scrolling `clouds2` dome (`gSkyCloudsTex`), fog, `AgxPunchy` tonemap & Unreal-style bounded center-weighted eye adaptation (`[baseEv - 2.10, baseEv + 1.25]`) |
| `models.rs` | `NoolithSkeletal`, `models.rs` | Async `RuntimeModels` loader, `Animator` skeletal poses, zero-readback GPU compute skinning (`csSkinVerticesBatch`) + inline `BLAS` refits (`MAX_BLAS_REFITS_PER_FRAME = 96`), hidden-addon culling |
| `physics.rs` | `NoolithPhysics`, `physics.rs` | `JoltWorld` static `TriMesh` cells, multi-body `Shell` ragdolls/doors/hanging lamps, breakable joints, `O_BRKBL` panes, `CPHDestroyable` crates |
| `player.rs` | `NoolithCharacter`, `player.rs` | `CharacterVirtual` first-person movement, swept vertical floor/ceiling ground placement, crouch overhead probe, stair step-up, crate pushing, wading, fly/noclip, `Hor+` ultrawide FOV, `.anm` camera effectors |
| `sound.rs` | `NoolithSound`, `sound.rs` | `.ogg` Vorbis decode -> 48 kHz mono PCM, `level.som` occlusion, `senvironment.xr` / raycast `ReverbZone3D`, footsteps, `level.snd_static`, weather ambient |
| `scripts.rs`, `script_effects.rs` | `NoolithScripting`, `NoolithScriptEffects` | LuaJIT `Engine` + `GameHost`, `all.spawn` A-Life, cross-level `LevelChange`, `SoundBoard`, `ParticleBoard`, GPU `.ppe` post-effectors (`color_base`, `color_gray` + `gray`, `color_add`, `duality_h/v`, `noise_*`, `blur`) |
| `game.rs`, `hands.rs` | `UNoolithGameUiSubsystem::UpdateActor`, `NoolithPlayerHud` | `PlayerGame` actor stamina/condition/weapons, interpolation-locked `[actor_hud]` arms + weapon + left-hand detector, muzzle & detector lights |
| `items.rs`, `people.rs`, `bullets.rs`, `anomalies.rs` | `NoolithItems`, `NoolithCombat`, `NoolithAnomalies` | Lying world items & raycast pickup, online A-Life creatures & ragdoll corpses, ballistic `Flights`/bolts/grenades/wallmarks/tracers, anomalous zones & telekinesis |
| `game_ui.rs` | `NoolithGameUi` | `1024x768` HUD (`1024x1024` `gUiHiResAtlas`, 16:9 ultrawide aspect lock & corner anchoring, 1-px SDF-clipped circular CoP radar, arbitrary-angle rotated sprites, quarter-turned UVs, additive blending), inventory, PDA, talk/trade/search/upgrade dialogs, `.ogm` `TheoraVideo`, `SavedGame` v2 |
| `particles.rs` | `NoolithParticles` | GPU compute `particles.xr` simulation (`GpuParticles` + `xray_particles_gpu.slang` 7-pass Slang compute writing directly into `32` pre-warmed `1,024`-quad deformable `BLAS` pools, with seamless multi-threaded CPU `ParticlePlayer` fallback), `Surfaces` level collision ray-picks, dynamic flipbook UVs, per-vertex RGBA colors, and multi-layer ray-through premultiplied/additive shading |

## Engine integration

`noolith-monorok` currently pins Monorok `c19228cd`, with the RHI, ray-tracing, bindless `BC1`–`BC7`
textures, GPU compute particles, UI, skinning, sky, post-process, Linux X11/Vulkan, input, and audio
capabilities integrated upstream in `OctoKeights/Monorok`:

1. **Completed upstream in Monorok (`c19228cd`):**
   - **Native `BC1`–`BC7` `2K`–`4K` bindless mip streaming (`VK_EXT_descriptor_indexing`):**
     `gBindlessTextures[2048]` (`NonUniformResourceIndex` + `maxAnisotropy = 16.0` + analytical Igehy
     ray-differential `SampleGrad`) streams block-compressed `.ntex` mip chains (`BC1`–`BC7` in both
     `UNORM` and `SRGB`, plus `RGBA8`/`BGRA8`, up to `4096x4096` and `13` mip levels) directly to VRAM
     without CPU `BC7` decompression or `srgb_to_linear_lut` passes.
   - **7-pass Slang GPU compute particle simulation (`shaders/xray_particles_gpu.slang`):**
     `csParticleWrite`, `csParticlePlayer`, `csParticleEffectMain`, `csParticleEffectChild`,
     `csParticleFinish`, `csParticleExpandQuads`, and `csParticleClearTailQuads` simulate `particles.xr`
     effects, child pools, and level collision grids directly on the GPU, expanding camera/path-aligned
     sprites into deformable `BLAS` vertex buffers with zero CPU readback of geometry and per-frame
     player completion status readback.
   - **Animated deep-water dispersion, soft surface decals, & foliage wind (`aaaa_pbr_gi_post.slang`):**
     8-wave golden-angle dispersion ripples + shallow `waterDepth` shoreline fade & micro-foam on
     `LookKind::Water` (`IOR = 1.33`); soft Multiply (`particle_blend_mode = 4`) and Lit-Alpha / wet-blood
     (`particle_blend_mode = 5`) decals on the `0x04u` RayQuery layer; and phase-varied leaf UV/normal
     wind flutter driven by `SceneEnvironment::wind_velocity`.
   - **Linux dynamic X11 windowing, `libvulkan.so.1` + `VK_KHR_xlib_surface`, & `lavapipe` CI:**
     `monorok-platform`, `monorok-rhi-vk`, `monorok-render`, and `monorok` compile and run on both
     Windows (`Win32` + `vulkan-1.dll`) and Linux (`libX11.so.6` + `libvulkan.so.1` / headless `lavapipe`).
   - **Zero-copy `vkCmdBlitImage` swapchain upscaling, LDS CAS sharpening, & incremental static BVH refit:**
     interactive displays above `1.24M` pixels (`21:9` ultrawide, QHD, 4K) render ray-traced lighting
     and UI at aspect-matched internal resolution and upscale in hardware via `vkCmdBlitImage(..., VK_FILTER_LINEAR)`
     with viewport-mapped cursor hit-testing, paired with shared-memory contrast-adaptive albedo sharpening
     in `csAaaaSvgfTemporalAndCinematicPost` and `BvhAabbTree::update_or_rebuild` on static/kinematic Jolt bodies.
   - **Zero-stall inline GPU ring updates & GPU batch skinning (`monorok-rhi-vk`, `gpu_skinning.slang`):**
     deformable `BLAS` refits (`queue_deformable_blas_refit`), dirty PBR/UI/HiRes3D texture updates,
     and single-dispatch zero-readback GPU skeletal skinning (`csSkinVerticesBatch` writing directly
     into `verts_buf` and `deform_gpu_pos_buf` from compact `4x4` bone palettes) record inline into
     `VulkanAaaaPipeline`'s per-frame ring command buffer with zero `vkQueueWaitIdle` stalls.
   - **Dedicated `1024x1024` UI atlas + circular SDF clip, rotated/turned/additive sprites (`ui_msdf_composite.slang`):**
     `gUiHiResAtlas` keeps HUD/menu/font sheets razor-sharp at native texel density alongside
     analytical 1-px SDF circular aperture clipping (`circular_clip`), anti-aliased arbitrary-angle
     quad rotation (`rotation_rad`), exact `90/180/270` clockwise UV quarter turns (`uv_turn`), and
     additive UI blending (`hud\add-alpha`).
   - **`1024x1024` `16x`-anisotropic `gHiResPbrArray`, ray-differential `SampleGrad`, & SVGF albedo demodulation:**
     `224` mipmapped `1024x1024` `VK_IMAGE_VIEW_TYPE_2D_ARRAY` layers (`7` mip levels, `maxAnisotropy = 16.0`,
     analytical Igehy ray-differential `SampleGrad`) render terrain splats, brick/concrete/wood/metal
     architecture, props, doors, weapons, hands, and NPC outfits at `16x` texel density vs `256x256`,
     while `9+10+9` perceptual albedo demodulation in `csAaaaSvgfAtrousWavelet` + `csAaaaSvgfTemporalAndCinematicPost`
     preserves 100% of primary-hit texture detail across temporal and spatial GI denoising.
   - **Sky-occluded indoor GI & Unreal-style eye adaptation (`aaaa_pbr_gi_post.slang`):**
     `64 m` `giRay.TMax`, `58 m` off-frustum RT shadow-caster retention, tag-verified secondary SHARC
     + punctual GI bounce, unbiased firefly-clamped temporal GI accumulation, and sky-visibility-gated
     hemisphere GI prevent outdoor sky/sun leaks and speckle inside roofs, bunkers, stations, and ship
     hulls, paired with center-weighted partial eye adaptation (`[baseEv - 2.10, baseEv + 1.25]`,
     `0.55x` dark slope) for smooth indoor/outdoor transitions.
   - **Dual-cubemap `sky2` weather dome, `48`-lamp deterministic lighting, & `.ppe` curves (`aaaa_pbr_gi_post.slang`):**
     `evalPhysicalSky` blends rotated `gSkyCubemapStripA` / `gSkyCubemapStripB` cubemap strips and
     scrolling `gSkyCloudsTex` clouds across primary rays, glass/water reflections, ReSTIR GI, and
     horizon fog; direct lighting evaluates up to `64` range-culled punctual lights deterministically
     per pixel (`ACTIVE_LIGHT_BUDGET = 48` + torch/anomalies); and `csAaaaSvgfTemporalAndCinematicPost`
     evaluates X-Ray's `.ppe` `color_base * 2`, `color_gray` + `gray`, `color_add`, `duality_h/v`,
     animated `noise_intensity/grain/fps`, and spatial `blur` curves.
   - **4-channel terrain splatting, SVGF-safe normal mapping, & `VK_GEOMETRY_OPAQUE_BIT_KHR`:**
     `evalTerrainSplatAlbedo` blends `R/G/B/A`-masked detail layers (`2 * gamma(base) * detail`) with
     `pow(abs(nGeom), 6)` triplanar cliffs; `Surface` materials shade with reconstructed `*_bump` +
     `*_bump#` tangent normals while keeping smooth `nGeom` in the G-buffer for speckle-free SVGF;
     and `VkAsInstanceKHR` visibility masks (`0x03` vs `0x01`) prevent HUD/lamp-cage self-shadowing.
   - **Complete 100-key physical `KeyCode`s, 5-button mouse, & pre-buffered WASAPI audio:**
     full Win32 scan/extended VK translation (`DIK_*` + console history) and `16,384`-sample lock-free
     WASAPI ring with live spatial `gain_db` / `attenuation` / stolen-voice recovery.

## Building, testing, and running

All commands run from `Rust/` (single workspace):

```sh
# Format, lint, and run all workspace + headless Monorok tests
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace

# Launch Noolith's menu
cargo run --release -p noolith-monorok

# Load a converted level directly
cargo run --release -p noolith-monorok -- cop_original zaton

# Capture an unattended screenshot or benchmark
cargo run --release -p noolith-monorok -- --screenshot zaton.png --screenshot-after 6 cop_original zaton
cargo run --release -p noolith-monorok -- --benchmark 15 cop_original zaton
```
