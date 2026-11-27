# Code review

This file tracks what reviews of the code have found, and what has been done about it. Keep it
current: move items to **Fixed** as they're done, and add new ones as they're found.

## Contents

- [Review of 26–28 November 2026: the Monorok front end](#review-of-2628-november-2026-the-monorok-front-end)
- [Review of 22 November 2026: the Rust and Bevy code](#review-of-22-november-2026-the-rust-and-bevy-code)
  - [Fixed during the Bevy port](#fixed-during-the-bevy-port)
- [Review of 6 November 2026: the Unreal version](#review-of-6-november-2026-the-unreal-version)

## Review of 26–28 November 2026: the Monorok front end

**Scope.** `Rust/noolith-monorok` (`#![forbid(unsafe_code)]`) and its upstream integration in
`OctoKeights/Monorok` (`1581657e`), replacing Bevy/Solari/Avian (`bevy-last` at `9b8f60b`).

### Fixed

- **UI crispness, ultrawide aspect ratio, and sprite rotation/turn/additive parity:**
  - Moved 2D UI `.ntex` sprite sheets and bitmap fonts from `256x256` `gPbrAtlas` tiles onto
    Monorok's dedicated `1024x1024`-per-tile `gUiHiResAtlas`, locked HUD/menu scaling to `16:9`
    with corner anchoring on ultrawide displays, chord-clipped CoP's circular radar map,
    honoured Enhanced Edition `ng_use="1"` / `ng_ratio` `4x` UI texture descriptor scaling
    without inflating `1024x768` control sizes, and wired GPU per-quad `rotation_rad`,
    clockwise `uv_turn` (`0..3`), and `additive` blending in `ui_msdf_composite.slang` +
    `game_ui.rs`.
- **Dual-cubemap `sky2` weather skyboxes, `512x512` `2D_ARRAY` materials, `.ppe` curves, and `48`-lamp lighting:**
  - Added `TextureKind::Cube` `.ntex` decoding (`BC1`–`BC7`, `RGBA8`, `BGRA8`, `G8`, `RGBA16F`)
    reoriented from left-handed DirectX DDS faces into right-handed `6x1` strips (`gSkyCubemapStripA/B`)
    plus scrolling `gSkyCloudsTex` clouds in `evalPhysicalSky`.
  - Added `156`-layer `512x512` hardware-wrap mipmapped `gHiResPbrArray` (`VK_IMAGE_VIEW_TYPE_2D_ARRAY`)
    for terrain detail splats, repeating brick/concrete/wood surfaces, first-person hands/weapons,
    and NPC outfits.
  - Wired X-Ray's `.ppe` `color_base`, `color_gray` + `gray`, `color_add`, `duality_h/v`,
    `noise_intensity/grain/fps`, and `blur` parameters directly into `csAaaaSvgfTemporalAndCinematicPost`,
    and raised `ACTIVE_LIGHT_BUDGET` from `6` to `48` on Monorok's deterministic `<= 64` direct-light path.
- **Level load times, spawn ground placement, GPU skeletal skinning, and parallel particles:**
  - Pre-merged static level pieces (`merge_static_pieces`, `260` chunks) on the background loader
    thread, bounded initial Lua warm-up, guarded zero `[0, 0, 0]` `level_changer` arrivals (fixing
    inverted underground spawn on `jupiter`), swept `LevelPlayer` initial ground placement across
    full level height, offloaded skeletal skinning to `csSkinVerticesBatch` (`register_gpu_skin_stream`
    + `update_gpu_skin_bones`), and parallelized multi-emitter `ParticlePlayer` stepping across `20`
    `256`-quad deformable pool slots.

## Review of 22 November 2026: the Rust and Bevy code

**Scope.** The Rust code in `Rust/`, with the closest reading given to the Bevy front end
(`noolith-bevy`, now preserved on `bevy-last`) and the core code added for it in stages 4 to 6:
people and their health, bullets, anomalies, the scripts' sounds and effects, sound, runtime
models and physics. The rest of the core was scanned for common hazards rather than read line by
line; it is ported from the C++ and checked against it on the games' own files (`Rust/parity.sh`),
which catches most of what a review would. The C++ reference in `Converter/` was not reviewed: it
gets fixes only.

### Fixed during the Bevy port

- **Physics and world polish — Stage 5** (24–25 November):
  - **Game materials on physics bodies:** `GAMEMTL_CHUNK_PHYSICS` reads all five fields
    (`friction`, `damping`, `spring`, `bounce_start_velocity`, `bouncing`); level collision cells
    split solid triangles per `gamemtl:<id>`; static and dynamic Avian colliders attach `BodyMaterial`,
    `Friction` and `BOUNCEABLE`-gated `Restitution` (with `CollisionEventsEnabled` inserted before
    `Collider` so `ColliderTrees` enables contact events); and `physics_impacts` plays speed-scaled
    `SGameMtlPair` impact sounds, particles and collide marks.
  - **Breakable joints, `O_BRKBL` panes, and `CPHDestroyable` props:** `BreakableJoint` monitors
    Avian `JointForces` against `break_force`/`break_torque`, honouring `remove_after_break` and
    scripted `block_breaking`/`unblock_breaking`/`is_breakable`/`is_breaking`; `O_BRKBL` glass
    panes (`BreakableObjectState`) shatter from static colliders into timed dynamic shards; and
    `CPHDestroyable` crates (`DestroyableConfig` from `OGF_S_USERDATA`) take typed hit/blast/strike
    damage, fire `Core::damage_world_object` so `bind_physic_object.script` spawns `[drop_box]`
    loot, and burst into timed `[destroyed]` debris models.
  - **Wallmark and decal shader (`shaders/wallmark.wesl`):** `WallmarkMaterial` renders static
    level wallmarks (`effects\wallmark*`, `MATERIAL_MODULATE`) and dynamic bullet holes, modulated
    blast scorch marks, `[bloody_marks]` splatters behind struck creatures and impact scuffs with
    unlit premultiplied `AlphaMode::Multiply` modulation, wet/matte PBR alpha modes, GPU end-of-life
    fade-out via `globals.time`, radial quad-edge and grazing-angle softening, and depth bias.
  - **`level.hom` and `level.som` occlusion (`noolith-data::occlusion`):** `HomRasterizer`
    rasterizes `level.hom` occluder triangles into a `160x90` `1/w` depth buffer with `8x8` tile
    minima to toggle `Visibility` on occluded pieces and props (restoring `Visibility::Inherited`
    when no occluders are in view and leaving `RaytracingMesh3d` in Solari's TLAS); and `SomMesh`
    (`level.som`) plus static-wall `GameMaterial::sound_occlusion` raycasts smoothly muffle
    occluded 3D spatial sounds.

- ***Call of Pripyat* polish, *Clear Sky*, *Shadow of Chernobyl*, and *Anomaly* extensions**
  (24 November):
  - **Unified server entity decoding:** `CSE_Shape` and zone state (`CustomZone`,
    `AnomalousZone`, `ZoneVisual`, `TorridZone`, `LevelChanger`) are decoded once in
    `noolith-data::game::server_entities` and shared by `noolith-data` and `noolith-script`.
  - **Weapons, tracers, wallmarks, anomalies, and local steering:** under-barrel grenade
    launchers (`V` mode toggle, `VOG-25`/`M209` ballistic missiles and detonation, inventory
    context-menu addon attach/detach), additive bullet tracers and surface-aligned impact
    wallmarks, `.anm`/`.ppe` anomaly effector playback (`eff_night_vision`, `postprocess_*`),
    blowout wind impulses and `dt * 60.0` secondary zone hits, navmesh-clamped local NPC/player
    obstacle steering, and thread-local `CombatRng` are wired end to end.
  - ***Clear Sky* vertical slice:** `smart_cover` and loophole script tables/methods, torso
    `set_sight` target vectors, `profile_name`, `memory_position`/`memory_time`, the
    `CUIFactionWarWnd` / `FactionState` PDA tab, and *Clear Sky Enhanced Edition* (`mtb-*`)
    support run cleanly across all 12 single-player levels.
  - ***Shadow of Chernobyl* vertical slice:** `maingame.xml` + `motion_icon.xml` HUD, the 7-tab
    PDA (`Tasks`, `Map`, `Diary`, `Contacts`, `Ranking`, `Statistics`, `Encyclopedia`),
    `ArticleLibrary` unlocks, `CUIListWnd` / `CUIListItemEx` and 4-arg `SetTextColor`,
    `entity_action` / `move` / `look` stalker and monster control, Sidorovich `CAI_Trader`
    animations/sounds, `CCar` BTR turrets, and `color` / `noise` / `duality` / `effector_params`
    / `effector` post-process classes run cleanly across all 18 single-player levels.
  - ***Anomaly* Lua and engine APIs:** binary cycle-safe `marshal`, sandboxed `lfs` (confined to
    `appdata` for writes and `{appdata, saves, data}` for reads, with virtual per-`Core` CWD),
    DLTX (`![section]`, `!key`) and `ini_file` read/write/save/`section_for_each` extensions,
    `lua_extensions` string/table/math helpers, 16-slot inventory support, and `exports_anomaly`
    classes (`CInventoryItem`, `CWeapon`, `CCustomOutfit`, `CHelmet`, `CEatableItem`,
    `CWeaponAmmo`, `CInventoryOwner`, `CActor`, `CActorCondition`, `ScriptLight`, `ScriptGlow`,
    `ray_pick`), `cast_*` methods, and `weather`/`hud_adjust`/`game`/`level`/`alife_simulator`
    additions are implemented and covered by unit tests.

- ***Call of Pripyat* vertical slice** (23–24 November):
  - **Persistent A-Life and saved games:** `Engine` and `ALife` persist across
    `CSE_ALifeLevelChanger`, `ChangeLevel` and `jump_to_level`; `SavedGame` v2 serializes server
    entities (`STATE_Write`/`UPDATE_Write`), online `object_binder:save`/`load` packets (including
    `keep_saved_data_anyway`), info portions, goodwill, tasks, news, map spots, world items,
    weapon addons and upgrades, plus scenario `save` console commands; and unowned online A-Life
    items (`all.spawn` and script-spawned items/artefacts) appear in the level.
  - **AI movement, perception and combat:** online stalkers and monsters follow logic scheme
    patrol paths, play script animations and sight targets, update visual/sound/hit memory, shoot
    and melee enemies and the player (capsule hit tests and `Hit` delivery), and transition smart
    terrain jobs cleanly across all five *Call of Pripyat* levels.
  - **Scripted world, anomalies and survival:** `ph_door` hinged/sliding doors, `bind_door_labx8`
    animated doors, wall buttons/codelocks, `hanging_lamp` toggles, signal flares, `CHelicopter`
    paths/rotors/searchlights, `enable_anomaly`/`disable_anomaly`, `campfire:turn_on`/`turn_off`,
    moving `CTorridZone` `.anm` fireballs, `FollowByPath` artefacts, `.anm` camera effectors,
    `set_weather_fx` surge effects, `g_sleep_time` sleeping and pre-release `use_object`
    callbacks (`drug_anabiotic`) are wired end to end.
  - **Detectors, bolts, grenades, upgrades and HUD/PDA:** left-hand artefact detectors beep, flash
    and reveal ranked artefacts (`active_detector`); bolts trigger anomaly bolt particles; hand
    grenades throw and detonate with `grenade_blast` cover rays and `grenade_fragments` shrapnel;
    technicians repair and install upgrades via `mmUpgrade` and `inventory_upgrades.script`; and
    `CUIZoneMap` and `CUIPdaWnd` show the compass, minimap contacts/spots and secondary tasks.
- **Audit and hardening pass before stage 7** (22 November):
  - **Bevy lighting, sky and meshes:** `O_HLAMP` hanging lamps fade by distance and share
    `SHADOWED_LAMPS = 8` with static lamps; `SolariPlugins` isn't added under `--raster`; the
    sky compute shader and `GeneratedEnvironmentMapLight` run only when the sky changes; skinned
    models set `enable_raytracing = false`; Solari light meshes (`UnitBall`, `TorchMeshes`) are
    cached and rebuilt when raster/Solari toggles; terrain skips zero-weight triplanar axes and
    disabled bump taps; and X-Ray coordinate conversions live in `space.rs`.
  - **Bevy gameplay, sound and scene redraws:** `Core` is passed into level changers, key
    polling, weapon visibility and item pickup; items dropped from the player's inventory spawn
    into the level; overlapping `CNoGravityZone`s ref-count gravity; `noolith.LevelProps` works
    and moved physics props and items keep their poses across settings redraws; and static
    sounds check their header's max distance before decoding Vorbis.
  - **Script engine, dialogues, inventory and lamp state:** `game_object:story_id()` reads
    `ServerObject::story_id`; `device():is_paused()` and `pause()` call `Host`; `start_search`
    honours `InventoryBox`'s `closed` and `can_take`; `sync_actor_inventory` copies live weapon
    rounds, addons and wear back to paired `ServerObject`s; `TalkWnd` plays
    `characters_voice\dialogs\<id>` at the speaker's head; `HangingLampState::read` keeps the
    skeleton's startup animation when the lamp's own string is empty; and `noolith-script`'s
    `Rc<Core>`/`Weak<Core>`, `VectorRef` guards, `"C-unwind"` boundaries, `__finalize`/`super`
    protected calls, `call_member` chunk cache and `RefCell` borrows are hardened.
  - **Converter, Russian paths, static lights and textures:** Russian loose files are converted
    to CP1251 and lower-cased in CP1251 so they override archived ones, and `path_from_utf8`
    decodes CP1251 to UTF-8 consistently across platforms; `FS:exist` and `FS:update_path` map
    extensions and lower-case asset paths; static lights keep `falloff`, `attenuation`, `theta`
    and `phi`; uncompressed 2D world textures and single-mip world textures get BC1/BC3
    compression and full mip chains; `sharpen_and_contrast` uses a 3-row rolling buffer and
    `BigJob` throttles at `>= 2048x2048`; `Archive::read` uses lock-free positional I/O;
    numbered chunk lists index in one pass; `STEP_MODELS` and `STEP_PHYSICS` read each `.ogf`
    once; `LevelGraph` A* reuses thread-local scratch storage; and duplicated converter helpers
    (`game_to_utf8`, `slashes`, `write_index`) are shared.

- **The review of 22 November's six findings** (22 November): a corpse now stays where it fell
  when the level is drawn again (people are remade where they are, not through A-Life's
  queue); bleeding and healing follow the game's time speed; the scripts' sound owners are
  forgotten when a level is left; the visual zones' models are read off the main thread; the
  zones forget the ids of what has gone; and people's bounds go through `space.rs`.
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
