# The Bevy front end

Decided on 19 November 2026: Noolith gets a second front end, on [Bevy](https://bevy.org),
to take Unreal's place in time. The whole game would then be Rust, lit by Solari, Bevy's
real-time path tracer. Unreal stays the front end until Bevy does everything Unreal does for
the game.

The Rust rewrite (`docs/RUST_REWRITE.md`) doesn't change for it. The core has no engine types,
so it doesn't care which front end draws it. Unreal reaches it through the C interface
(`noolith-ffi`); Bevy, being Rust, uses the crates directly.

## Where it starts: a level viewer

`Rust/noolith-bevy` draws a converted level with a free camera to fly round it:

- **Reading:** it reads the level's `level.json`, its cells and trees (`.nmesh`) and their
  textures (`.ntex`) with `noolith-data`'s readers: `read_level_manifest`, `read_nmesh` and
  `read_ntex`. These are the Rust versions of what the Unreal loaders read, with the same
  checks and messages.
- **Building:** each mesh section becomes a Bevy mesh with its own material, converted to
  Bevy's space (`space.rs`).
- **Lighting:** the sun is the level's directional light. The sky is Bevy's atmosphere, which
  also lights the shadows. Solari path-traces the sunlight, the sky's light and the light
  bounced between surfaces.

The viewer is a Cargo workspace of its own, not a member of `Rust/`'s. Bevy comes from
crates.io and is large, and the Unreal build runs Cargo on the main workspace. That workspace
and its checks stay as they were. `noolith-data`'s rule of no third-party crates is unchanged:
Bevy belongs to the front end, not to the core.

`.github/workflows/bevy.yml` checks the viewer on every change to it or to `noolith-data`. It
runs `cargo fmt`, Clippy and the tests, then Clippy again with the DLSS code compiled in
(NVIDIA's SDK mocked). Only a machine with a ray-tracing GPU can run the viewer itself.

## Running it

You need the converted game (`ConvertedData/<game>_<edition>`, as the Unreal side converts
it) and a GPU with hardware ray tracing (an NVIDIA RTX card, for one). From a command prompt:

```
cd Rust\noolith-bevy
cargo run --release -- <path to ConvertedData\cop_original> zaton
```

The first build takes a while: Cargo builds Bevy. The level's name is its folder under
`levels`. Problems with the level, such as missing textures (drawn grey), are listed when it
starts.

Controls (Bevy's free camera):

- Hold the right mouse button and move the mouse to look round; `M` keeps the cursor grabbed.
- `W` `A` `S` `D` move; `E` goes up and `Q` down.
- Hold `Shift` to go faster; the scroll wheel changes the speed.

`--raster` draws with Bevy's ordinary lighting and shadow maps in place of Solari. Use it on
a GPU without ray tracing, or to compare the two.

### DLSS Ray Reconstruction

Bevy recommends NVIDIA's DLSS Ray Reconstruction to denoise Solari's lighting. It is the
viewer's `dlss` feature:

```
cargo run --release --features dlss -- <path to ConvertedData\cop_original> zaton
```

Building it needs three things (see https://github.com/bevyengine/dlss_wgpu):

- **The DLSS SDK:** NVIDIA's DLSS SDK, v310.9.1. Clone https://github.com/NVIDIA/DLSS at the
  tag `v310.9.1`, and set `DLSS_SDK` to the full path of the clone
  (`set DLSS_SDK=C:\SDKs\DLSS`). Its licence is NVIDIA's own.
- **The Vulkan SDK** (https://vulkan.lunarg.com), with `VULKAN_SDK` set, as its installer
  does.
- **clang**, which builds the SDK's bindings.

To run it, copy `nvngx_dlss.dll` and `nvngx_dlssd.dll` from
`%DLSS_SDK%\lib\Windows_x86_64\rel` into `target\release`, next to `noolith-bevy.exe`.

DLSS works through Vulkan only. If the viewer starts on DirectX 12 without DLSS, set
`WGPU_BACKEND=vulkan`.

## Spaces

- **Converted data:** the `.nmesh` files and `level.json` are in Unreal space: (z, x, y) of
  X-Ray's, in centimetres, left-handed.
- **Bevy:** right-handed, Y up, -Z forward, metres. A point of Unreal's becomes
  (y, z, -x) / 100, as `space.rs` converts it.
- **Triangles:** that is a mirror image, so each triangle's second and third index change
  places. The `.nmesh` keeps X-Ray's clockwise order, and Bevy draws counter-clockwise front
  faces.
- **Tangents:** each tangent's sign (its w) flips, so the bitangent points the same way.
- **Trees:** a tree's 3x4 instance matrix becomes P·A·Pᵀ, with P the conversion and A the
  matrix's 3x3 part, and its translation is converted as a point.

The tests in `space.rs` and `scene.rs` check each of these.

## What isn't drawn yet

Solari is still experimental, so some of what's missing is Bevy's and some is the viewer's.

**Solari's limits:**

- **Lights:** Solari lights the scene from directional lights, emissive surfaces and the
  environment (here the atmosphere's sky) only. It doesn't take point or spot lights yet,
  so X-Ray's lamps (in `level.json`) are left out.
- **Alpha:** Solari's materials have no alpha. Alpha-tested pieces (leaves, fences) and
  see-through ones (glass, water) are drawn and lit, but rays aren't traced against them, so
  they cast no shadows and bounce no light. Rays against them would see solid cards.
- **Materials:** Solari takes Bevy's `StandardMaterial` only. That rules out a custom
  material, such as one blending the terrain's detail textures, for anything it traces.

**The viewer's gaps:**

- **Baked light:** the level's lightmaps and vertex light aren't used. Solari lights
  everything itself.
- **Terrain:** it is drawn with its first texture only, with no detail textures.
- **Other textures:** there are no bump maps yet. Water and glass are plainly blended. Cube
  maps and volume textures aren't drawn.
- **Memory:** meshes are kept in both Bevy's main world and its render world, which doubles
  what they take.

## Next

1. Bump maps. X-Ray's `bump` and `bump#` textures become Bevy normal maps.
2. The terrain's detail textures, baked into one texture per cell, since Solari takes only
   `StandardMaterial`.
3. The weather: the sun's direction and colour, and the sky, from `noolith-data`'s weather
   rules rather than the level's baked sun.
4. X-Ray's lamps, once Solari has point and spot lights, or as emissive surfaces before then.
5. The game itself: the actor's start, the collision cells, objects and their models,
   particles, sound, the UI, and the core's game loop driving it all, as it drives Unreal now.
6. When Bevy does everything Unreal does for the game, Unreal and the C++ go.
