# noolith-ffi

The game core's C interface: what Unreal links to reach the Rust core. It is a static library
(`noolith_ffi.lib` on Windows, `libnoolith_ffi.a` elsewhere) with one header,
[`include/noolith.h`](include/noolith.h).

The interface is plain C, so any front end can use it:

- functions named `noolith_<part>_<what>` over opaque handles, each given back with its `_free`;
- text as bytes (`NoolithStr`), the way the games have it, with Unreal turning it into its own
  strings;
- a failure reported by the return value, with `noolith_last_error()` saying why;
- the host's side (files, the log, sounds and the like) as tables of function pointers.

The library calls LuaJIT (OpenXRay's fork, for the script engine) and doesn't carry it, so a
program linking the library links LuaJIT too; in the game, the NoolithScript module compiles
LuaJIT and exports its API. The header's opening comment has the details. Parts are added one at a time as the Unreal
modules move onto them; the order is in [docs/RUST_REWRITE.md](../../docs/RUST_REWRITE.md)
("Stage 7: the C interface"). So far: `Ini`, X-Ray's config reader; the script engine
(`NoolithEngine`, with the host table it asks the front end through); the player's game
(`NoolithGame`: the actor, the weapon and its hands, the UI's input and draw list, the items
lying in the levels); the game materials, bullets and the conditions of people and monsters;
videos and saved games; sounds and their reverb; a level's details (grass and the like); light animations; textures (an .ntex decoded); a level's spawn and static particles; the game graph; anomalies and other zones; particle effects played on the CPU, and the bookkeeping of those played on the graphics card; the weather; and the converter (the games' installs, converting one, the state of converted data) (a game's weathers, ambient sounds and clock, and the
weather blended through the day).

## Building

```sh
cargo build --release -p noolith-ffi
```

The Unreal module `Source/NoolithFfi` runs this itself before the game is compiled, so Rust
(through [rustup](https://rustup.rs), with the MSVC toolchain on Windows) has to be installed
where the game is built.

## Testing

```sh
cargo test --release -p noolith-ffi
```

The tests build the C and C++ programs in `tests/c` with the system's compiler against the
library and LuaJIT (`NOOLITH_LUAJIT_LIB_DIR`, as for the script engine's own tests), and check
that what comes through the interface is what the Rust gives directly. With
`NOOLITH_FFI_GAMES` set to a folder of converted games (several joined with `:`), every
config, video and weather in them (and one sound in a hundred) is read both ways and compared too, and so are the games' materials,
a bullet and a person's condition; with `NOOLITH_FFI_INSTALLS` set to install folders (joined with `;`), each one's text is converted both ways and the folders compared; with `NOOLITH_FFI_HARNESS` set to
`<converted game folder>=<level>` pairs (joined with `;`), the script harness written again
over the interface (`tests/c/harness.cpp`) is run beside the Rust one
(`cargo build --release -p noolith-script` first) and their outputs compared.
