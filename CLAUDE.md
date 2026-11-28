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
- `unreal-last` keeps the last commit with Unreal in it (`48f6052`), and `bevy-last` keeps the
  last commit with Bevy, Solari and Avian in it (`9b8f60b`), for reference: never commit to
  either. The C++ reference core (`Converter/`, `ThirdParty/luabind/`, `ThirdParty/Theora/`) was
  retired on 28 November 2026 once the Rust port and Monorok front end were complete.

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
- The game core was ported from C++ to Rust (history and rules in `docs/RUST_REWRITE.md`).
- Run `cargo test` in `Rust/` before committing anything that touches it.
- A Rust module names the C++ / OpenXRay file it is a port of and keeps its behaviour. No
  third-party crates anywhere in `Rust/`: the standard library, `Monorok`, and Sam's own ports
  only (`rustb-vorbis`, `rustbcx`, `theora_nrp`, `ogg_nrp`, each held to one commit by `rev` in
  `Cargo.toml` / `Cargo.lock`).

## Hard rules
- Never commit anything from the games (S.T.A.L.K.E.R., Anomaly) or converted from them: the
  converter makes it on the player's machine (`ConvertedData/`, ignored). Nothing from
  S.T.A.L.K.E.R. 2 at all.
- No PowerShell, in scripts or in instructions.
- Keep the log quiet: what happens every frame or for every object goes to `debug!` or
  `trace!`; `info!` and `warn!` only for what the user needs to see.
