# Noolith's core in Rust

The Rust rewrite of the game core, in progress. The plan, the rules of the port and what is done
are in [`docs/RUST_REWRITE.md`](../docs/RUST_REWRITE.md).

| Crate | What |
|---|---|
| `noolith-data` | X-Ray's formats and game rules: the port of `Converter/NoolithData`. The standard library, [`rustb-vorbis`](https://github.com/OctoKeights/rustb-vorbis) (the Ogg Vorbis decoder, downloaded by cargo on the first build) and `bc7enc-rdo` only |
| `bc7enc-rdo` | Texture block compression (BC1 to BC5 and BC7), which the converter's texture enhancer needs: a port of Richard Geldreich's bc7enc_rdo, the C++ library in `Converter/NoolithData/third_party`. All three of its parts are ported (`bc7decomp`, `rgbcx`, `bc7enc`); it is to become a crate in a repository of its own, as `rustb-vorbis` did. `compare/compare.sh` checks it against the C++ |
| `bc7e` | A BC7 encoder that uses all eight modes: a port of Binomial's `bc7e.ispc` (Apache 2.0, so a crate of its own with its own licence). Nothing in Noolith uses it yet: the converter stays on `bc7enc-rdo`'s encoder while the C++ is the reference. `compare/compare.sh` checks it against the ISPC original, built the strict way |
| `noolith-script` | The script engine: LuaJIT through its C interface. Needs `NOOLITH_LUAJIT_LIB_DIR` (the folder with LuaJIT's static library); builds empty without it |
| `noolith-parity` | Prints what the Rust port makes of a game file, to compare with the C++ (`parity.sh`) |

```
cargo test
./parity.sh <C++ build folder> <game folder>...
```
