# Noolith's core in Rust

The Rust rewrite of the game core, in progress. The plan, the rules of the port and what is done
are in [`docs/RUST_REWRITE.md`](../docs/RUST_REWRITE.md).

| Crate | What |
|---|---|
| `noolith-data` | X-Ray's formats and game rules: the port of `Converter/NoolithData`. Standard library only |
| `noolith-parity` | Prints what the Rust port makes of a game file, to compare with the C++ (`parity.sh`) |

```
cargo test
./parity.sh <C++ build folder> <converted game folder>...
```
