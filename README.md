# Noolith

A non-commercial remake of the S.T.A.L.K.E.R. trilogy (Shadow of Chernobyl, Clear Sky and Call
of Pripyat) and of S.T.A.L.K.E.R. Anomaly, written in Rust on the
[Monorok Engine](https://github.com/OctoKeights/Monorok) with real-time Vulkan 1.3 ray-traced
lighting and zero crates.io dependencies.

- **No game assets are included.** Noolith converts them from your own copy of the games.
- It builds on code from [OpenXRay](https://github.com/OpenXRay/xray-16), used under GSC Game
  World's [EULA](https://www.gsc-game.com/eula/) and
  [Fan Content Guidelines](https://www.gsc-game.com/guidelines/).
- Noolith is not affiliated with GSC Game World, and it is not for sale.

## Status

*As of 28 November 2026.* Noolith runs all three original games and S.T.A.L.K.E.R. Anomaly on
Monorok in a unified, zero-crates.io Rust workspace (`Rust/`).

**The core** (`noolith-data`, `noolith-game`, `noolith-script`, `noolith-converter`) reads the
games and runs their rules: the archive/texture/mesh/level converter, configs, weather, GPU and
CPU particles, items, weapons, ballistics, anomalies, trade, tasks, dialogs, X-Ray's UI windows,
and the LuaJIT script engine running the games' own Lua scripts with the A-Life simulation.

**The front end** (`Rust/noolith-monorok`, documented in [docs/MONOROK_FRONT_END.md](docs/MONOROK_FRONT_END.md))
draws and simulates what the core works out on Monorok: Vulkan 1.3 ray-traced direct + ReSTIR GI
lighting, native `BC1`–`BC7` `2K`–`4K` bindless texture streaming, 7-pass Slang GPU compute
particles, zero-readback GPU skeletal skinning, Jolt rigid-body & virtual-character physics,
48 kHz spatial 3D audio with FDN reverb, `1024x768` HUD/PDA/inventory/dialog UI, and `.ogm`
Theora video playback.

## Getting started

**You will need:**

- Windows 10/11 or Linux (X11), and a Vulkan 1.3 GPU with hardware ray tracing (`VK_KHR_ray_query`).
- [Rust](https://rustup.rs) 1.100 or later (with Visual Studio C++ build tools on Windows).
- A copy of one or more of the games.

**To build and run**, from `Rust`:

```sh
cargo run --release -p noolith-monorok
```

In Noolith's menu, convert a game under **Install games**, then choose a level under **Play**.

## Repository layout

| Path | Contents |
|---|---|
| `Rust/noolith-monorok` | The game on Monorok: Vulkan 1.3 ray tracing, Jolt physics, spatial audio, UI |
| `Rust/noolith-data` | The core: X-Ray's formats, configs and rules, the converter's steps and the UI's windows |
| `Rust/noolith-game` | Game logic for the front end: settings, installs, level state, player movement, bullets, health and sound |
| `Rust/noolith-script` | The script engine: LuaJIT running the games' scripts as X-Ray does, with the A-Life simulation |
| `Rust/noolith-converter` | The converter as a command-line program (`NoolithConverter`) |
| `Rust/noolith-parity` | Deterministic format & config dump tool (`NoolithParityDump`) |
| `Rust/test-videos` | Test videos for the video decoder checks |
| `ThirdParty/LuaJIT` | OpenXRay's LuaJIT fork for Windows MSVC builds |
| `ConvertedData` | Converted game data (created locally, never committed) |

Several parts are separate crates of their own, ported from C and C++ libraries:
[Monorok](https://github.com/OctoKeights/Monorok) (engine),
[rustb-vorbis](https://github.com/OctoKeights/rustb-vorbis) (Ogg Vorbis),
[rustbcx](https://github.com/OctoKeights/rustbcx) (texture compression),
[ogg_nrp](https://github.com/OctoKeights/ogg_nrp) and
[theora_nrp](https://github.com/OctoKeights/theora_nrp) (the games' videos).

## Documentation

- [docs/MONOROK_FRONT_END.md](docs/MONOROK_FRONT_END.md): the Monorok front end's architecture,
  module map, engine capabilities, and how to build and run the game.
- [docs/RUST_REWRITE.md](docs/RUST_REWRITE.md): the core's port from C++ to Rust, and how each
  stage was verified.
- [docs/PLAYTHROUGH_GAPS.md](docs/PLAYTHROUGH_GAPS.md): playthrough notes across the trilogy.
- [ROADMAP.md](ROADMAP.md): historical decisions and milestones.
- [CLAUDE.md](CLAUDE.md): the rules for working on the repository.

## Acknowledgements

Noolith would not exist without GSC Game World's games, the OpenXRay project, and the authors of
the libraries it ports or uses: the Xiph.Org Foundation (libogg, libtheora), Sean Barrett
(stb_vorbis), Rich Geldreich (bc7enc_rdo), and Mike Pall (LuaJIT).
