# Noolith

A non-commercial remake of the S.T.A.L.K.E.R. trilogy (Shadow of Chernobyl, Clear Sky, Call of
Pripyat) and of S.T.A.L.K.E.R. Anomaly, written in Rust on [Bevy](https://bevy.org), with
path-traced lighting (Bevy's Solari).

- Game assets are **not** included. Noolith converts them from the player's own copy of the
  games.
- Builds on code from [OpenXRay](https://github.com/OpenXRay/xray-16), used under GSC Game
  World's [EULA](https://www.gsc-game.com/eula/) and
  [Fan Content Guidelines](https://www.gsc-game.com/guidelines/).
- Not affiliated with GSC Game World. Not for sale.

## Where it stands (19 November 2026)

Noolith was an Unreal Engine 5.6 project until 19 November 2026, when Unreal was removed for
Bevy. Two parts stand at very different points:

- **The core (Rust, `Rust/`):** it reads the games and runs their rules, and is ported whole
  from the C++ core and checked against it on the games' own files. It covers:
  - the converter;
  - the configs, weather and particles;
  - items, weapons, combat, anomalies, trade, tasks and dialogs;
  - X-Ray's UI windows;
  - the script engine running the games' own Lua scripts, with the A-Life simulation.
- **The front end (Bevy, `Rust/noolith-bevy`):** it has Noolith's own menu, which finds and
  converts the installed games, and the loading screen. A level shows its geometry, trees and
  textures, props, weather and sky, lit by Solari, and the player walks it on its collision. Everything else the Unreal version drew and played is being ported to it:
  - the plan: [docs/BEVY_FRONT_END.md](docs/BEVY_FRONT_END.md);
  - the Unreal code, which stays on the branch `unreal-last`.

The Unreal version had most of the world (sky, weather, grass, lamps, sound, particles), the
player with the hands and weapons, the games' UI, and people and monsters from the A-Life
simulation. Its progress table is in this file on `unreal-last`.

More:

- [docs/BEVY_FRONT_END.md](docs/BEVY_FRONT_END.md): the Bevy port's plan and stages, and how
  to run the game.
- [docs/RUST_REWRITE.md](docs/RUST_REWRITE.md): the core's port from C++ to Rust, and its
  rules.
- [docs/PLAYTHROUGH_GAPS.md](docs/PLAYTHROUGH_GAPS.md): what a playthrough of each game still
  needs.
- [ROADMAP.md](ROADMAP.md): the decisions and the order of the work.

## Getting started

1. Install Rust with rustup (on Windows, the MSVC toolchain, with Visual Studio's C++ build
   tools).
2. Run the game. From a command prompt in `Rust\noolith-bevy`:

   ```
   cargo run --release
   ```

   The first build takes a while. It needs a GPU with hardware ray tracing; `--raster` draws
   without it.
3. In Noolith's menu, convert a game under Install games, then pick a level under Play.

More in [docs/BEVY_FRONT_END.md](docs/BEVY_FRONT_END.md), with the command line.

## Layout

| Path | What |
|---|---|
| `Rust/noolith-bevy` | The game: Bevy draws and plays what the core works out |
| `Rust/noolith-game` | What Unreal did in plain C++, for the front end: the game shell (settings, installs, converting, progress), then more as the port goes on |
| `Rust/noolith-data` | The core: X-Ray's formats, configs and game rules, the converter's steps, the UI's windows |
| `Rust/noolith-script` | The script engine: LuaJIT running the games' scripts as X-Ray does, with the A-Life simulation |
| `Rust/noolith-converter` | The converter program (`NoolithConverter`) |
| `Rust/test-videos` | The test videos of [theora_nrp](https://github.com/OctoKeights/theora_nrp) (the port of libtheora's decoder, for the games' videos), for the checks of the videos |
| `Rust/noolith-parity`, `Rust/parity.sh`, `Rust/parity-lua.sh` | The checks of the Rust against the C++ |
| `Rust/noolith-ffi` | The C interface Unreal was to use; its logic is moving into the core, then it goes |
| `Converter` | The C++ core, kept as the reference the Rust is compared with: `NoolithData`, the C++ converter and tests, the script harness, the C++ script engine (`ScriptCore`) |
| `ThirdParty` | LuaJIT and luabind (OpenXRay's forks), libtheora and libogg |
| `ConvertedData/` | Converted game data (git-ignored, never committed) |

The rules for working on the repository are in [CLAUDE.md](CLAUDE.md).
