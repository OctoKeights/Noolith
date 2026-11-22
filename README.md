# Noolith

A non-commercial remake of the S.T.A.L.K.E.R. trilogy (Shadow of Chernobyl, Clear Sky and Call
of Pripyat) and of S.T.A.L.K.E.R. Anomaly, written in Rust on [Bevy](https://bevy.org) and lit
by Bevy's real-time path tracer, Solari.

- **No game assets are included.** Noolith converts them from your own copy of the games.
- It builds on code from [OpenXRay](https://github.com/OpenXRay/xray-16), used under GSC Game
  World's [EULA](https://www.gsc-game.com/eula/) and
  [Fan Content Guidelines](https://www.gsc-game.com/guidelines/).
- Noolith is not affiliated with GSC Game World, and it is not for sale.

## Status

*As of 22 November 2026.* Noolith is in active development and is not yet playable from start
to finish.

**The core** (`Rust/`) reads the games and runs their rules. It is a port of the original C++
core, checked against it on the games' own files, and covers the converter, configs, weather,
particles, items, weapons, combat, anomalies, trade, tasks, dialogs, X-Ray's UI windows, and the
script engine running the games' own Lua scripts with the A-Life simulation.

**The front end** (`Rust/noolith-bevy`) draws and plays what the core works out. Noolith was an
Unreal Engine project until 19 November 2026; everything the Unreal version did is being ported
to Bevy in stages ([plan](docs/BEVY_FRONT_END.md)):

| Stage | State |
|---|---|
| 1. The game shell: menu, converting games, loading, settings | Done |
| 2. The level: materials, lamps, grass, weather and sky, collision | Mostly done |
| 3. Models, animation and physics | Mostly done |
| 4. The player: movement, torch, hands and weapons, items, bullets | Mostly done |
| 5. Sound: 3D sounds, footsteps, ambience, reverb | Done |
| 6. The game: scripts, A-Life people and monsters, health, anomalies | Mostly done |
| 7. The games' own UI: menus, HUD, PDA, inventory, talk, trade | Next |
| 8. Particles | To come |
| 9. Tools: console, unattended test runs | To come |

"Mostly done" means the stage works, with smaller items left; the plan lists them.

What remains after the port, game by game, is in [PLAYTHROUGH_GAPS](docs/PLAYTHROUGH_GAPS.md).

## Getting started

**You will need:**

- Windows 10 or 11, and a GPU with hardware ray tracing (an NVIDIA RTX card, for example).
  Without one, the `--raster` option draws with conventional lighting.
- [Rust](https://rustup.rs) 1.100 or later, with the MSVC toolchain and Visual Studio's C++
  build tools.
- A copy of one or more of the games.

**To build and run**, from `Rust\noolith-bevy`:

```
cargo run --release
```

The first build takes several minutes. In Noolith's menu, convert a game under **Install
games**, then choose a level under **Play**.

**For the best picture**, build with NVIDIA's DLSS Ray Reconstruction, which denoises the path
tracing (setup in [the plan](docs/BEVY_FRONT_END.md#dlss-ray-reconstruction)):

```
cargo run --release --features dlss
```

Without it, temporal anti-aliasing smooths most of the grain instead. The controls, settings and
command-line options are described in [Running it](docs/BEVY_FRONT_END.md#running-it).

## Repository layout

| Path | Contents |
|---|---|
| `Rust/noolith-bevy` | The game: Bevy draws and plays what the core works out |
| `Rust/noolith-data` | The core: X-Ray's formats, configs and rules, the converter's steps and the UI's windows |
| `Rust/noolith-game` | The game's own logic for the front end: settings, installs, the level's contents, the player's movement, bullets, health and sound |
| `Rust/noolith-script` | The script engine: LuaJIT running the games' scripts as X-Ray does, with the A-Life simulation |
| `Rust/noolith-converter` | The converter as a command-line program (`NoolithConverter`) |
| `Rust/noolith-parity`, `Rust/parity.sh` | The checks of the Rust against the C++ |
| `Rust/noolith-ffi` | The C interface built for the Unreal version; being retired |
| `Rust/test-videos` | Test videos for the video decoder checks |
| `Converter` | The original C++ core, kept as the reference the Rust is checked against |
| `ThirdParty` | LuaJIT and luabind (OpenXRay's forks), and the prebuilt Ogg and Theora libraries the C++ uses |
| `ConvertedData` | Converted game data (created locally, never committed) |

Several parts are separate crates of their own, ported from C and C++ libraries:
[rustb-vorbis](https://github.com/OctoKeights/rustb-vorbis) (Ogg Vorbis),
[rustbcx](https://github.com/OctoKeights/rustbcx) (texture compression),
[ogg_nrp](https://github.com/OctoKeights/ogg_nrp) and
[theora_nrp](https://github.com/OctoKeights/theora_nrp) (the games' videos).

## Documentation

- [docs/BEVY_FRONT_END.md](docs/BEVY_FRONT_END.md): the front end's plan, what each stage has
  done, and how to run the game.
- [docs/RUST_REWRITE.md](docs/RUST_REWRITE.md): the core's port from C++ to Rust, and how it is
  checked.
- [docs/PLAYTHROUGH_GAPS.md](docs/PLAYTHROUGH_GAPS.md): what a playthrough of each game still
  needs.
- [ROADMAP.md](ROADMAP.md): the main decisions and the order of the work.
- [CLAUDE.md](CLAUDE.md): the rules for working on the repository.

## Acknowledgements

Noolith would not exist without GSC Game World's games, the OpenXRay project, and the authors of
the libraries it ports or uses: the Xiph.Org Foundation (libogg, libtheora), Sean Barrett
(stb_vorbis), Rich Geldreich (bc7enc_rdo), Mike Pall (LuaJIT), and the Bevy and Avian
contributors.
