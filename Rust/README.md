# Noolith in Rust

The game's code: the core, ported from the C++ core in `Converter/`, and the Bevy front end.
How the port is done and checked is in [docs/RUST_REWRITE.md](../docs/RUST_REWRITE.md); the
front end's plan is in [docs/BEVY_FRONT_END.md](../docs/BEVY_FRONT_END.md).

| Crate | Purpose |
|---|---|
| `noolith-data` | X-Ray's formats, configs and game rules: the port of `Converter/NoolithData` |
| `noolith-game` | The game's own logic for the front end: settings and installs, the level's contents, the player's movement, bullets, health and the scripts' sounds |
| `noolith-script` | The script engine: LuaJIT running the games' Lua scripts, with the A-Life simulation |
| `noolith-converter` | The converter's command line (`NoolithConverter`), with the C++ one's commands, output and exit codes |
| `noolith-parity` | Prints what the Rust makes of a game file, to compare with the C++ (`parity.sh`) |
| `noolith-ffi` | The C interface built for the Unreal version; its logic is moving into the crates above, and it will then be removed |
| `noolith-bevy` | The game itself, on Bevy: a workspace of its own, as Bevy comes from crates.io |

`noolith-data` uses no third-party crates: only the standard library and these ports, each in
a repository of its own and fetched by Cargo on the first build:

| Crate | A port of |
|---|---|
| [rustb-vorbis](https://github.com/OctoKeights/rustb-vorbis) | stb_vorbis, the Ogg Vorbis decoder |
| [rustbcx](https://github.com/OctoKeights/rustbcx) | bc7enc_rdo, texture block compression |
| [theora_nrp](https://github.com/OctoKeights/theora_nrp) | libtheora's decoder, for the games' videos |
| [ogg_nrp](https://github.com/OctoKeights/ogg_nrp) | libogg, the container under it |

## Building and checking

From this folder:

```
cargo test
./parity.sh <C++ build folder> <game folder>...
```

`noolith-script` needs LuaJIT: set `NOOLITH_LUAJIT_LIB_DIR` to the folder with its static
library, or it builds without the engine. The game (`noolith-bevy`) builds LuaJIT itself on
Windows; run Cargo from its folder for it.
