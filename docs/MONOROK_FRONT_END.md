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
| `grass.rs` | `NoolithGrass` | Background 16 m block streaming of `level.details` grass batches around the camera |
| `lamps.rs`, `torch.rs` | `NoolithLamp`, `NoolithTorch` | Ray-traced `PointLight` & `SpotLight` spawning, distance fade, shadow budget cap, head-mounted player `[torch_definition]` |
| `environment.rs` | `NoolithEnvironment`, `sky.rs`, `fog.rs`, `exposure.rs` | Weather & day-night cycle mapped onto `SceneEnvironment` sun, volumetric fog, wetness/snow/rain, ACES tonemap & EV100 |
| `models.rs` | `NoolithSkeletal`, `models.rs` | Async `RuntimeModels` loader, `Animator` skeletal poses, per-instance CPU skinning into deformable `BLAS` meshes |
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
2. **Native mipmapped GPU `BC1`–`BC7` & cubemap textures (`monorok-rhi-vk`, `monorok`):**
   - *Pass 1 bridge:* `.ntex` textures decode to `RGBA8` (`textures.rs`, `MAX_SCENE_TEXTURE_SIDE =
     512` for 3D atlas packing; full resolution up to `4096` for UI atlases).
   - *Pass 2+ upstream:* upload converted `.ntex` `BC1`–`BC7` mip chains and cubemaps directly to
     bindless `VkImage` descriptors in `monorok-rhi-vk`, bypassing the `256x256` `RGBA8` tile
     packer for `2K`–`4K` world textures, UI atlases and skyboxes.
3. **Custom Slang surface, sky, post-process, and blend-mode hooks (`monorok-rhi-vk`, `monorok-ui`):**
   - *Pass 1 bridge:* terrain uses base diffuse + roughness; sky/weather maps to
     `SceneEnvironment`; `.ppe` effectors map onto EV100/bloom/chromatic-aberration/grain/vignette;
     `game_ui.rs` analytically clips `DrawQuad`s against `quad.scissor` before pushing to
     `SpriteBatcher`.
   - *Pass 2+ upstream:* add Slang shader hooks for X-Ray's 4-layer `R/G/B/A`-masked terrain detail
     splatting, `sky2` dual-cubemap + scrolling cloud layer blending, exact `.ppe`
     double-vision/greyscale/color-matrix post-processing, hardware per-batch scissor rects +
     additive/multiply blend modes on `SpriteBatcher`, and `MATERIAL_MODULATE` + depth-biased
     3D wallmark decals.
4. **GPU skeletal skinning palettes & GPU compute particles (`monorok-rhi-vk`, `monorok-render`):**
   - *Pass 1 bridge:* `models.rs` skins vertices on the CPU into per-instance deformable `BLAS`
     meshes; `particles.rs` runs `ParticlePlayer` on the CPU and batches quads per `SpriteLook`
     (updating material tint/emissive per batch).
   - *Pass 2+ upstream:* wire `gpu_skinning.slang` per-instance bone matrix palettes so many
     stalkers share one static mesh, add per-vertex RGBA color attributes to `RuntimeMeshAsset`,
     and hook `noolith_data::particles_gpu` / `noolith_game::particles::GpuParticles` into a
     Monorok compute pass.
5. **Cross-platform Linux windowing & headless CPU Vulkan (`lavapipe`) screenshots (`monorok-platform`, `monorok-rhi-vk`):**
   - *Pass 1 bridge:* Linux CI runs `cargo clippy`, `cargo fmt --check`, and `Engine::run_headless`
     tests; Windows CI compiles and tests the full Win32 + Vulkan 1.3 target.
   - *Pass 2+ upstream:* add X11/Wayland surface creation (and headless off-screen Vulkan render
     readback without `Win32Window`) in `monorok-platform` and enable `vk_aaaa` /
     `vk_persistent_rt` on Linux so CI can capture `lavapipe` regression screenshots on Ubuntu.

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
