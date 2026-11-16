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

The header's opening comment has the details. Parts are added one at a time as the Unreal
modules move onto them; the order is in [docs/RUST_REWRITE.md](../../docs/RUST_REWRITE.md)
("Stage 7: the C interface"). So far: `Ini`, X-Ray's config reader.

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
library and check that what comes through the interface is what the Rust gives directly. With
`NOOLITH_FFI_GAMES` set to a folder of converted games (several joined with `:`), every
config in them is read both ways and compared too.
