# Noolith's core in Rust

The game in Rust: the core, ported from the C++ core, and the Bevy front end. The plan, the rules of the port and what is done
are in [`docs/RUST_REWRITE.md`](../docs/RUST_REWRITE.md).

| Crate | What |
|---|---|
| `noolith-data` | X-Ray's formats and game rules: the port of `Converter/NoolithData`. The standard library, [`rustb-vorbis`](https://github.com/OctoKeights/rustb-vorbis) (the Ogg Vorbis decoder) and [`rustbcx`](https://github.com/OctoKeights/rustbcx) (texture block compression, which the texture enhancer needs: the port of bc7enc_rdo, the C++ library in `Converter/NoolithData/third_party`), both Sam's own ports and both downloaded by cargo on the first build; and `ogg-rs` and `theora-rs` below, for the videos; nothing else |
| `ogg-rs` | The Ogg container: the port of libogg, the C library the C++ reads the games' videos with. A working name; it is to move to a repository of its own, as the two above did |
| `theora-rs` | The Theora video decoder: the port of libtheora's decoder, the other C library the videos need, on `ogg-rs`. A working name too, and to move the same way |
| `noolith-converter` | The converter's command line (`NoolithConverter`): finds the installed games, lists, checks and unpacks their files, and converts an install. The port of `Converter/NoolithConverter`, with the same commands, output and exit codes |
| `noolith-script` | The script engine: LuaJIT through its C interface. Needs `NOOLITH_LUAJIT_LIB_DIR` (the folder with LuaJIT's static library); builds empty without it |
| `noolith-parity` | Prints what the Rust port makes of a game file, to compare with the C++ (`parity.sh`) |
| `noolith-game` | What Unreal's Noolith module did in plain C++, for the Bevy front end: the game shell (progress, settings, installs and converting, the converted games and levels), then more as the port goes on. The standard library and `noolith-data` only |
| `noolith-ffi` | The C interface Unreal was to use (stage 7, stopped): its logic moves into the crates above as the Bevy port needs it, then it goes |
| `noolith-bevy` | The game: Bevy draws and plays what the core works out. A workspace of its own, since Bevy comes from crates.io ([`docs/BEVY_FRONT_END.md`](../docs/BEVY_FRONT_END.md)) |

```
cargo test
./parity.sh <C++ build folder> <game folder>...
```
