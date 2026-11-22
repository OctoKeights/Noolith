# Code review

This file tracks what reviews of the code have found, and what has been done about it. Keep it
current: move items to **Fixed** as they're done, and add new ones as they're found.

## Contents

- [Review of 22 November 2026: the Rust and Bevy code](#review-of-22-november-2026-the-rust-and-bevy-code)
  - [Open](#open)
  - [Fixed during the Bevy port](#fixed-during-the-bevy-port)
- [Review of 6 November 2026: the Unreal version](#review-of-6-november-2026-the-unreal-version)

## Review of 22 November 2026: the Rust and Bevy code

**Scope.** The Rust code in `Rust/`, with the closest reading given to the Bevy front end
(`noolith-bevy`) and the core code added for it in stages 4 to 6: people and their health,
bullets, anomalies, the scripts' sounds and effects, sound, runtime models and physics. The
rest of the core was scanned for common hazards rather than read line by line; it is ported
from the C++ and checked against it on the games' own files (`Rust/parity.sh`), which catches
most of what a review would. The C++ reference in `Converter/` was not reviewed: it gets fixes
only.

### Open

#### Bugs

- **A corpse jumps back to where its owner came online when the drawing settings change.**
  When the settings the models are drawn with change (path tracing switched, for one),
  `people.rs` despawns every person's model and queues their original A-Life switch again, so
  a corpse is rebuilt at its come-online position, not where it fell. The re-queued switch can
  also land behind an offline switch for the same person and bring them back online. Fix: keep
  each corpse's place and pose across a redraw, and remake people in place rather than through
  the switch queue.
- **Bleeding and healing ignore the game's time speed.** `noolith-game::health` winds the
  condition on at a fixed ten times real time (`TIME_FACTOR`), while the weather's clock follows
  the Game time speed setting. Fix: pass the clock's factor to `Health::update`.
- **The scripts' sound owners outlive their level.** `script_effects.rs` clears its map of
  sound handles to entities only when there are no scripts, which never happens while a level
  is played, so a new level's handles share entries with the last level's despawned entities.
  Harmless so far (stops and retunes reach dead entities); clear the map when a level is left.
- **Static lights lose their spot cone and attenuation:** the converter reads them only up to
  `range`.
- **File names in Russian:** archive names are kept in the games' code page while loose files
  are UTF-8, so a loose file can't override a Russian-named archived one.
- **`update_path`** returns the game's file name rather than the converted one.
- **Weapons:** no tracers or wallmarks yet (stage 8), grenades and launchers don't fire, and
  people and monsters don't shoot back (no AI yet), so bullets never hit the player.
- **Items** lying in the level start as their sections have them (the spawns' own item state,
  such as a weapon's ammo or condition, isn't read yet); Call of Pripyat's `all.spawn` items
  aren't placed.
- **Anomalies:** fireballs (`CTorridZone`) stand still (object animations aren't read yet); the
  zones' camera effects and the blowouts' wind aren't shown; bolts and detectors aren't there
  yet; Call of Pripyat's anomaly fields spawn artefacts from their scripts
  (`bind_anomaly_field`), which don't run on zones yet. What X-Ray does every frame (secondary
  hits, a gravitational mine's hits while pulling) is scaled to a 60 fps frame.
- **People and monsters** walk to the first point of their job and stand (no logic schemes
  yet), don't step round each other or the player, and take the ground's height from the level
  graph's cells. Each A* allocates its scratch arrays for the whole level graph.
- **A-Life:** every level entered starts a new game (the scripts start over, so the simulation
  does too), and the simulation isn't saved (no `STATE_Write`). There are no saved games in the
  Bevy version yet (stage 7).
- **The server entities' state** is read in more than one place: every class in the script
  engine's core, for the simulation, and zones again in `noolith-data`, for `level.spawn`'s
  anomalies. One reader would serve both.

#### Performance

- **Under `--raster`, Zaton takes about 690 ms a frame** on an RTX 5070 Ti, where Solari runs it
  at about 12 ms. The game's own systems take 17 to 37 ms of it; the rest is in Bevy's renderer
  and is still to be found.
- **Anomaly models are read on the main thread** as a level starts (`anomalies.rs` uses the
  blocking `RuntimeModels::get`), 20 to 40 ms each; people's models are read off it
  (`RuntimeModels::ask`), and these could be too.
- **The anomalies' map of entities to ids only grows** during a level: an entity that despawns
  keeps its entry until the level is left.
- **Textures shipped without mips** stay uncompressed (4 to 8 times the video memory): make and
  compress the mips in the converter.
- **The converter:** reads from the big archives queue on one lock; models and physics each
  parse every model; chunk lookups rescan from the start; texture enhancing can use a lot of
  memory at once.

#### Structure

- **Space conversions by hand.** `people.rs` turns a model's bounds from the converter's space
  into metres and Bevy's up axis itself (`hit_body`, the size the anomalies feel), where the
  repository's rule is that `space.rs` alone converts. Use its functions.
- **The converter has duplicated helpers** (lower-casing, writing).

### Fixed during the Bevy port

- **Jupiter crashed as it loaded** (21 November): Avian panics at a joint between two bodies
  that both stand still, which a level object's shell can have. Such joints aren't made.
- **Choppy sound** (21 November): every one of a level's anomalies started its looped hum at
  once, wherever it was, and each sound runs through the reverb sample by sample. A looped 3D
  sound now plays only within hearing.
- **The anomalies' lights cost 450 ms a frame under `--raster`** on Zaton (430 point lights).
  They shine only within 80 m of the camera now.
- **Solari's picture was grainy** with nothing denoising it: DLSS Ray Reconstruction where it
  can be built, Bevy's temporal anti-aliasing otherwise.
- **The formatting check failed** on every push from the scripts' sounds on: one file wasn't
  formatted.
- **CI's Rust was older than the crates need:** it uses Rust 1.100 now, and Clippy 1.100's new
  lints are fixed.
- **Bevy brought 81 crates the game doesn't use;** only the features it uses are on now.
- **Additive and multiplying materials** (wallmarks, glows) are drawn as such
  (`AlphaMode::Add`, `AlphaMode::Multiply`), which the Unreal version never got to.

## Review of 6 November 2026: the Unreal version

> This review was written for the Unreal version. Unreal was removed on 19 November for Bevy:
> the findings about the game module, the GPU module and the shaders are about code now on the
> branch `unreal-last`, kept here for when that code is ported. Its open items that still apply
> are under the newer review above.

A review of the whole codebase on 6 November 2026: the converter library, the game module, the
GPU module and shaders, and the script engine. Each finding was checked against the code, and
against OpenXRay's source where it concerns how the games behave.

### Fixed

#### Converter (`Converter/NoolithData`)

- **Data marked current after partial or failed runs.** The manifest keeps a version and a result
  per step, is marked in progress while a run is going, and is current only when every step has run
  completely at a version this build accepts. Older manifests are still read. Runs limited to some
  files (`--pattern`, `level=`) merge into the index files instead of replacing them. Unreal
  reconverts only the steps that are out of date (`NoolithGetOutdatedSteps`).
- **A worker thread's error ended the process.** One thread pool (`Parallel.h`) passes the first
  error back to the calling thread. At most two levels convert at once, so converting a whole game
  doesn't run out of memory.
- **Wrong blend modes.** Wallmarks, light planes, glows, cobwebs and distortions came out opaque.
  Blend modes now come from a table of the games' shader names, with additive and multiplying
  shaders flagged (`MaterialAdditive`, `MaterialModulate`) for the material side.
- **Write failures ignored.** Every output file is written to a temporary file and renamed, and a
  failed write is an error, so a full disk can't leave truncated files listed as converted.
- **Counts read from files trusted.** Counts are checked against the data before anything is
  allocated (`ByteReader::Array`), so a corrupt model or level can't ask for gigabytes.
- **Unreadable folders.** A folder that can't be read in `gamedata` or `mods` is skipped with a
  warning instead of stopping the conversion.
- **Archive folders hard-coded.** Archives are mounted from the folders the game's `fsgame.ltx`
  names, in its order and recursing where it says so, as CLocatorAPI does; loose files come from its
  `$game_data$`. This is what lets Anomaly (archives in `db\` and its subfolders) convert.
- **Archives.** `entry_point = gamedata` mounts correctly; the header is found wherever it sits in
  the archive; a wrong CRC is a warning (the game doesn't check it), so repacked mod archives work.

#### Levels and assets (`Source/Noolith`)

- **Caches shared between games.** The texture, model and material caches belong to one game folder
  and clear themselves when the game changes, whichever way it changes.
- **No terrain or water setup without Nanite.** On the runtime-built path (packaged builds,
  `noolith.LevelNanite 0`) terrain gets its slope projection and water its wave grid.
- **Memory growing with each level visited.** A level's meshes, lightmaps, terrain textures and
  materials leave the caches when the level goes.
- **Menu settings ignored.** The Settings page, the saved values, `noolith.Test` and
  `noolith.LoadLevel` all write with the same priority, so the latest write wins.
- **Outdated data that never loads.** If the automatic conversion fails or finds no install, the
  level loads from the data that's there.
- **Lamps never faded.** Lamps fade out at X-Ray's distance for their range (its light LOD);
  `noolith.LampFade` as the game's `r2_slight_fade`.
- **Collision drawn.** The level's collision mesh is hidden, so it isn't sent to the graphics card.
- **Install scan on every menu open.** The scan for installed games is cached, and runs again on
  the Install page and after a conversion.

#### Characters, world and effects

- **Motions looked up in the wrong order.** Motion sets are searched last first, as X-Ray does, and
  a model uses either its referenced sets or its own motions, never both; `*.omf` references are
  expanded.
- **Replaying a finished motion froze the model.** A stop-at-end motion plays again when asked.
- **The pose was a frame late**, and root-moving motions stopped off screen.
- **Objects rebuilt in place.** Skeletal meshes, skeletons and particle data get unique names.
- **The sun moved every frame**, throwing away Unreal's cached sun shadows each time. Sun, lights,
  fog and sky are updated only when they've changed noticeably.
- **Sound.** Sounds are fed from the shared decoded samples instead of a full copy per play, the
  decoded-sound cache has a budget (256 MB), and a looping sound that stops is restarted at most
  once a second.
- **Fixed physics elements without a shape** get a small kinematic body, so what hangs from them
  stays fixed as in X-Ray.
- Smaller: clouds with four colour values are black as in X-Ray; old spawn packets (before
  version 112) are read correctly; the CPU particle fallback no longer rebuilds its mesh every
  frame.

#### Script engine (`Source/NoolithScript`, `NoolithScripting`)

- **Script time ran while paused.** `time_global()` and `device()` timing come from the world's
  frame time, which stops when the game is paused.
- **The engine could outlive a Play session**, and a second Play-in-editor client could stop the
  first one's scripts. The engine now goes with the world that runs the game.
- **Object lifetime.** Duplicate ids are refused, `net_destroy` always runs, and a refused
  `net_spawn` removes the object, as in X-Ray. Scripts stop when a level is unloaded.
- **`getFS()`** no longer allocates per call and points at the folders the converter writes.
- **`device()` and `level` values** as X-Ray gives them: aspect ratio, vertical field of view,
  viewport size, camera axes, the day of the month.
- Smaller: function lookups don't fall through to globals; a Lua panic is logged; the console shows
  objects it can't print as their type and address.

#### Structure

- **Five config readers with different rules.** There is one now: X-Ray's ini reader (CInifile) in
  the shared library (`NoolithData/Ini.h`), used by the script engine, the weather, the population
  and the torch.
- **Weather maths in Unreal code.** Reading the weathers (all three games' formats), blending the
  hours and the sun's path are in the library (`NoolithData/Weather.h`); the environment subsystem
  only applies the result to Unreal's lights, fog and sky.
- **A second game graph reader in the game module.** `NoolithPopulation.cpp` parsed the game graph's
  header by hand for the levels of each vertex; it uses the library's `GameGraph`
  (`NoolithData/AiGraph.h`),
  which the script engine and the A-Life use too.

### No longer apply

These were open when Unreal was removed, and went with it: grass creating and destroying
components as the camera moved; a box collision component for each prop; level loading in the
`noolith.LoadLevel` console command, with the current game read from a console variable; Nanite
assets made only in the editor; the X-Ray to Unreal coordinate conversion written in several
places in the game module.
