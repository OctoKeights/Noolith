# Noolith's core in Rust

The Rust rewrite of the game core, in progress. The plan, the rules of the port and what is done
are in [`docs/RUST_REWRITE.md`](../docs/RUST_REWRITE.md).

| Crate | What |
|---|---|
| `noolith-data` | X-Ray's formats and game rules: the port of `Converter/NoolithData`. The standard library, [`rustb-vorbis`](https://github.com/OctoKeights/rustb-vorbis) (the Ogg Vorbis decoder, downloaded by cargo on the first build) and `bc7enc-rdo` only |
| `bc7enc-rdo` | Texture block compression (BC1 to BC5 and BC7), which the converter's texture enhancer needs: a port of Richard Geldreich's bc7enc_rdo, the C++ library in `Converter/NoolithData/third_party`, and of the `bc7e.ispc` that comes with it, under Apache 2.0. `bc7decomp`, `rgbcx` and `bc7enc` are what the converter uses; `bc7e` is the BC7 encoder of all eight modes, which nothing in Noolith uses yet (the converter stays on `bc7enc` while the C++ is the reference). It is to become a crate in a repository of its own, as `rustb-vorbis` did. `compare/compare.sh` checks it against the C++ and, with the ISPC compiler, against `bc7e.ispc` built the strict way |
| `noolith-script` | The script engine: LuaJIT through its C interface. Needs `NOOLITH_LUAJIT_LIB_DIR` (the folder with LuaJIT's static library); builds empty without it |
| `noolith-parity` | Prints what the Rust port makes of a game file, to compare with the C++ (`parity.sh`) |

```
cargo test
./parity.sh <C++ build folder> <game folder>...
```
