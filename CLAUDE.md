# Working on this repository

## Git workflow
- After every completed task or change, commit it (and push it, when the session can) straight
  away. Don't leave work uncommitted or batch unrelated changes together.
- One logical change per commit, with a message that says what changed and why.
- A session that can't commit itself (one writing files through the Cowork device bridge) stops
  after each logical change and gives the user the commit message for it, rather than writing
  several changes for one commit.
- Work on the branch that's checked out. Before writing to the project, check which branch and
  commit it's on (`.git/HEAD`, `git status`): another session may be working on another branch,
  and files written from a different base overwrite its work.
- Fetch before pushing, so the push goes on top of the latest branch.
- Run the NoolithData tests before committing anything that touches `Converter/` (build
  `Converter` with CMake and run `NoolithDataTests`; see `Converter/README.md`).
- `unreal-last` keeps the last commit with Unreal in it (`48f6052`), and `bevy-last` keeps the
  last commit with Bevy, Solari and Avian in it (`9b8f60b`), for reference: never commit to
  either.

## The game: Rust, drawn and simulated on Monorok
- Rust owns the game (`Rust/`); Monorok (`https://github.com/OctoKeights/Monorok`) draws and
  simulates it (`Rust/noolith-monorok`). Unreal was removed on 19 November 2026 (`unreal-last`),
  and Bevy/Solari/Avian were replaced by Monorok on 25 November 2026 (`bevy-last`): the
  architecture, module map and Pass 2+ upstream engine roadmap are in `docs/MONOROK_FRONT_END.md`.
- Each `noolith-monorok` module names the Unreal (`unreal-last`) and Bevy (`bevy-last`) files it
  comes from and keeps their behaviour. X-Ray's rules, and anything Unreal did in plain C++, live
  in the core crates (`noolith-data`, `noolith-game`, `noolith-script`), where `cargo test`
  checks them without a GPU; `noolith-monorok` (`#![forbid(unsafe_code)]`) only turns their
  results into Monorok entities, meshes, materials, Jolt bodies, 3D sounds and UI sprites, and
  passes input back.
- Converted data is in the converter's space (Unreal's: `(z, x, y)` of X-Ray's x 100, cm), the
  core's game state in X-Ray's (left-handed, Y up, metres). Only `noolith-monorok` knows
  Monorok's space (right-handed, X right, Y up, -Z forward, metres), and it converts in
  `Rust/noolith-monorok/src/space.rs` alone, never by hand elsewhere.
- `Rust/noolith-monorok` lives inside the single `Rust/Cargo.toml` workspace with **zero
  crates.io dependencies**. `monorok` is pinned to one commit by `rev` in `Rust/Cargo.toml`;
  engine changes go into `OctoKeights/Monorok`, then `rev` advances here.
  `.github/workflows/monorok.yml`, `clippy.yml` and `rustfmt.yml` check formatting, Clippy and
  tests across the unified workspace.

## The Rust rewrite
- The game core is ported from C++ to Rust (plan and rules in `docs/RUST_REWRITE.md`).
- Run `cargo test` in `Rust/` before committing anything that touches it. A ported module also
  has to pass `Rust/parity.sh` against the C++ on the games' files.
- A Rust module names the C++ file it is a port of and keeps its behaviour. No third-party
  crates in `noolith-data`: the standard library and Sam's own ports only. `rustb-vorbis` is the
  port of stb_vorbis, from https://github.com/OctoKeights/rustb-vorbis, held to one commit by
  `rev` in `Rust/noolith-data/Cargo.toml`; a change to the decoder goes into that repository,
  then `rev` moves on here. `rustbcx` is the port of bc7enc_rdo (texture block compression)
  and of its `bc7e.ispc`, from https://github.com/OctoKeights/rustbcx, held to one commit the
  same way; a change to it goes into that repository, where it has to pass
  `compare/compare.sh` against the originals (the C++ library; for `bc7e`, the strict ISPC
  build, which needs the ISPC compiler), then `rev` moves on here. `theora_nrp` is the port of
  libtheora's decoder, which the videos need, from https://github.com/OctoKeights/theora_nrp,
  held to one commit by `rev` the same way; `ogg_nrp`, the port of libogg under it, from
  https://github.com/OctoKeights/ogg_nrp, is taken from the same place theora_nrp takes it
  (no `rev`, so that the two are one crate; Cargo.lock holds it at one commit). A change to
  either goes into its repository, where it has to pass its `compare/compare.sh` against the C
  library (checkouts of xiph/ogg and xiph/theora); then `rev` (or the lock) moves on here, and
  `parity.sh`'s `video` runs on the test videos in `Rust/test-videos`.
- The C++ core (`Converter/`) is the reference the Rust is compared with: fixes only there. It
  stays until the game no longer needs the comparisons (Sam's call).

## Hard rules
- Never commit anything from the games (S.T.A.L.K.E.R., Anomaly) or converted from them: the
  converter makes it on the player's machine (`ConvertedData/`, ignored). Nothing from
  S.T.A.L.K.E.R. 2 at all.
- No PowerShell, in scripts or in instructions.
- Keep the log quiet: what happens every frame or for every object goes to `debug!` or
  `trace!`; `info!` and `warn!` only for what the user needs to see.

## The C++ reference
- C++20, plain C++: `Converter/NoolithData` (the library and its tests), the C++ converter,
  the script harness, and the script engine's `Converter/ScriptCore`. Ports name the OpenXRay
  class or function they come from.
- Warnings are errors under MSVC: no local or parameter named like a class member (C4458), no
  implicit narrowing conversions.
