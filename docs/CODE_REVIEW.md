# Code review

> Written for the Unreal version (6 November 2026). Unreal was removed on 19 November for Bevy;
> the findings about the game module, the GPU module and the shaders are about code now on the
> branch `unreal-last`, to keep in mind when porting it (`docs/BEVY_FRONT_END.md`).

A review of the whole codebase on 6 November 2026: the converter library, the game module, the GPU
module and shaders, and the script engine. Each finding was checked against the code, and against
OpenXRay's source where it concerns how the games behave. The fixes listed below are written but
not yet built in Unreal (the converter and the script engine core were built and tested outside
it). Keep this file current: move items to Fixed as they're done, and add new ones.

## Fixed

### Converter (`Converter/NoolithData`)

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

### Levels and assets (`Source/Noolith`)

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

### Characters, world and effects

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

### Script engine (`Source/NoolithScript`, `NoolithScripting`)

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

### Structure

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

## Open

### Bugs

- Static lights lose their spot cone and attenuation (the converter reads only up to `range`).
- File names in Russian: archive names are kept in the games' code page while loose files are
  UTF-8, so a loose file can't override a Russian-named archived one.
- Additive and multiplying materials are flagged by the converter but still drawn as plain
  translucent: the material side needs `BLEND_Additive` and `BLEND_Modulate` versions.
- `update_path` returns the game's file name rather than the converted one.
- Saved games keep the level, the player's place, the clock, the weather and the player's
  inventory and condition: X-Ray's save packets (the A-Life objects, the scripts' data) aren't
  written yet. Quick save and quick load (`F5`, `F9`) aren't bound yet.
- Weapons: no tracers or wallmarks yet; grenades and grenade launchers don't fire; people and
  monsters don't shoot back (no AI yet). The player's bullets hit people at `bip01_spine` when
  they hit the player's own capsule test, and at the nearest bone otherwise.
- Items lying in the level start as their sections have them (the spawns' own item state, like a
  weapon's ammo or condition, isn't read yet); Call of Pripyat's `all.spawn` items aren't placed.
- Anomalies: fireballs (`CTorridZone`) stand still (object animations aren't read yet); the
  zones' camera effects (`.ppe` post-processes) and the blowouts' wind aren't shown; bolts and
  detectors aren't there yet; Call of Pripyat's anomaly fields spawn artefacts from their scripts
  (`bind_anomaly_field`), which don't run on zones yet. What X-Ray does every frame (secondary
  hits, a gravitational mine's hits while pulling) is scaled to a 60 fps frame.
- The server entities' state readers are in three places: every class in the script engine's
  core (`Core/ServerObjects.h`, for the simulation), zones again in the library
  (`NoolithData/Game/ServerEntities.h`, for level.spawn's anomalies), physic objects and lamps in
  the game module (`NoolithServerEntities.h`). One reader in the library would serve all three.
- People and monsters walk to the first point of their job and stand (no schemes yet), don't
  step round each other or the player, and take the ground's height from the level graph's cells.
  Each A* allocates its scratch arrays for the whole level graph (two searches a frame at most).
- A-Life: every level built starts a new game (the scripts start over, so the simulation does
  too); the simulation isn't saved (no `STATE_Write`); online people and monsters have no
  binders (they walk to their jobs, see above). Their models are loaded as they switch online
  (a few a frame), not ahead of time.
- The PDA's tasks and the logs' news are empty until the scripts' task and news managers run;
  the HUD has no minimap yet.

### Performance

- Textures shipped without mips get them on the game thread and stay uncompressed (4-8 times the
  video memory): make and compress the mips in the converter.
- Grass creates and destroys components as the camera moves: pool them or keep one per type.
- Each prop has its own box collision component; level loading is all on the game thread.
- Converter: reads from the big archives queue on one lock; models and physics each parse every
  model; chunk lookups rescan from the start; texture enhancing can use a lot of memory at once.

### Structure

- The converter has duplicated helpers (lower-casing, writing); the X-Ray to Unreal coordinate
  conversion is written in several places in the game module.
- Level loading lives in the `noolith.LoadLevel` console command; the current game is read from the
  console variable in many places. Both belong in one level loader that owns the current game.
- Nanite assets can only be made in the editor. Decided: levels are built at runtime by default
  (packaged builds too); Nanite stays an editor option (`noolith.LevelNanite 1`).
- Tests don't cover the model, level, animation or archive readers (the AI graph readers and
  the player's hands are covered with synthetic data).
