# Idiomatic Rust

The port in `Rust/` was written close to the C++ it comes from, so that the two could be
compared line by line while it was made. Now that it is checked against the C++ on the games'
own data, its code no longer has to look like the C++: this pass makes it idiomatic Rust
throughout, as long as what it produces stays the same.

It follows Sam's Rust skill (the "rust" skill on his MCPmarket account: the conventions of the
Rust Book, the Rust API Guidelines and RFC 430), as Noolith's rules below adapt it.

## What stays fixed

- **What the code produces.** Every change still has to pass `cargo test`, `Rust/parity.sh` on
  all four games (no difference from the C++), and, for `ogg_nrp` and `theora_nrp`, their
  `compare/compare.sh` against the C libraries (in their own repositories) and parity.sh's
  `video`.
- **`noolith.h`.** The C interface Unreal links against does not change, so Unreal's C++
  needs no change and no new build. The Rust APIs between the crates may change freely, with
  the crates that use them changed in the same commit.
- **Where each module comes from.** A module's docs still name the C++ file (and the OpenXRay
  class or function) it is a port of, so that a difference found by the parity check can be
  traced, but its code is shaped as Rust, not as the C++.
- **The repository's rules** (`CLAUDE.md`): small commits, each pushed; nothing from the games;
  quiet logs; `#![forbid(unsafe_code)]` everywhere but `noolith-ffi` and `noolith-script`.

## Dependencies

Sam allows a few well-known crates where they do the job better than code of our own, such as
`thiserror` for error types and `rayon` for data parallelism. Cloud sessions can't reach
crates.io so far (package installs are off in the account's network settings), so until one
can, the code uses the standard library: error types written by hand (what `thiserror` would
generate) and `std::thread::scope`. When a crate goes in, the "no third-party crates" rule in
`CLAUDE.md` and `docs/RUST_REWRITE.md` changes with it.

## What idiomatic means here

1. **Errors.** Each crate has typed errors (an enum per area, implementing `Display` and
   `std::error::Error`, with `From` for the errors it wraps) in place of `Result<_, String>`,
   and `?` to pass them on. No `unwrap`, `expect` or `panic!` in library code but for an
   invariant the code itself guarantees, and then `expect` says what it is.
2. **Types.** Enums for closed sets that the C++ keeps as integers or flags (raw values stay at
   the edges: the files' formats, `noolith.h`, the scripts). Newtypes where two ids or units
   are easy to mix up. An enum or a small struct for a `bool` argument whose meaning isn't
   clear at the call.
3. **Ownership.** Borrow in arguments (`&str`, `&[T]`, `&Path`), no clones that are only there
   to satisfy the borrow checker, iterators in place of index loops, and lazy iterators until a
   collection is needed.
4. **API.** Methods where a function has a clear receiver; private fields where a type has
   invariants to keep (not as a rule for plain data); `Debug` on every public type, and
   `Clone`, `PartialEq`, `Default`, `From` and `Display` where they make sense; builders for
   types with many optional settings.
5. **Structure.** Small functions with one job, and the largest files (the UI's controls,
   windows and actor menu, the particles, the anomalies, the weapons) split into submodules
   where that makes them easier to follow.
6. **Unsafe.** Narrow `unsafe` blocks around the operations that need them, each with its
   `SAFETY:` comment (the move to the 2024 edition wrapped whole function bodies in
   `noolith-ffi` and `noolith-script`; this pass narrows them).
7. **Docs.** Rustdoc on every public item, with an example on each crate's main entry points
   (examples use `?`, not `unwrap`), and the comment style the crates already keep.
8. **Tooling.** `cargo fmt`, Clippy with no warnings (CI's is pinned to 1.100.0), `cargo test`.

## Order and process

Straight through, crate by crate, starting where the others depend:

1. `noolith-data`: the foundations (text, `cpp`, chunks, compression, archives, the virtual
   file system, configs, JSON, paths, installs), then the formats (textures, meshes, OGF,
   animations, levels, details, AI graphs, spawns, particles, weather, sounds, materials,
   light animations, video), the converter, the game rules (`game/`) and the UI (`ui/`).
2. `noolith-script`, then `noolith-ffi`, `noolith-converter` and `noolith-parity`.
3. `ogg_nrp` and `theora_nrp`, which went to repositories of their own (22 November 2026),
   as the other _nrp crates did, with their pedantic lints and documentation.

Each module, or small group of modules, is one commit: rewritten, its users updated, the tests
and Clippy clean, and the parity dumps that cover it unchanged; the full parity check runs at
the end of each group before it is pushed.

## Progress

A session that picks this up: please read the notes below the table first, then take the next
module named in it.


| Crate | State |
|---|---|
| All | On the 2024 edition (Nov 2026) |
| `noolith-data` | Done ([details](#noolith-data)) |
| `noolith-script` | Safety & re-entrancy hardened ([details](#noolith-script)); typed error & splitting pass open |
| `noolith-ffi` | Skipped (retires once `particles_gpu` moves in stage 8) |
| `noolith-converter` | |
| `noolith-parity` | |
| `ogg_nrp`, `theora_nrp` | Moved to their own repositories (22 Nov 2026): clippy's pedantic group and every public item documented there, their APIs still libogg's and libtheora's |

### `noolith-data`

No function of over a hundred lines and no `allow` is left in `noolith-data`.

- **Foundations:** `chunks` (a typed `ReadError`, one iterator over chunks), `compression`,
  `text` (one scanner for C's number parsing), `cpp` (one naming scheme for the casts,
  `clamp_f32` moved here), `archive` and `vfs` (typed `ArchiveError` and `VfsError`,
  `FileData`), `paths`, `file_io` (a typed `WriteError`), `json` (spans, one loop for arrays
  and objects), `ini` and `ltx` (`load_text` split into X-Ray's steps, `list_items`) and
  `game_install`.
- **Formats:** every reader has a typed error with the C++'s messages (`DdsError`,
  `EnhanceError`, `SoundError`, `VideoError`, `OgfError`, `MotionError`, `LevelError`,
  `DetailsError`, `GraphError`, or `ReadError` where nothing else can fail), the functions of
  over a hundred lines are split into their steps, and `parallel_for` is generic over its error,
  with `parallel_each` and `parallel_map`.
- **The converter:** `texture_conversion` (a typed `TextureError`, `ParamsIndex`, one function
  per step) and `conversion` (a typed `ConvertError`, with `ItemError` naming what failed; each
  step's work on one file a function of its own, and `ConversionRun` keeping the manifest).
- **The game rules** (`game/`: the weapons' and zones' loading and frames, the actor, the HUD
  items, and typed errors for the server entities), **the UI** (`ui/`: the actor menu, the PDA,
  the HUD, the message box, the scroll bar, the drag and drop lists and the fonts split into
  their steps, and one loader for the UI's files), and `compression`, `console` and
  `action_planner`.

### `noolith-script`

- **Memory and FFI safety** (22 Nov 2026): `Engine` owns `Rc<Core>` (with `Rc::as_ptr` in Lua's
  registry and cleared on drop) and `CorePtr` uses `Weak<Core>` with no `unsafe`; `VectorRef`
  holds real `Ref`/`RefMut` guards through `ScriptClass::with_base`/`with_base_mut` instead of
  unguarded borrows; `destroy_instance` runs `__finalize` under `lua_pcall` so throwing
  finalizers never leak `Holder`; `constructor_dispatcher` and `super_callback` clear `super` on
  `__init` failure; `method_trampoline` forwards `SCRIPT_ERROR`; `finish` drops `Vec<u8>` before
  `lua_pushlstring`/`lua_error`; `push_object` allocates the Lua userdata before boxing
  `Holder`; and `Lua::call_member` caches its compiled helper in the registry.
- **`RefCell` re-entrancy** (22 Nov 2026): `with_game_graph` and `with_level_graph` clone out
  `Rc<GameGraph>`/`Rc<LevelGraph>` before calling their closure, `with_communities`,
  `with_trade_terms` and `with_console` avoid nested/panicking borrows, and object/condition
  exports use `try_borrow`/`try_borrow_mut`.

## Notes for the next session

- Errors move module by module: a module gets its own error enum, and `From<TheError> for
  String` keeps its callers that still report text compiling until they move too (as
  `ReadError` does). The `Display` text has to stay the C++'s message, as the parity dumps
  print errors.
- `cargo clippy` here and CI's are both 1.100 (CI moved on with the _nrp crates, which ask for
  it). If CI fails after a push, its log lists everything at once.
- The full parity check takes about 40 minutes on the four games, so batch two or three
  modules per run and commit each on its own afterwards.
- A rewrite that keeps behaviour is easiest to trust when the old and new code are run side by
  side: copy the module from `git show HEAD:...` into a scratch crate next to the new one and
  compare them on random inputs (that is how `text` and `cpp` were checked, on 3 million cases).
- A function is long when Clippy's `too_many_lines` says so (over 100 lines):
  `cargo clippy -p noolith-data --lib -- -W clippy::too_many_lines` lists them. None is left in
  `noolith-data`.
- `Iterator::sum` on floats starts from -0.0, so an empty sum is -0.0 and prints as "-0.0": a
  total that the C++ adds up from 0.0 stays a loop (or a `fold` from 0.0).
- The action planner's errors are its scripts' own (Lua's messages), which it only passes on, so
  they stay `String` until `noolith-script` gives the scripts a typed error.

