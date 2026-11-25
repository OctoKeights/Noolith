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
  `noolith-script`, `noolith-game`, `noolith-converter`, `noolith-script-harness` and
  `noolith-parity`.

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
| `keys.rs` | `keys.rs` | Monorok `KeyCode`, `MouseButton`, and `InputEvent::TextInput(char)` -> X-Ray DirectInput `DIK_*` codes |
| `log.rs` | Bevy `tracing` macros | Timestamped, level-filtered (`NOOLITH_LOG` / `RUST_LOG`) `log_error!`, `log_warn!`, `log_info!`, `log_debug!`, `log_trace!` |
| `shell.rs` | `NoolithSettings`, `NoolithConversion`, `shell.rs` | `Settings.ini`, background game conversion subprocess, `Progress`, `LoadTimes`, on-screen status lines |
| `ui.rs` | `ui.rs` | Immediate-style `UiDriver` over Monorok's `UiTree` & `SpriteBatcher` (buttons, sliders, scroll lists, text input) |
| `menu.rs`, `game_menu.rs`, `loading.rs` | `NoolithMenuGameMode`, `NoolithLevelMenu`, `NoolithLoadingScreen` | Launcher (`Play`, `Install`, `Settings`, `Quit`), in-level settings overlay, background `LevelScene` loader & fade-in |
| `console.rs` | `NoolithDebugHUD`, `NoolithTestBootstrap`, `console.rs` | Interactive `` ` `` console, Tab completion, `noolith.*` commands/settings, `ShownTexture` preview |
| `test_run.rs`, `benchmark.rs` | `test_run.rs`, `benchmark.rs` | `--screenshot`, `noolith.Shot`, unattended `noolith.Test` level sequences, `--benchmark` frame timing |
| `textures.rs`, `materials.rs` | `NoolithTextureLoader`, `NoolithMaterialBuilder` | `.ntex` -> `RGBA8` decode + box downsample, `*_bump` + `*_bump#` tangent normal reconstruction, `RuntimeMaterialDesc` optical lobes |
| `scene.rs`, `level.rs` | `NoolithLevelActor`, `NoolithMeshLoader` | `.nmesh` static/skinned/collision parsing, `ActiveLevel` entities, `HomRasterizer` (`level.hom`) view occlusion |
| `grass.rs` | `NoolithGrass` | Pre-allocated deformable `level.details` pools (`warm_up` + worker-thread 16 m block streaming with zero `topology_generation` churn) |
| `lamps.rs`, `torch.rs` | `NoolithLamp`, `NoolithTorch` | Ray-traced `PointLight` & `SpotLight` spawning, irradiance-sorted `ACTIVE_LIGHT_BUDGET = 6`, head-mounted player `[torch_definition]` |
| `environment.rs` | `NoolithEnvironment`, `sky.rs`, `fog.rs`, `exposure.rs` | Weather & day-night cycle mapped onto `SceneEnvironment` sun, sky intensity, volumetric fog, `AgxNeutral` tonemap & manual `EV100` |
| `models.rs` | `NoolithSkeletal`, `models.rs` | Async `RuntimeModels` loader, `Animator` skeletal poses, budgeted CPU skinning into deformable `BLAS` meshes, hidden-addon culling |
| `physics.rs` | `NoolithPhysics`, `physics.rs` | `JoltWorld` static `TriMesh` cells, multi-body `Shell` ragdolls/doors/hanging lamps, breakable joints, `O_BRKBL` panes, `CPHDestroyable` crates |
| `player.rs` | `NoolithCharacter`, `player.rs` | `CharacterVirtual` first-person movement, crouch overhead probe, stair step-up, crate pushing, wading, fly/noclip, `.anm` camera effectors |
| `sound.rs` | `NoolithSound`, `sound.rs` | `.ogg` Vorbis decode -> 48 kHz mono PCM, `level.som` occlusion, `senvironment.xr` / raycast `ReverbZone3D`, footsteps, `level.snd_static`, weather ambient |
| `scripts.rs`, `script_effects.rs` | `NoolithScripting`, `NoolithScriptEffects` | LuaJIT `Engine` + `GameHost`, `all.spawn` A-Life, cross-level `LevelChange`, `SoundBoard`, `ParticleBoard`, `.ppe` post-effectors |
| `game.rs`, `hands.rs` | `UNoolithGameUiSubsystem::UpdateActor`, `NoolithPlayerHud` | `PlayerGame` actor stamina/condition/weapons, `[actor_hud]` arms + weapon + left-hand detector, muzzle & detector lights |
| `items.rs`, `people.rs`, `bullets.rs`, `anomalies.rs` | `NoolithItems`, `NoolithCombat`, `NoolithAnomalies` | Lying world items & raycast pickup, online A-Life creatures & ragdoll corpses, ballistic `Flights`/bolts/grenades/wallmarks/tracers, anomalous zones & telekinesis |
| `game_ui.rs` | `NoolithGameUi` | `1024x768` HUD, inventory, PDA, talk/trade/search/upgrade dialogs, `.ogm` `TheoraVideo`, analytical scissor clipping on `SpriteBatcher`, `SavedGame` v2 |
| `particles.rs` | `NoolithParticles` | `particles.xr` `ParticlePlayer` simulation, `Surfaces` level collision ray-picks, camera/path-aligned `SpriteBatch` draws per `SpriteLook` |

## Pass 1 bridging & Pass 2+ upstream Monorok roadmap

Pass 1 runs on Monorok `a98aaa8` by bridging current v0.2 engine limits cleanly inside
`noolith-monorok`. As Monorok evolves across iterative passes, the following capabilities are
scheduled to move upstream into `OctoKeights/Monorok`:

1. **Full physical keyboard `KeyCode` coverage (`monorok-input`, `monorok-platform`):**
   - *Pass 1 bridge:* `KeyCode` covers `WASD`, `QE`, `F`, `Space`, `ShiftLeft`, `ControlLeft` and
     `Escape`; remaining hotkeys (`1`–`6`, `I`, `P`, `R`, `L`, `G`, `F5`, `F9`, `` ` ``) are
     decoded from `InputEvent::TextInput(char)` in `keys.rs`.
   - *Pass 2+ upstream:* add full physical scan/virtual-key variants (`KeyA`–`KeyZ`,
     `Digit0`–`Digit9`, `F1`–`F12`, `Arrow*`, `Tab`, `Enter`, `Backspace`, `Backquote`, numpad) in
     `monorok-input` and `win32_window.rs` so press/hold/release and consola history (`ArrowUp` /
     `ArrowDown`) work natively without character translation.
2. **Native mipmapped GPU `BC1`–`BC7` & cubemap textures + in-place video sub-uploads (`monorok-rhi-vk`, `monorok`):**
   - *Pass 1 bridge:* `.ntex` 3D diffuse textures decode with sRGB-to-linear conversion (`textures.rs`,
     `MAX_SCENE_TEXTURE_SIDE = 256` matching `gPbrAtlas`'s `256x256` `R8G8B8A8_UNORM` tiles), while UI
     sprites stay un-linearized at up to `4096` and pre-warm into low descriptor slots (`< 110`) ahead
     of 3D textures within `MAX_ATLAS_TEXTURES = 508` (`< 512` `vk_ui` descriptor array limit), while
     live `.ogm` frame uploads run on menu screens without rebuilding heavy 3D level `BLAS`es.
   - *Pass 2+ upstream:* upload converted `.ntex` `BC1`–`BC7` mip chains and cubemaps directly to
     bindless `VK_FORMAT_BC*_SRGB_BLOCK` / `UNORM_BLOCK` `VkImage` descriptors in `monorok-rhi-vk`
     (plus an `update_rgba8_texture` tile sub-upload path that does not bump `topology_generation` for
     in-level `.ogm` videos), bypassing the `256x256` `RGBA8` tile packer for `2K`–`4K` world
     textures, UI atlases and skyboxes.
3. **Custom Slang surface, sky, post-process, and blend-mode hooks (`monorok-rhi-vk`, `monorok-ui`):**
   - *Pass 1 bridge:* terrain uses base diffuse + roughness; sky/weather maps to
     `SceneEnvironment`; `.ppe` effectors map onto EV100/bloom/chromatic-aberration/grain/vignette;
     `game_ui.rs` analytically clips `DrawQuad`s against `quad.scissor` before pushing to
     `SpriteBatcher` with painter's order encoded into `Sprite::layer`.
   - *Pass 2+ upstream:* add Slang shader hooks for X-Ray's 4-layer `R/G/B/A`-masked terrain detail
     splatting, `sky2` dual-cubemap + scrolling cloud layer blending, exact `.ppe`
     double-vision/greyscale/color-matrix post-processing, hardware per-batch scissor rects +
     additive/multiply blend modes on `SpriteBatcher`, and `MATERIAL_MODULATE` + depth-biased
     3D wallmark decals.
4. **GPU skeletal skinning palettes, batched `BLAS` refits, & GPU compute particles (`monorok-rhi-vk`, `monorok-render`):**
   - *Pass 1 bridge:* `models.rs` skins vertices on the CPU into per-instance deformable `BLAS`
     meshes (with view-cone/distance LOD, a `4`-part per-frame NPC refit cap, `30–45 Hz` HUD weapon
     skinning alongside full-rate camera `Transform` sync, and hidden weapon-addon culling); `grass.rs`,
     `particles.rs`, and `bullets.rs` pre-allocate fixed-capacity deformable pools
     (`VK_BUILD_ACCELERATION_STRUCTURE_MODE_UPDATE_KHR`) + immutable pre-warmed sprite/decal materials,
     and `main.rs` pre-warms UI atlases, inventory weapons, initial A-Life creatures, and dropped items
     before Frame 0 so `topology_generation` never stalls gameplay or gunfights.
   - *Pass 2+ upstream:* record all dirty deformable `BLAS` refits into the frame's main async ring
     command buffer (without per-mesh `vkAllocateMemory` / `vkQueueWaitIdle`), set per-mesh
     `VK_GEOMETRY_OPAQUE_BIT_KHR` based on material `alpha_cutoff` rather than global `all_opaque`,
     wire `gpu_skinning.slang` per-instance bone matrix palettes so many stalkers share one static
     mesh, add per-vertex RGBA color attributes to `RuntimeMeshAsset`, and hook
     `noolith_data::particles_gpu` / `noolith_game::particles::GpuParticles` into a Monorok compute pass.
5. **Cross-platform Linux windowing & headless CPU Vulkan (`lavapipe`) screenshots (`monorok-platform`, `monorok-rhi-vk`):**
   - *Pass 1 bridge:* Linux CI runs `cargo clippy`, `cargo fmt --check`, and `Engine::run_headless`
     tests; Windows CI compiles and tests the full Win32 + Vulkan 1.3 target.
   - *Pass 2+ upstream:* add X11/Wayland surface creation (and headless off-screen Vulkan render
     readback without `Win32Window`) in `monorok-platform` and enable `vk_aaaa` /
     `vk_persistent_rt` on Linux so CI can capture `lavapipe` regression screenshots on Ubuntu.
6. **Sub-allocated BLAS memory, expanded TLAS instance rings, and camera-relative culling (`monorok-rhi-vk`, `monorok-ecs`):**
   - *Pass 1 bridge:* `level.rs` merges static `scene.pieces` by `(look, prop, sector)` into at most
     `260` world-space chunked `RuntimeMeshAsset`s (`MAX_STORE_MESHES = 520` with `16` slots reserved
     for HUD weapons), registers standalone static `template_meshes` for all placed `physic_models`,
     and overrides `RenderCullAndSortSystem`'s origin-centric `150 m` cull with camera-relative `315 m`
     distance + `level.hom` occlusion culling.
   - *Pass 2+ upstream:* drop the previous `VulkanAaaaPipeline` before allocating its replacement in
     `WindowedPersistentGpuCache`, sub-allocate BLAS vertex/index/AS buffers from
     `GpuHeapSubAllocator` in `vk_persistent_rt.rs`, raise `MAX_RING_INSTANCES`, and pass
     `SceneEnvironment::camera_eye` + frustum planes into `RenderCullAndSortSystem`.
7. **Shading vs. SVGF geometric normals, shadow-caster ray masks, and >6-light ReSTIR DI (`monorok-rhi-vk`, `shaders/aaaa_pbr_gi_post.slang`):**
   - *Pass 1 bridge:* `lamps.rs` dynamically mounts `PointLight` / `SpotLight` components on the top
     `ACTIVE_LIGHT_BUDGET = 6` lights by eye irradiance (calibrated to Monorok's direct `I / (d^2 + 0.25)`
     attenuation with `cast_shadows = false` so lights embedded inside static/prop lantern cages never
     self-occlude) so `aaaa_pbr_gi_post.slang` always takes its deterministic `lightCount <= 6`
     per-pixel path; `environment.rs` uses `AgxNeutral` 16.5-stop tonemapping with manual `EV100`
     (avoiding histogram auto-exposure indoor blowout) and maps rainy weather to `OvercastFog` while
     `materials.rs` keeps geometric normals smooth for SVGF.
   - *Pass 2+ upstream:* store unperturbed geometric normals in the G-buffer for SVGF edge-stopping
     while shading with UV-tangent normal maps, honour `Renderable::cast_shadows` via `VkAsInstanceKHR`
     visibility masks so lamp bulb/cage meshes never shadow their own light, gate rain wetness by
     upward sky shadow rays, and add spatiotemporal ReSTIR DI reservoir reuse for `lightCount > 6`.
8. **WASAPI ring pre-buffering, live `AudioEmitter::gain_db` sync, and voice-pool sizing (`monorok-audio`, `monorok-platform`, `monorok`):**
   - *Pass 1 bridge:* `sound.rs` culls looping `level.snd_static` and anomaly emitters to the top
     `MAX_ACTIVE_LOOP_EMITTERS = 10` audible sources (preventing 200+ map-wide loops from thrashing
     `SpatialAudioGraph`'s 32-voice pool), mixes split `_l.ogg` / `_r.ogg` tracks, and keeps a subtle
     listener-centered `ReverbZone3D` active outdoors to suppress metallic tunnel slapback defaults.
   - *Pass 2+ upstream:* expand `SpscSampleRing` capacity with a `40 ms` pre-fill cushion (decoupled
     from `50 ms` frame clamps), sync `AudioEmitter::gain_db` every frame in `LiveAudioBridge`,
     require strict `>` priority when stealing voices in `SpatialAudioGraph::spawn_voice`, and add
     native stereo clip playback for 2D music and UI streams.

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
