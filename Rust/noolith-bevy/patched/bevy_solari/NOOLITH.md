# Bevy's Solari, patched for Noolith

This is `crates/bevy_solari` of Bevy at its `v0.20.1` tag
(https://github.com/bevyengine/bevy), under Bevy's licences (`LICENSE-MIT`,
`LICENSE-APACHE`). Noolith's viewer takes it in place of the crates.io crate, through
`[patch.crates-io]` in `Rust/noolith-bevy/Cargo.toml` (Sam's call, 20 November 2026: a copy in
Noolith rather than a fork of its own).

`Cargo.toml` is Bevy's, its dependencies taken from crates.io instead of Bevy's own folders,
with Bevy's workspace lints written into it. The crate isn't a member of the viewer's
workspace, so it keeps Bevy's formatting and isn't held to the viewer's Clippy.

## What's changed from Bevy's

Nothing yet.

## Moving to a new Bevy

Take the new version's `crates/bevy_solari`, put back this file and `Cargo.toml` (with the new
version), apply the changes above again, and update `Rust/noolith-bevy/Cargo.lock`. If Bevy's
Solari has come to do what a change here does, drop the change.
