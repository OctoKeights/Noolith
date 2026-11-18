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

## The Rust rewrite
- The game core is being ported from C++ to Rust (`Rust/`, plan and rules in
  `docs/RUST_REWRITE.md`). Rust owns the game; Unreal only draws it.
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
  build, which needs the ISPC compiler), then `rev` moves on here. `ogg-rs` and `theora-rs`
  (working names) are the ports of libogg and of libtheora's decoder, which the videos need;
  they are in `Rust/` until they move to repositories of their own, and a change to either
  has to pass its `compare/compare.sh` against the C library (checkouts of xiph/ogg and
  xiph/theora) and then `parity.sh`'s `video`.
- The C++ core is the reference until it is replaced: fixes only there, and nothing deleted
  while Unreal builds against it.
- `Rust/noolith-bevy` is the Bevy front end (`docs/BEVY_FRONT_END.md`), a workspace of its own
  because Bevy comes from crates.io. Where crates.io can't be reached, `.github/workflows/
  bevy.yml` is what builds and tests it: push, then fix what it reports.

## Hard rules
- Never commit anything from the games (S.T.A.L.K.E.R., Anomaly) or converted from them: the
  converter makes it on the player's machine (`ConvertedData/`, `Content/Converted/`, ignored).
  Nothing from S.T.A.L.K.E.R. 2 at all.
- Don't overwrite `Config/DefaultEngine.ini`, `Config/DefaultInput.ini` or `.vsconfig`: they're
  changed in the editor. Change only the lines a task needs.
- No PowerShell, in scripts or in instructions.
- Keep the log quiet: what happens every frame or for every object goes to `Verbose`; `Log` and
  `Display` only for what the user needs to see.

## Code
- C++20. X-Ray's behaviour (formats, configs, weather, particles, scripts, A-Life, AI, items,
  combat) is plain C++ with no Unreal types: `Converter/NoolithData` (built on its own for the
  tests; compiled into Unreal through one-line wrappers, `Source/NoolithData/Private/
  NoolithData_<Name>.cpp`, one per library source) and the script engine's
  `Source/NoolithScript/Private/Core`. The Unreal modules only turn their results into Unreal
  objects. Ports name the OpenXRay class or function they come from.
- Anything in a NoolithData header that an Unreal module uses must be `NOOLITH_DATA_API`.
- X-Ray space is left-handed, Y up, metres; Unreal space is (z, x, y) x 100 cm. Convert with the
  existing helpers (`FNoolithScriptEngine::ToXray`, `XrayAnglesToUnreal`, ...), not by hand.
- The Noolith module is a unity build: helpers in anonymous namespaces need names unique across
  the module. NoolithData and NoolithScript are built without unity.
- MSVC treats warnings as errors: no local or parameter named like a class member (C4458), no
  implicit narrowing conversions.
- No luabind, or a Core header that includes it, in a file that includes Unreal headers: Unreal's
  `check` macro breaks luabind. Unreal-facing glue goes through plain structs in
  `Core/ScriptCore.h`.
