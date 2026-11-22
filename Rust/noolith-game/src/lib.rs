//! What Unreal's Noolith module did in plain C++, ported for the Bevy front
//! end (`docs/BEVY_FRONT_END.md`). X-Ray's own rules are in `noolith-data` and
//! `noolith-script`; this crate is the front end's own logic that needs no
//! engine: each module names the Unreal file it comes from, on the
//! `unreal-last` branch, and keeps what it did. `noolith-bevy` turns its
//! results into what is drawn.
//!
//! Stage 1, the game shell:
//!
//! - [`progress`]: long tasks with their stage, bar and time left;
//! - [`settings`]: the player's settings and the game folders they added;
//! - [`installs`]: finding the installed games and converting one;
//! - [`games`]: the converted games and their levels, and their titles.
//!
//! Stage 2, the level:
//!
//! - [`materials`]: what a converted material is drawn with;
//! - [`lamps`]: the level's lamps;
//! - [`surfaces`]: the game materials of the level's collision, and the
//!   surface under a point;
//! - [`grass`]: the level's grass placed round the camera;
//! - [`environment`]: the game's clock and weather.
//! - [`spawn`]: the player start and the props of `level.spawn`.
//! - [`collision`]: the collision cells and the props' boxes, for the physics.
//!
//! Stage 3, models and animation:
//!
//! - [`animation`]: the animation sets, X-Ray's blending of the motions
//!   playing on a skeleton, and which sets a model plays.
//!
//! Stage 4, the player:
//!
//! - [`player`]: walking, sprinting, crouching, jumping and flying, the view,
//!   and when a footstep falls;
//! - [`torch`]: the player's torch as the game defines it, its beam lagging
//!   the view.
//! - [`bullets`]: the bullets in flight, what each meets and what it does
//!   there.
//!
//! Stage 5, the sound:
//!
//! - [`sound`]: the game's sounds decoded and kept, their fading with
//!   distance, and the footsteps of the surface underfoot;
//! - [`reverb`]: the sound environment round the listener, and its echo.
//!
//! Stage 7, the game's UI:
//!
//! - [`game_ui`]: batching the UI core's draw list into textured quads,
//!   console commands for starting, saving and loading games, menu music
//!   selection, and finding who or what is in front of the player to talk to
//!   or search.
//!
//! Stage 8, particles:
//!
//! - [`particles`]: sprite expansion for CPU particle effects, collision
//!   regions, script `particles_object` handle state, and frame bookkeeping
//!   for the GPU compute particle simulation.
//!
//! Stage 9, tools:
//!
//! - [`console`]: parsing Noolith's developer console commands, `noolith.Test`
//!   unattended test runs, tab completion and converted texture audits.

#![forbid(unsafe_code)]

pub mod animation;
pub mod bullets;
pub mod collision;
pub mod console;
pub mod environment;
pub mod game_ui;
pub mod games;
pub mod grass;
pub mod health;
pub mod installs;
pub mod lamps;
pub mod materials;
pub mod particles;
pub mod physics;
pub mod player;
pub mod progress;
pub mod reverb;
pub mod script_sounds;
pub mod settings;
pub mod sound;
pub mod spawn;
pub mod surfaces;
pub mod torch;
