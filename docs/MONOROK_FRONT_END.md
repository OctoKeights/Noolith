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
| `keys.rs` | `keys.rs` | All 100 physical Monorok `KeyCode`s and 5 `MouseButton`s -> X-Ray DirectInput `DIK_*` codes |
| `log.rs` | Bevy `tracing` macros | Timestamped, level-filtered (`NOOLITH_LOG` / `RUST_LOG`) `log_error!`, `log_warn!`, `log_info!`, `log_debug!`, `log_trace!` |
| `shell.rs` | `NoolithSettings`, `NoolithConversion`, `shell.rs` | `Settings.ini`, background game conversion subprocess, `Progress`, `LoadTimes`, on-screen status lines |
| `ui.rs` | `ui.rs` | Immediate-style `UiDriver` over Monorok's `UiTree` & `SpriteBatcher` (buttons, sliders, scroll lists, text input) |
| `menu.rs`, `game_menu.rs`, `loading.rs` | `NoolithMenuGameMode`, `NoolithLevelMenu`, `NoolithLoadingScreen` | Launcher (`Play`, `Install`, `Settings`, `Quit`), in-level settings overlay, background `LevelScene` loader & fade-in |
| `console.rs` | `NoolithDebugHUD`, `NoolithTestBootstrap`, `console.rs` | Interactive `` ` `` console, `ArrowUp`/`ArrowDown` history, Tab completion, `noolith.*` commands/settings, `ShownTexture` preview |
| `test_run.rs`, `benchmark.rs` | `test_run.rs`, `benchmark.rs` | `--screenshot`, `noolith.Shot`, unattended `noolith.Test` level sequences, `--benchmark` frame timing |
| `textures.rs`, `materials.rs` | `NoolithTextureLoader`, `NoolithMaterialBuilder` | `.ntex` -> linear/sRGB `RGBA8` mip-seek decode (`1,008`-tile budget), `*_bump` + `*_bump#` normal maps, 4-layer terrain splats + triplanar cliffs, `RuntimeMaterialDesc` optical lobes |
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

## Engine integration & remaining upstream roadmap

`noolith-monorok` currently pins Monorok `aae2333`, which moved the core RHI, material, input, and
audio capabilities upstream into `OctoKeights/Monorok`:

1. **Completed upstream in Monorok (`aae2333`):**
   - **Zero-stall inline GPU ring updates (`monorok-rhi-vk`, `monorok`):** deformable `BLAS` refits
     (`queue_deformable_blas_refit`) and dirty PBR/video `.ogm` atlas tile sub-uploads
     (`queue_pbr_atlas_tile_update`) record directly into `VulkanAaaaPipeline`'s per-frame ring
     command buffer using persistent host-visible upload + BDA scratch buffers (`0` per-frame
     `vkAllocateMemory` / `vkQueueWaitIdle` stalls, `0` `topology_generation` rebuilds for `.ogm`
     menu and tutorial videos).
   - **Expanded `8192x8192` PBR/UI atlas & peak-memory teardown (`monorok`):** `WindowedPersistentGpuCache`
     drops the previous `VulkanAaaaPipeline` before allocating its replacement, caps `tile_px` cleanly
     within `8192x8192` (`32x32 = 1,024` `256x256` tiles -> `MAX_ATLAS_TEXTURES = 1_008`), and raises
     `MAX_RING_INSTANCES` to `8,192`.
   - **Per-mesh `VK_GEOMETRY_OPAQUE_BIT_KHR` & shadow ray masks (`monorok-rhi-vk`, `aaaa_pbr_gi_post.slang`):**
     opaque geometries skip shader RayQuery alpha loops in hardware while masked foliage/fences
     stay non-opaque, and `Renderable::cast_shadows` sets `VkAsInstanceKHR` visibility masks (`0x03`
     vs `0x01`) so HUD weapons, wallmarks, particles, and lamp cages never cast self-occluding shadows.
   - **4-channel terrain splatting & SVGF-safe normal mapping (`aaaa_pbr_gi_post.slang`, `materials.rs`):**
     `evalTerrainSplatAlbedo` blends X-Ray's `R/G/B/A`-masked detail textures (`2 * gamma(base) * detail`)
     with `pow(abs(nGeom), 6)` triplanar cliff projection, while `Surface` materials shade direct sun,
     punctual lamps, GI, and reflections with reconstructed UV-tangent `*_bump` + `*_bump#` normal maps
     (`nWorld`) while writing smooth geometric normals (`nGeom`) into the G-buffer and SHARC octants
     for speckle-free SVGF denoising.
   - **Complete 100-key physical `KeyCode`s & 5-button mouse (`monorok-input`, `monorok-platform`):**
     Win32 scan/extended virtual-key translation (`KeyA`–`KeyZ`, `Digit0`–`Digit9`, `F1`–`F12`,
     `Numpad*`, `Arrow*`, Left/Right `Shift`/`Ctrl`/`Alt`, punctuation, `WM_XBUTTONDOWN` `MOUSE4`/`MOUSE5`,
     and `WM_KILLFOCUS` release), powering all X-Ray `DIK_*` bindings plus `ArrowUp`/`ArrowDown`
     console command history.
   - **Pre-buffered WASAPI & live spatial voice sync (`monorok-audio`, `monorok-platform`, `monorok`):**
     `16,384`-sample lock-free ring with a `40 ms` initial pre-fill cushion, strict `<=` priority
     guard against equal-priority voice thrashing, and per-frame `emitter.gain_db` + `attenuation` +
     stolen-slot recovery in `LiveAudioBridge`.
2. **Future upstream enhancements (`OctoKeights/Monorok`):**
   - **Native `BC1`–`BC7` bindless `VkImage` mip chains & `sky2` cubemaps:** upload full `2K`–`4K`
     `.ntex` block-compressed mip chains and dual-cubemap + scrolling cloud skyboxes directly to
     bindless Vulkan descriptors without `256x256` `RGBA8` tile unpacking.
   - **GPU skeletal bone-palette skinning & GPU compute particles:** bind `gpu_skinning.slang`
     per-instance bone palettes so many stalkers share one static mesh, add per-vertex RGBA color
     attributes, and hook `noolith_data::particles_gpu` into a Monorok compute pass.
   - **Exact `.ppe` color-matrix / double-vision post-processing & >6-light ReSTIR DI:** add custom
     post-process uniforms, hardware per-batch UI blend modes, upward sky-ray wetness gating, and
     spatiotemporal ReSTIR DI reservoirs when `lightCount > 6`.
   - **Linux windowing & headless `lavapipe` Vulkan readback:** add X11/Wayland + off-screen Vulkan
     screenshot capture on Ubuntu CI without `Win32Window`.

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
