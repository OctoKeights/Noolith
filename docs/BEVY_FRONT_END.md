# The Bevy front end

Decided on 19 November 2026: Unreal is removed and Bevy (https://bevy.org) is Noolith's front
end. Everything the Unreal implementation did is ported to it, so the whole game is Rust, lit
by Solari, Bevy's real-time path tracer.

- **Where Unreal's code is:** the last commit with Unreal in it is on the branch `unreal-last`
  (`48f6052`). `git show unreal-last:Source/Noolith/NoolithLevelActor.cpp` shows a file, and
  `git ls-tree -r --name-only unreal-last Source` lists them.
- **`stage7-unreal`:** this branch moved the Unreal files onto the C interface. It was never
  built and is retired; it can be deleted.
- **The C++ core:** it stays, as the reference the Rust is compared with, until the game no
  longer needs the comparisons (Sam's call, 19 November). See `docs/RUST_REWRITE.md`.

## Contents

- [Rules of the port](#rules-of-the-port)
- [Where Unreal's pieces go](#where-unreals-pieces-go)
- [Stages](#stages)
- [Done](#done)
- [Running it](#running-it), with [DLSS Ray Reconstruction](#dlss-ray-reconstruction)
- [Spaces](#spaces)
- [What isn't drawn yet](#what-isnt-drawn-yet)

## Rules of the port

- **A port of what Unreal did.** Each Bevy module names the Unreal files it comes from (on
  `unreal-last`) and keeps their behaviour: what is drawn, played and read, when, with which
  numbers. Where something was there only because of Unreal (Nanite imports, base material
  assets, Slate, console variables), the module says what takes its place.
- **The core decides, Bevy draws.** This is the rule the Unreal modules had:
  - X-Ray's rules and maths, and anything Unreal did in plain C++, go into the core crates
    (`noolith-data`, `noolith-script`), where `cargo test` checks them without a GPU.
  - `noolith-bevy` turns their results into Bevy entities, meshes, materials, sounds and UI,
    and passes input back.
- **`noolith-ffi` goes.** It is the C interface Unreal was to use. Its game logic moves into
  the core as each piece of the port needs it: the script host, the player's game, zones from
  spawn objects, the GPU particles' bookkeeping and the converter's host. Once nothing is left
  in it, the crate is deleted.
- **Spaces:**
  - The converted data keeps the converter's space (Unreal's: cm, X forward, Y right, Z up),
    so the Rust and C++ converters still write the same bytes.
  - The core's game state is in X-Ray space.
  - Only `noolith-bevy` knows Bevy's space, and it converts in `space.rs` alone.
- **Crates:** `noolith-bevy` may use Bevy's ecosystem (crates.io). Each crate added is named
  in this plan with the reason. `noolith-data` keeps its rule: no third-party crates.
  - Bevy itself, without its default features (22 November): only the ones the game uses
    are listed in `Cargo.toml`, each group with why. Its defaults brought 2D drawing, glTF,
    scenes, gamepads, Bevy's own animation, its sound decoders (Noolith decodes its own),
    the clipboard, system information, Wayland and WebGL's OpenGL backend: 81 crates of the
    lock's 641. A feature the game comes to need is added there.
  - `avian3d` (https://github.com/avianphysics/avian), the physics (Sam's choice over Rapier,
    19 November): its bodies and colliders are Bevy components, it is released with Bevy, and
    it has the move-and-slide a walking player needs. The level's collision so far.
  - Bevy's own `bevy_solari`, patched: a copy of it in `Rust/noolith-bevy/patched/bevy_solari`
    (Sam's call, 20 November, over a fork of its own), taken in place of the crates.io one.
    Bevy's Solari traces only solid surfaces, so leaves and grass cast no shadows under path
    tracing; the patch gives its rays the alpha test Bevy's raster has. It also gives the sun
    about half of the light samples, which Solari shared equally among the sun and every
    lamp, so that daylight isn't all noise on a level with many lamps. Its `NOOLITH.md` says
    what's changed, and how to move it to a new Bevy.
  - `cc` (https://github.com/rust-lang/cc-rs), in the build script only: it compiles the
    repository's LuaJIT (`ThirdParty/LuaJIT`) on Windows, as Unreal's NoolithScript module
    and the C++ script harness did.
- **LuaJIT:** the script engine (`noolith-script`) holds the player's game, so the game
  links LuaJIT from stage 4 on. `Rust/noolith-bevy/.cargo/config.toml` builds the engine
  without a LuaJIT of its own, so Cargo has to be run from `Rust/noolith-bevy` (as
  everything here says to). On Windows x64 the build script compiles the repository's
  copy. Elsewhere its interpreter doesn't fit: `NOOLITH_LUAJIT_LIB_DIR` names the folder
  of a static library of OpenXRay's LuaJIT, which `Converter/ScriptHarness/README.md` says
  how to build and CI builds for itself.
- **Checks:**
  - `.github/workflows/bevy.yml` builds `noolith-bevy`, lints it and runs its tests on every
    push, then draws the test level and the menu on Mesa's CPU Vulkan and puts the
    screenshots in its log (as base64 between `BEGIN <name>.jpg` and `END <name>.jpg`). A
    shader that doesn't compile, or any other error in the game's log, fails it.
  - What needs a GPU or a player is checked by Sam on Windows: each stage says what to try.
- **The log:** what happens every frame or for every object goes to `debug!` or `trace!`;
  `info!` and `warn!` are for what the player needs to see.

## Where Unreal's pieces go

Lines are those of the Unreal files on `unreal-last`, headers included.

| Unreal | Lines | What it did | In Bevy | Stage |
|---|---|---|---|---|
| `NoolithAssetSubsystem` | 1,384 | Where converted data is; the game picked; what to convert before a level loads; textures, materials and meshes loaded and cached | `noolith-game::installs`, `loading.rs` (done); asset caches with the level | 1, 2 |
| `NoolithConversion`, `NoolithProgress` | 1,194 | Installs found (GOG, Steam, Epic, folders added); converting in the background; progress and time estimates | `noolith-game::installs`, `::progress` (`Progress`, `LoadTimes`), `shell.rs`, `loading.rs` (done) | 1, 9 |
| `NoolithSettings` | 166 | Noolith's settings, saved | `noolith-game::settings`: `Settings.ini` in the user's settings folder (done) | 1 |
| `NoolithMenuGameMode`, `NoolithLevelMenu`, `NoolithDebugHUD` | 918 | Noolith's own menu (Play, Install, Settings, Quit); the level picker; textures on screen | `menu.rs`, `ui.rs`, `level.rs`'s corner, `console.rs` (`ShownTexture`), `noolith-game::games` (done) | 1, 7, 9 |
| `NoolithLoadingScreen`, `NoolithTestBootstrap`, `NoolithGameMode` | 642 | The loading screen; the level chosen at start (command line, menu) | `loading.rs`, `console.rs`, `test_run.rs`, the app's states in `main.rs` (done) | 1, 9 |
| `NoolithLevelActor`, `NoolithMeshLoader`, `NoolithTextureLoader`, `NoolithMeshInfo` | 2,471 | A level from `level.json`: cells, trees, collision, lights, `level.spawn` props and player start, static particles, zones | `noolith-game::spawn`, `::collision`, `scene.rs`, `level.rs` (cells, trees, their materials, lamps, grass, props, player start, collision and static particles done) | 2, 8 |
| `NoolithMaterialBuilder` | 1,088 | The base materials: opaque, masked, foliage, terrain (four detail textures by mask), water, glass, grass, sky, particles | `noolith-game::materials`, `::particles`, `materials.rs`, `particles/` and `shaders/` (done for the level's surfaces, the sky and particles; the torch's light in stage 4) | 2, 8 |
| `NoolithLamp`, `NoolithTorch` | 376 | The level's lamps; the player's torch from `[torch_definition]` | `noolith-game::lamps`, `::torch`, `lamps.rs`, `torch.rs` (done but for the beam's spot texture) | 2, 4 |
| `NoolithGrass`, `NoolithGpuGrass`, `NoolithGrass.usf` | 931 | `level.details` placed round the camera in 16 m blocks, on the GPU | `noolith-game::grass`, `grass.rs` (done, placed on the CPU; swaying in the wind to come) | 2 |
| `NoolithEnvironment` | 986 | The day cycle and weather: sun, sky light, fog, the games' sky cube maps and clouds, ambient sounds | `noolith-game::environment`, `environment.rs`, `sky.rs`, `fog.rs`, `exposure.rs` (done but for the ambient sounds, which come with the sound) | 2, 5 |
| `NoolithSurfaces` | 574 | The collision's game materials (what's underfoot); walk-through surfaces removed | `noolith-game::surfaces`, `::collision` (done) | 2, 4 |
| `NoolithSkeletal` | 1,557 | Skinned meshes from `.nmesh`; `.nanim` motions; X-Ray's blending, partitions, FX motions, root motion | `noolith-game::animation`, `models.rs` (done) | 3 |
| `NoolithPhysics` | 894 | Bone physics from `physics.json`; physic objects, doors, hanging lamps | `noolith-game::physics`, `physics.rs`, on Avian (done but for breaking joints and the game materials' friction) | 3 |
| `NoolithCharacter` | 897 | First-person walking, jumping, crouching, sprinting, flying, noclip; held until the level is built | `noolith-game::player`, `player.rs` (done; its hands with theirs) | 4 |
| `NoolithPlayerHud` | 473 | The hands and the item in them, playing the core's motions | `hands.rs` (done: the shot's flash of light, flame, smoke and shells) | 4, 8 |
| `NoolithItems` | 388 | Items lying in the level, picked up and dropped | `items.rs` (done: the level's own, picked up, thrown out by anomalies, and dropped from the inventory) | 4, 6, 7 |
| `NoolithCombat` | 512 | The health of people and monsters; bullets flown as traces; deaths | `noolith-game::bullets`, `bullets.rs` (the bullets and impact particles, done); `noolith-game::health`, `people.rs` (the health and the deaths, done) | 4, 8 |
| `NoolithSound` | 936 | Decoded `.ogg` as 3D sounds; footsteps; reverb from `level.snd_env` or the space around | `noolith-game::sound`, `::reverb`, `sound.rs` (done; the reverb is Noolith's own, as Bevy's audio has none) | 5 |
| `NoolithScripting`, `NoolithScriptEngine` (NoolithScript) | 2,790 | The script engine per game; a new game at level load; the actor's binder every frame; the weapon, hands and UI through the engine | `scripts.rs`, on `noolith-script` (LuaJIT in the build): done (with `game_ui`) | 6, 7 |
| `NoolithScriptEffects` | 389 | The scripts' `sound_object` and `particles_object` | `noolith-game::script_sounds`, `::particles`, `script_effects.rs` (done: sounds, particles and post-process effectors) | 6, 8 |
| `NoolithPopulation`, `NoolithServerEntities` | 1,200 | The game's config and characters; A-Life objects online as models walking the level graph | `people.rs` (online, walking, the dead as corpses, their health: done) | 6 |
| `NoolithAnomalies` | 881 | Zones with their particles, sounds, lights and blowouts | `anomalies.rs` (done: the zones, what they do to the player and to what else is in them, sounds, lights, particles and the visual zones' models) | 6, 8 |
| `NoolithGameUi` | 1,544 | X-Ray's UI drawn from the core's draw list; mouse and keys; videos; saved games; the games' main menu, HUD, PDA, inventory | `noolith-game::game_ui`, `game_ui/` (done) | 7 |
| `NoolithParticles`, `NoolithGpuParticles`, `NoolithParticles.usf` | 3,629 | `particles.xr` effects simulated on the GPU (or the CPU) and drawn as sprites | `noolith-game::particles`, `particles/`, `shaders/particle.wesl`, `shaders/particles_prep.wesl`, `shaders/particles_sim.wesl` (done: GPU compute simulation and sprite pools, with CPU fallback) | 8 |
| `NoolithGpuTextures`, `NoolithTextures.usf` | 520 | The converter's texture enhance pass on the GPU | `gpu_textures.rs`, `shaders/texture_enhance.wesl`, with CPU fallback in `noolith-data::texture_enhance` (done) | 9 |
| `NoolithTestRunner`, `NoolithTestLevelBuilder` | 867 | `noolith.Test`: convert, load, screenshot, commands, quit, for unattended checks | `noolith-game::console`, `console.rs`, `test_run.rs` (`--test`, `--cmd`) (done; editor level builders left out) | 9 |
| `NoolithNaniteImport`, `NoolithImportedAssets`, `NoolithTextureImport`, `NoolithBaseMaterials` | 637 | Editor imports (Nanite meshes, streaming textures), base material assets | Not ported: Unreal's editor only | |

## Stages

Each stage ends with something Sam can try on Windows.

1. **The game shell.** Settings, the data root and the converted games, converting an install
   from inside the game with its progress, Noolith's menu (Play, Install, Settings, Quit), the
   loading screen, and the command line (`noolith-bevy [game] [level]`).
   - **Try:** convert a game from the menu, then pick a level.
2. **The level, whole.** Materials (bump maps, terrain detail, water, glass, foliage), lamps,
   grass, the weather and sky, collision cells and surfaces, and the level's props, player
   start and static particles placed.
   - **Decide:** Solari has no point or spot lights yet, and X-Ray's interiors are lit by
     lamps. For now each lamp is a small glowing ball under Solari, which it traces but
     doesn't draw, giving off the lamp's light (the raster renderer has real point lights).
3. **Models and animation.** Skinned models and X-Ray's motion blending, then bone physics and
   physic objects.
   - **Decided:** the physics crate is Avian (19 November).
4. **The player.** Walking with collision, the torch, the hands and weapons, items in the
   world, bullets and health.
5. **Sound.** 3D sounds, footsteps, ambient sounds and reverb.
6. **The game.** The script engine in the game, with LuaJIT built for Windows. A new game, the
   actor's binder, A-Life objects online, anomalies and the scripts' effects.
7. **The game's UI.** The draw list drawn with the games' textures and fonts, input to the
   core, videos, saved games, the main menu, HUD, PDA, inventory, talk and trade.
8. **Particles.** The core's CPU simulation as sprites, then the GPU simulation as a compute
   shader.
9. **Tools.** Unattended test runs, a console for Noolith's commands, and GPU texture
   enhancing.

When the game no longer needs the comparisons with the C++, the C++ core goes (Sam's call).

## Done

- **Stage 0, the viewer (19 November):** a converted level's cells, trees and textures, the sun
  and an atmosphere sky, Solari lighting (or `--raster`), DLSS Ray Reconstruction (`dlss`), and
  a free camera.
- **Unreal removed (19 November):** the C++ reference moved out of `Source/`
  (`Converter/ScriptCore`, `ThirdParty/`), then Unreal deleted.
- **Stage 1, the game shell (19 November):** built and tested by CI, and in use since.
  - The core's part is a new crate, `noolith-game`: progress, settings, installs, and the
    converted games.
  - The Bevy part:
    - Noolith's menu (Play, Install games, Settings, Quit);
    - converting in the background, with its progress in the corner;
    - the loading screen, which converts a game again first when its data needs it;
    - the level, with its corner and Escape back to the menu;
    - the command line.
  - Left out: the level picker's drop-down (the Play page does its job). The games' own main
    menus (stage 7) and the load times and test runner (stage 9) are done below.
- **Stage 2, the level (begun 19 November):**
  - In the core (`noolith-game`): which material a surface gets and how shiny it is
    (`materials`), the lamps (`lamps`), the surfaces under the level (`surfaces`) and the
    grass's placement (`grass`).
  - In Bevy:
    - X-Ray's bump maps (`shaders/surface.wesl`), the terrain's four detail textures by its
      mask with their bumps, projected from the sides on steep ground (`shaders/terrain.wesl`),
      water with Unreal's waves (`shaders/water.wesl`), glass, and leaves that let light
      through (the leaves' light under `--raster` only, for now);
    - the lamps, as point lights or as glowing balls for Solari (`lamps.rs`);
    - the grass round the camera (`grass.rs`), made on another thread;
    - the level lit in Unreal's units: a sun of 10 lux, lamps of 5, of which the nearest eight
      cast shadows;
    - the day and the weather (`noolith-game::environment`, `environment.rs`): the game's clock,
      its weathers blended hour by hour and changing by themselves in Call of Pripyat, the
      sun turned and coloured by them, X-Ray's sky (its cube maps and clouds) drawn into cube
      maps each frame for the view and for the light (`sky.rs`, `shaders/sky.wesl`), and the
      fog, Bevy's under its own lighting and a pass of our own under Solari (`fog.rs`);
    - Unreal's eye adaptation (`exposure.rs`): Bevy's auto exposure set as Unreal's was,
      bringing the average light to half X-Ray's own brightness (Unreal's 18% grey less half
      a stop made an afternoon look like dusk here; X-Ray's full brightness was too bright on
      the games' levels), moved by the Exposure setting (Unreal's
      `noolith.Exposure`), and ACES tonemapping, which Unreal's filmic tonemapper follows.
      With Eye adaptation off the exposure is fixed;
    - the picture's finish (`picture.rs`), settings of the Bevy front end's own, as a
      post-processing injector such as ReShade gives a game: Bloom (Bevy's natural bloom,
      0.1 by default), Sharpening (AMD's contrast adaptive sharpening, 0.3 by default, which
      takes back some of what DLSS or the temporal anti-aliasing soften), Saturation (Bevy's
      colour grading) and Contrast, a pass of our own over the tone-mapped picture about the
      screen's middle grey (`shaders/contrast.wesl`): Bevy's grading takes contrast about
      0.5 of the light before tone mapping, far above most of a level's, and even 1.1
      crushed Zaton's shadows to black;
    - Noolith's settings over the level (Escape), with Path tracing among them: the level is
      drawn again as they change, from where the camera is;
    - the props of `level.spawn` where they stand, and the camera at its player start, at
      the eyes' height (`noolith-game::spawn`, `scene.rs`): items, physic objects and hanging
      lamps stand still until the items and physics come, anomalies wait for stage 6, and
      people and monsters come with the simulation;
    - the collision (`noolith-game::collision`, `scene.rs`): the collision cells without what's
      walked through (bushes, grass) as Avian's triangle meshes, and a box round each prop
      bigger than a bottle, doors left out.
  - Checked by CI: `--screenshot` takes a screenshot and quits, and CI draws a test level
    made of nothing from the games (`make_test_level` in `noolith-game`'s examples) with
    Solari and without, on Mesa's CPU Vulkan, and prints the pictures in its log.
  - **Try:** a level with and without path tracing: the terrain's details, bumps on walls,
    water, glass, leaves, the lamps indoors, and grass round the camera. It starts at the
    player start, with the level's props (boxes, barrels, furniture, items) about. The sky and
    the sun
    move with the game's clock (the Game time speed setting makes it faster), and the fog
    closes in with the weather.
- **Stage 3, models and animation (begun 21 November):**
  - In the core (`noolith-game::animation`): the animation sets (.nanim), the blends and
    their mixing on each bone as X-Ray does it, motions on their partitions fading in and
    out, FX motions, root movers, the idles, walks and deaths a model has, and which sets a
    model plays.
  - In Bevy (`models.rs`): a model is an entity with one below it for each bone, and its
    sections are meshes skinned to them. The level's skinned props with motions play their
    idle (people and monsters come with the simulation, stage 6).
  - Solari can't trace skinned meshes, so an animated model casts no shadow under it; it
    is drawn and lit. Under Bevy's own lighting it casts one.
  - Physics (`noolith-game::physics`, `physics.rs`): the level's physic objects and hanging
    lamps are rigid bodies in Avian. A skeleton model gets X-Ray's shell from the bones'
    physics in physics.json: a body for each bone with a shape and a joint, hinges, balls and
    sliders with their limits between them, and the spawn's fixed bones held still (a door's
    frame, a lamp's hook). Its bones ride on the bodies, and its sections are skinned to
    them. Other models get X-Ray's box round them. An object that isn't spawned active sleeps
    until something touches it. A hanging lamp's lights are on its light bones.
  - Checked by CI: the test level has a skinned post whose idle bends it at its middle, and
    its crates are physic objects; boxes falling, sleeping and a door's leaf on its hinge
    are run by Avian without a window (`physics.rs`'s tests).
  - The player pushes what it walks into (`noolith-game::player::push`): a door swings, a
    box slides. X-Ray's actor is a body of 80 kg among the others, so the body moves off at
    the speed the two would share. (Unreal's character pushed with its engine's fixed
    forces, never tried there: they would throw a 10 kg box off at 12 m/s.)
  - Still to come: joints that break, the game materials' friction and bounce, and
    a spot lamp's cone under Solari (its light is a glowing ball there).
  - **Try:** `--character actors\stalker_neutral\stalker_neutral_1` puts a stalker in front
    of the player start, in his idle; add `,norm_walk_fwd_0` (or another motion's name)
    for a motion. Monsters are under `monsters`.
- **Stage 4, the player (begun 19 November):**
  - In the core (`noolith-game::player`): Noolith's character and the velocity rules of
    Unreal's character movement it was set up with: walking, sprinting, crouching, jumping,
    flying and noclip, the view, footsteps a stride apart, and wading.
  - In Bevy (`player.rs`): a capsule moved through Avian's colliders with them: along floors
    and ramps, up steps of 45 cm, held by walls, falling off edges. It waits for the level's
    collision, then stands at the player start (or near the middle of a level without one).
    Bevy's free camera is gone: flying is the player's own.
  - Checked by CI: the player is walked through a small level of colliders without a window
    (`player/walking.rs`).
  - The torch (`noolith-game::torch`, `torch.rs`), switched with L: the game's own beam,
    range and colour from its `[torch_definition]`, lagging the view as X-Ray's does, with
    its omni. A spot light with shadows under Bevy's own lighting; under Solari, which has no
    spot lights, a glowing disc in a hood that keeps its light to the beam's cone, traced
    and not drawn. The beam's spot texture isn't used yet (Bevy's lights take none), and
    its click is the game's `snd_turn_on` and `snd_turn_off`, where it has them.
  - The player's game (`game.rs`, on `noolith-script::player::PlayerGame`, which is what
    Unreal's script engine kept in plain C++): a new game's actor with its condition and its
    things, kept from level to level of the same game. Each frame it is told where the
    player is and how it moves; its condition limits the walk and the sprint, and death
    sinks the view. The weapon in hand fires, reloads and changes its fire mode by the
    game's own default keys (`keys.rs` gives Bevy's keys as X-Ray's): its sounds play, its
    recoil turns the view, its zoom narrows it. Until the scripts run (stage 6) there is no
    engine to hand the game to, so only the weapon's keys do anything, and the inventory,
    the HUD and the menu a death brings up come with the games' UI (stage 7).
  - Checked by CI: a game of one rifle is played without a window (`game/tests.rs`): the
    slot's key takes it out, the trigger fires it at its rate, the zoom narrows the view.
  - The hands and the item in them (`hands.rs`): the hands' model in front of the view and
    the item's on the bone that holds it, where the item's hud section puts them, or
    Shadow of Chernobyl's whole model with the hands in it; both play the motion the game's
    hud names, and tell it how long each runs. They are read when a weapon is first taken
    out. Three things are X-Ray's where Unreal's front end differed: the hands are drawn
    with X-Ray's own field of view for them (0.45 of the view's, which is what puts a
    weapon where the games have it: Unreal's were small and far), they play from their own
    animation sets alone (Unreal's looked a motion up in the item's first, which moves none
    of their bones), and the item plays its own motion where the hud line names one after
    the hands' (`anm_idle_empty = pm_idle, pm_opened`), or else its "idle" under a motion
    it hasn't. With the magazine empty a weapon plays its sections' `_empty` motions and
    its last round `anm_shot_l` (the pistols' slide stays back), and a magazine fired out
    is reloaded (`switch2_Empty`'s `TryReload`), which neither Unreal's front end nor the
    C++ did. The bones of
    the scope, silencer and grenade launcher a weapon hasn't on are hidden
    (`WeaponParams::hud_addon_bones`), which Unreal's didn't do. They are drawn small and near the
    eye, so that they stay in front of a wall stood against, as X-Ray's own depth range for
    them keeps them (`raster-wall` in CI). A shot lights what's round the barrel's end for
    the weapon's `light_time`, in its `light_color` out to its `light_range`, as X-Ray's
    does (Unreal's faded it out over that time): a point light, or under Solari a glowing
    ball. The hands sway as the view turns, lagging behind it and catching up over a fifth
    of a second (`PlayerHud::sway`, X-Ray's `update_inertion` with its defaults), which
    Unreal's didn't. Aiming brings the hands
    up over the weapon's `zoom_rotate_time`, by the item's `aim_hud_offset_pos` and
    `aim_hud_offset_rot`, so that the sights come to the eye (`PlayerHud::aim_offset`):
    Unreal's stayed at the hip.
  - Checked by CI: the test game has a made-up gun and hands, in its screenshots
    (`raster-gun`, `solari-gun`).
  - The bullets (`noolith-game::bullets`, `bullets.rs`): each shot flies as X-Ray's bullet
    manager has it, its stretch of the frame traced by Avian's rays against the level's
    collision, the props and what the physics moves. A surface stops it, turns it or lets
    it through by its game material; a loose thing is pushed; the impact sounds as the pair
    of the bullet's material and the surface's has it. Checked by CI in a small world of
    colliders without a window, and by a screenshot with the trigger held (`raster-fire`).
  - The items lying in the level (`items.rs`): the level's own (`noolith-game::spawn`
    sorts them out with their sections and a key each), unless taken before, are objects
    the physics moves, asleep until touched. The game's world of items
    (`noolith_data::game::world`) is told where they are, says which one the player could
    pick up (within 2 m, near the view's line, nothing in the way), and the use key (`F`)
    takes it into the player's things, with the inventory's sound. Checked by CI without a
    window (`items/tests.rs`), and the test level has a box of ammunition lying in it.
  - Still to come: bullets hitting the player (when the people shoot), and the impacts'
    wallmarks.
  - **Try:** walk round a level: stairs, slopes, doorways, jumping onto and off things,
    crouching under them. F2 flies, F3 flies through walls. L switches the torch: try it
    indoors and at night, with and without path tracing. `2` or `3` takes out the pistol
    or the rifle (Call of Pripyat starts you with both): it should sit as it does in the
    game, come up and go down, kick when fired and be reloaded with `R`; the right mouse
    button should bring its sights to the middle of the view.
- **Stage 5, the sound (19 and 20 November):** checked by the tests, the game's log on real
  levels, and by ear (21 November, when a level's hundreds of anomaly hums playing at once made
  it choppy; loops out of earshot now wait).
  - In the core (`noolith-game::sound`): where a game sound's file is, the decoded sounds
    kept within 256 MB, a 3D sound's fade between X-Ray's minimum and maximum distances, and
    the footstep of the surface underfoot (the actor's material pair in gamemtl.xr), and the
    level's static sounds (level.snd_static) with when each plays, as X-Ray's level sound
    manager decides it, and the weather's ambient channels (`CEnvAmbient`).
  - In Bevy (`sound.rs`): the decoded samples as a sound source of Bevy's audio, heard left
    and right by Bevy and faded by X-Ray's distances; the player's footsteps, landings, and
    wading through water; the level's static sounds, started within hearing and through
    their hours of the game's day; the weather's ambient sounds, each channel of the hour's
    set playing a sound somewhere round the listener now and then.
  - Reverb (`noolith-game::reverb`): the listener's sound environment is the preset
    level.snd_env gives there, or without one (most levels) the space judged from the level
    round the listener: a room, a house, a plant, a corridor, a yard, or open ground with
    none. Unreal gave the preset to its own reverb effect. Bevy's audio has none, so every
    sound goes through a reverb of Noolith's own (a Schroeder reverb), set from the preset's
    decay time, HF ratio, diffusion, delays and gains, at half the Reverb setting as
    Unreal's was. It follows the same numbers, not Unreal's reverb sample for sample.
  - **Try:** walk, run and crouch over earth, grass, metal, wood and water, and jump down
    from something: the steps should be the surface's, from under you. Zaton's frogs sing
    by its ponds (`--camera -69,-4,455,0,0` stands by some). Indoors, steps and shots
    should ring as the room is big; the log (at `debug`) names the environment.
- **Stage 6, the game (begun 21 November):**
  - The script engine in the game (`scripts.rs`, the port of `UNoolithScriptSubsystem`):
    every level entered starts the game's scripts from the beginning, as X-Ray does when it
    loads one. While the level loads, a new engine loads the game's scripts and makes a new
    game from all.spawn; once the player stands in the level, the player's game is the
    engine's actor and the actor's object is spawned there, its binder run every frame
    where the player is, with A-Life's frame round it. The scripts' `level.set_weather`
    drives the weather from then on, and `level.disable_input` holds the player's controls.
    The settings Game scripts and A-Life turn them off, as `noolith.Scripts` and
    `noolith.ALife` did.
  - The engine's host for a game being played is the core's (`noolith-script::game_host`):
    the files with the configs kept once read, the scripts' clock, the game's time from
    alife.ltx's start date and the films' lengths, which `noolith-ffi`'s host did. What the
    front end shows and plays it asks of the front end's own host.
  - A-Life's people and monsters (`people.rs`): each that comes online round the player is
    its model, a few a frame, put on the floor where it comes online and then where the
    simulation walks it, walking, running or standing. A dead one is X-Ray's corpse, its
    model limp on its bones' physics; Unreal played a death motion on it, the first by name,
    which left stalkers standing and monsters in their bind pose. The core's `play_death`
    now tries a stalker's `norm_death_*`, then `stand_die_*`, then `death_*`, for those
    killed later. The models read while the level is played (the hands', the people's) are
    one library (`models::RuntimeModels`). On Zaton's start: the corpses of the story's
    scenes at once, and the squads walking near within a minute.
  - The anomalies (`anomalies.rs`, the port of `UNoolithAnomalySubsystem`): each zone of the
    level's spawn runs as the core's `Zone` (X-Ray's `CCustomZone` and its kinds); its hits
    go to the player's game, its pull draws the player in, an ameba zone holds the player
    back, its sounds play where they are (its idle hum going round while it's on), and its
    idle and blowout lights shine, the idle one in its light animation's colours. The
    player is a physics shell holder to the zones, as X-Ray's actor is, so a mincer takes
    the player who walks into it (Unreal's never did). Zaton has 430.
  - What else is in them: a zone feels the people and monsters, alive or dead, and the
    loose objects with a skeleton's bodies (`physics::Loose`), the items among them and
    artefacts as artefacts, each sorted into 16 m cells of the level so that a zone only
    looks at what is near it. Its hits go to the people's health and push the bodies they
    hit, its pulls push, a gravitational zone's lift draws a body to its point and holds it
    there, then lets it go or throws it, and a no-gravity zone turns gravity off for a body
    (the player keeps a tenth of it, as Unreal's). The artefacts it throws out come into the
    level as items (`items::throw_out`), and a visual zone's model (Zaton's burning fuzz)
    plays its idle cycle and the cycles its zone asks for. The zones' lights only shine
    within 80 m of the camera: Zaton's 430 point lights took some 450 ms of every frame
    under `--raster`. On Zaton: the story's corpse in the gravitational mine by the barge
    is drawn to its middle and thrown at each blowout. Not yet seen: an artefact thrown
    out. Still to come of them: the blowout's wind and the camera's effector.
  - Their health (`noolith-game::health`, the port of `UNoolithHealthComponent`): X-Ray's
    condition from each one's section, starting at the health the simulation has for it,
    its wounds bleeding on the game's clock. A living one has a body for the bullets, a
    capsule round its model as Unreal's was (kinematic here, so it stands in the player's
    way too). A bullet meeting it is hit as its body's material has it (a stalker's
    `creatures\human`, a monster's `creatures\medium`), on the bone of its model nearest
    the hit, and goes through it once at most. When one dies its death goes to the
    simulation (and the scripts' `on_death`), with who hit it last as the killer, and its
    model falls limp from the pose it was in; its health goes back to the simulation when
    it goes offline. On Zaton: five rifle bullets kill a stalker of the first squad that
    comes up, killed by the actor.
  - The scripts' sounds and post-process effectors (`script_effects.rs`, the port of
    `FNoolithScriptEffects`' sounds and of `SetScriptPostProcess`): a `sound_object`'s
    parts (its delay, its tails one after another; a loop has none) and whether it still
    plays are the core's (`noolith-game::script_sounds`), which the engine's host answers
    from at once; each part plays as a game sound of its own, where it is unless its file
    is stereo, and is retuned or stopped as the scripts ask. The sum of the effectors the
    engine runs (`level.add_pp_effector`, the night vision) is X-Ray's combine over the
    tone-mapped picture, a full-screen pass (`shaders/script_post.wesl`, Bevy's
    `FullscreenMaterial`): double vision, grey, a colour's gain and offset, and noise.
    Their blur and colour maps aren't drawn, and a deferred stop doesn't fade out. On
    Zaton's start the PDA's new-objective chime plays.
  - Still to come: bullets hitting the player (when the people shoot).
  - The people's models are read on worker threads the first time one comes online
    (`RuntimeModels::ask`), where Unreal read them on the game's thread, a hitch of 80 to
    370 ms each: until its model is there, one coming online waits, and the frames go on.
    On Zaton's start four are read at once in some 1.2 s.
- **Stage 7, the game's UI (22 November):**
  - In the core (`noolith-game::game_ui`, `noolith-script::game_host`, `noolith-data::texture`):
    `build_quad_batches` turns the UI core's `DrawQuad` list (`1024x768` UI space) into vertex
    and index buffers grouped by texture, blend mode and scissor rectangle, with 90-degree UV
    quarter-turns, clockwise quad rotation, mirrored whole-texture UVs and sRGB-to-linear vertex
    colours; `scissor_pixels` clips to the camera's viewport; `parse_console_command` and
    `new_game_level` decode the menus' `start`, `save`, `load`, `load_last_save`, `disconnect`
    and `quit` commands; `usable_in_view` picks the person, corpse, stash or scripted prop in
    front of the eye (`PersonInView`); `MenuMusic` and `DeathMenuTimer` run the main menu's
    tracks and the four-second wait after death; `GameHost` reads `.ntex` header sizes and
    restores saved game dates.
  - Drawing and video (`game_ui/render.rs`, `shaders/game_ui.wesl`, the port of
    `SNoolithGameUi`): a single render pass over the active camera (`Core2d` on the launcher,
    `Core3d` over the tone-mapped level, right before Bevy's own `ui_pass` so Noolith's loading
    screen, settings overlay and status lines stay on top), with normal and additive
    (`hud\add-alpha`) blending, hardware scissor rects, `.ntex` UI atlases and bitmap fonts,
    `$white`, and Theora `.ogm` (and `#alpha.ogm`) surfaces decoded into dynamic `Image`s,
    looping on menus and holding the final frame on `CUISequencer` tutorial films.
  - Menus, HUD, dialogs, input and saved games (`game_ui/mod.rs`, `scripts.rs`, `menu.rs`,
    `game_menu.rs`, the port of `UNoolithGameUiSubsystem`):
    - Each scripted game on Play has a **Main menu** button that starts its scripts without a
      level and opens its `MAIN_MNU` (`ui_main_menu.script`), hiding Noolith's launcher, playing
      its menu music (`<track>.ogg` or split `<track>_l`/`_r.ogg`), and saving its options and
      key bindings to `User/<game>/user.ltx`. Quit returns to Noolith's launcher.
    - In a scripted level, `Escape` opens the game's own pause menu over the paused level
      (pausing scripts, A-Life, the actor, the weather's clock and Avian's `Time<Physics>`),
      while `F10` and the corner's **Settings** button open Noolith's own path-tracing and
      picture settings (`Escape` still opens them in a level with no scripts). Death opens the
      game's menu after four seconds.
    - Saved games (`Saves/<game>/*.scop` or `*.sav`, plus `F5` quick-save and `F9` quick-load)
      save and restore the level, where the player's feet stand and look, the game's date, time
      of day, weather and difficulty, the actor's inventory and condition, and the levels'
      items.
    - Over a level, the HUD (health, stamina, ammo, crosshair, scope overlay hiding the hands,
      pick-up icon and use tips), inventory (`I`, with items thrown out spawned into the level),
      PDA (`P`), talk, trade, corpse and stash search (`F` before floor item pick-up), scripted
      `use_object` callbacks, and `game.start_tutorial` sequences run with `1024x768` mouse,
      wheel, DIK key press/release/hold and text input, unlocking the cursor while a menu or
      dialog is open.
  - Checked by CI: headless Bevy tests (`game_ui/tests.rs`, `game_ui/render.rs`) run a scripted
    `MAIN_MNU` through LuaJIT into `GameUiDrawList`, start a new game on `Enter`, round-trip a
    `.scop` saved game across pose, inventory and world items, pause and unpause
    `Time<Physics>`, and open the menu four seconds after death.
  - **Try:** on Play, click **Main menu** beside `cop_original` (its background video, music,
    Options and New game), or in Zaton press `I` for the inventory, `P` for the PDA, `F` to
    talk to stalkers at Skadovsk or search a body or stash, `F5` and `F9` to quick-save and
    quick-load, `Escape` for the game's pause menu, and `F10` for Noolith's settings.
- **Stage 8, particles (22 November):**
  - In the core (`noolith-game::particles`, `noolith-game::surfaces::gather_particle_region`):
    reading `particles.xr`, classifying sprite shaders (`particles\blend`, `particles\add`,
    `particles\alpha_add`, leaving out `distort` heat-haze passes), sub-millisecond frame clock
    carry (`FrameClock`), CPU billboard/path-aligned/world-aligned sprite vertex expansion
    (`SpriteBatch` with gamma-to-linear `pow(c, 2.2)` colours), `particles_object` script handle
    state (`ScriptParticles`), `40 m x 60 m x 40 m` 2 m-grid level collision regions including
    passable bushes, and `GpuParticles` frame command merging, `(buffer, dword)` write
    deduplication and status tracking.
  - Sprite drawing and CPU simulation (`particles/mod.rs`, `shaders/particle.wesl`, the port of
    `UNoolithParticleSubsystem`, `ANoolithParticles` and `M_NoolithParticle*`): unlit two-sided
    premultiplied-alpha quads (`NotShadowCaster`, `NoFrustumCulling`, `enable_raytracing = false`
    so Solari never traces them as solid cards) scaled to `SUN_LUX / pi * view.exposure`, pausing
    and hiding when `noolith.Particles` is off, while the game is paused, or beyond
    `noolith.ParticleDistance` (`150 m` default). One-shot effects despawn once finished; static
    level effects (`keep = true`) stay silent in place.
  - GPU compute simulation (`particles/gpu.rs`, `shaders/particles_prep.wesl`,
    `shaders/particles_sim.wesl`, the port of `FNoolithGpuParticles` and `NoolithParticles.usf`):
    `write_cs`, `player_cs`, `effect_main_cs`, `effect_child_cs` and `player_finish_cs` run in
    `RenderGraph` before `camera_driver` within baseline 8-storage-buffer limits, stepping up to
    64 threads per emitter with keyed `ParticleRandom` sequences, 2D-grid triangle ray picks and
    child emitter pools, writing 6 `Rgba32Float` texels per slot for static power-of-two quad
    pools, and reading player completion back through a 4-slot async `map_async` staging ring
    in `RenderSystems::Cleanup` (falling back automatically to the CPU simulator when
    `noolith.GpuParticles` is off or compute limits are absent).
  - All five game particle producers are wired: `level.ps_static` static level emitters
    (`scene.rs`, `level.rs`), anomaly idle/disabled, blowout/entrance/hit/shield, per-object and
    artefact effects (`anomalies.rs`), weapon muzzle flame, smoke and ejected shell particles on
    the hands (`hands.rs`), bullet surface impact particles oriented along the hit normal
    (`bullets.rs`), and Lua's `particles_object` (`scripts.rs`, `script_effects.rs`).
  - Checked by CI: core tests (`noolith-game/src/particles.rs`, `surfaces.rs`), headless Bevy
    tests (`particles/tests.rs`), and `make_test_level`'s colliding `zones\test_brazier` static
    emitter and `pfx\test_flash` muzzle flash in CI's screenshots.
  - **Try:** walk round Zaton's campfires, steam vents and anomaly fields (such as the
    gravitational, burner and electro anomalies), fire a rifle or pistol at walls, metal and
    earth to see muzzle flame, smoke, shells and surface sparks, and toggle **Particles**,
    **GPU particles** and **Particle distance** in Noolith's settings (`F10`).
- **Stage 9, tools (23 November):**
  - In the core (`noolith-game::console`, `noolith-game::progress::LoadTimes`,
    `noolith-game::settings`, `noolith-game::installs`): command tokenization preserving quotes and
    raw Lua/path tails, `Tab` prefix completion across commands and `noolith.*` settings,
    `noolith.Test` / `--test` option parsing (`reconvert`, `noplay`, `shot[=s]`, `cmd=[s:]<c>`,
    `endplay[=s]`, `quit`) and target resolution, `.ntex` batch validation (`audit_textures`),
    per-stage level load timing (`LoadTimes`, toggled by `noolith.LoadTimes`), and the
    `gpu_textures` callback hook (`noolith.GpuTextures`).
  - GPU texture enhancing (`gpu_textures.rs`, `shaders/texture_enhance.wesl`, the port of
    `NoolithGpuTextures.cpp` and `Shaders/NoolithTextures.usf`): `upscale_cs` (4x4 Catmull-Rom
    wrapping bicubic), `sharpen_cs` (3x3 unsharp mask and mid-grey contrast), `downsample_cs`
    (2x2 box-filtered mip chain) and `compress_cs` (range-fit BC1, BC3, BC4 and BC5) run on
    `RenderDevice` / `RenderQueue` with reusable GPU scratch buffers during background conversions,
    falling back to `noolith_data::texture_enhance` on the CPU when `noolith.GpuTextures` is off
    or a texture exceeds device limits.
  - Developer console, debug texture viewer and unattended runner (`console.rs`, `test_run.rs`,
    `main.rs`): `` ` `` (`Backquote`) toggles the console overlay (`ArrowUp`/`ArrowDown` history,
    `Tab` completion, scrollable log), supporting every runtime `noolith.*` command (`Levels`,
    `ListLevels`, `LoadLevel`, `MainMenu`, `DetectGames`, `Convert`, `AddGame`, `RemoveGame`,
    `Fly`, `Noclip`, `Goto`, `Time`, `Weather`, `PlaySound`, `SoundEnv`, `ShowTexture` on-screen
    preview with optional alpha, `TestTextures`, `SpawnModel`, `SpawnCharacter`, `PlayMotion`,
    `PlayParticles`, `ClearCache`, `Lua`, `CheckScripts`, `ScriptReport`, `ScriptProfileNow`,
    `ALifeReport`, `ResetScripts`, `Key`, `UiQuads`, `Shot`, `Later`, `EndPlay`, `Test`), every
    `noolith.*` setting and developer variable (`LoadTimes`, `ScriptProfile`, `ScriptLog`), plus
    CLI `--cmd <command>` and `--test <spec>`.
  - Checked by CI and GPU tests: core unit tests (`noolith-game/src/console.rs`, `progress.rs`),
    headless Bevy console and `ShowTexture` tests (`console.rs`), and GPU vs CPU BC1/BC3/BC4/BC5
    `enhance_texture` comparison (`gpu_textures.rs`).
  - **Try:** press `` ` `` in a level or on the menu, type `help`, `noolith.Time 21:30`,
    `noolith.Weather default_rain`, `noolith.ShowTexture wood/wood_board1`, `noolith.ScriptReport`
    or `noolith.ALifeReport`, or run `--test "cop_original zaton shot=5 quit"` from the command
    line.

## Running it

You need a GPU with hardware ray tracing (an NVIDIA RTX card, for one), Rust 1.100 or later
with the MSVC toolchain, and Visual Studio's C++ build tools (the build compiles LuaJIT). From
a command prompt:

```
cd Rust\noolith-bevy
cargo run --release
```

On an RTX card, build with DLSS Ray Reconstruction instead (`--features dlss`; its setup is
under [DLSS Ray Reconstruction](#dlss-ray-reconstruction)), and keep the feature on every
build: switching it on or off rebuilds much of Bevy. The first build takes several minutes;
close the game before building again, as Windows won't let a running program be replaced.

The game opens on Noolith's menu:

- **Install games** lists the games found through GOG, Steam and Epic. A game they don't know
  (Anomaly, a copy installed by hand) is added with the folder box. Convert converts it in
  the background, with its progress in the top-left corner.
- **Play** lists every converted level by game, with a **Main menu** button beside each game
  that has scripts to open the game's own main menu.
- **Settings** has Noolith's settings, saved as they change: among them path tracing, eye
  adaptation and exposure, the picture's finish (bloom, sharpening, saturation and contrast),
  the field of view, the volumes, and the game's scripts and A-Life.
- In a level, `Escape` opens the game's own pause menu (Save, Load, Options, Quit), and `F10`
  (or the corner's **Settings** button; `Escape` too in a level without scripts) opens Noolith's
  settings over the level: what changed is drawn from where you are. The corner's **Launcher**
  button goes straight back to Noolith's menu.

Converted games are kept in the nearest `ConvertedData` folder above the program or the
current folder: the repository's own, when it runs from here. With none, they go to
`%LOCALAPPDATA%\Noolith\ConvertedData`. A game already converted by the Unreal version works
as it is, converted again only where it needs to be. The settings and the added game folders
are in `%APPDATA%\Noolith\Settings.ini`.

The command line can skip the menu:

```
cargo run --release -- cop_original zaton
cargo run --release -- --data D:\Noolith\ConvertedData soc_original l01_escape
```

The first argument is either a game folder under `ConvertedData` or a converted game's own
folder. The converter program (`cargo run --release -p noolith-converter` in `Rust`) still
converts from the command line too.

The first build takes a while: Cargo builds Bevy. Problems with a level, such as missing
textures (drawn grey), are in the log when it loads.

`--benchmark <seconds>` with a level times its frames, to compare builds and settings on the
same GPU (`benchmark.rs`): it runs the level for five seconds, times every frame for the
seconds asked without waiting for the screen, then logs how fast they were, how long the
game's own systems took of a frame, what the GPU and the renderer spent on each pass
(Solari's are `solari_lighting/...`) and how many meshes were drawn and traced, and quits.
`--camera` gives it the same view each time.

Controls:

- The mouse looks round (the game holds the cursor; menus and dialogs let it go).
- `W` `A` `S` `D` walk, `Shift` sprints, `Space` jumps and `Ctrl` crouches.
- `` ` `` (`Backquote`) opens and closes Noolith's developer console (`Tab` completes commands and
  `noolith.*` settings, `Up` and `Down` recall history, `help` lists them).
- `F2` (or `noolith.Fly`) flies and lands again: `Space` or `E` up, `Ctrl` or `Q` down, `Shift`
  faster. `F3` (or `noolith.Noclip`) flies through walls.
- `L` switches the torch.
- The game's keys follow `configs/default_controls.ltx` and any bindings saved in `user.ltx`:
  `1` to `6` take a slot's weapon out or put it away, the left mouse button fires, the right
  aims, `R` reloads, `9` and `0` change the fire mode, `I` opens the inventory, `P` opens the
  PDA, `F` talks, searches a body or stash, or picks up the item you look at, `F5` quick-saves,
  `F9` loads the latest save, `Escape` opens the game's pause menu, and `F10` opens Noolith's
  settings.

`--raster` draws with Bevy's ordinary lighting and shadow maps in place of Solari. Use it on
a GPU without ray tracing, or to compare the two.

`--camera <x,y,z,yaw,pitch>` starts the player flying, its eyes at a place in the game's own
space (metres, y up), turned to the right and up by degrees. Without it, the player stands at
the level's player start. A level without one (one entered only from another, such as
jupiter_underground) starts where a level changer on another level of the game brings the
player; failing that, on the ground nearest the middle of the level.

`--screenshot <file.png>` saves a screenshot of the level (or of the menu, with no level
given) some seconds after it shows, once no shader is still compiling, and quits;
`--torch` starts with the torch switched on, for the screenshots, and `--weapon <slot>`
with a slot's weapon in hand (2 the pistol, 3 the rifle); `--fire` holds its trigger
and `--aim` aims it.

`--character <model>[,<motion>]` puts a skinned model 3 m in front of the player start,
playing a motion or its idle (Unreal's `noolith.SpawnCharacter`).

`--cmd "<command>"` (repeatable) runs a console command on start (or once the requested level
enters play), and `--test "<game|all> [level|all] [reconvert] [noplay] [shot[=s]] [cmd=[s:]<c>]
[endplay[=s]] [quit]"` runs `noolith.Test` unattended.

A run with `--screenshot` takes no keys or mouse: its window is on the screen, and a mouse
passing over it would turn the view.

`--screenshot-after <seconds>` changes the wait (8). CI uses it on the test level, which
`cargo run -p noolith-game --example make_test_level -- <folder>` in `Rust` writes.

### DLSS Ray Reconstruction

Bevy recommends NVIDIA's DLSS Ray Reconstruction to denoise Solari's lighting. It is the
viewer's `dlss` feature:

```
cargo run --release --features dlss -- <path to ConvertedData\cop_original> zaton
```

Building it needs three things (see https://github.com/bevyengine/dlss_wgpu):

- **The DLSS SDK:** NVIDIA's DLSS SDK, v310.9.1. Clone https://github.com/NVIDIA/DLSS at the
  tag `v310.9.1` (about 1.6 GB), and set `DLSS_SDK` to the full path of the clone for good
  (`setx DLSS_SDK C:\SDKs\DLSS`, then a new terminal). Its licence is NVIDIA's own.
- **The Vulkan SDK** (https://vulkan.lunarg.com), with `VULKAN_SDK` set, as its installer
  does.
- **clang**, which builds the SDK's bindings: LLVM (`winget install LLVM.LLVM`).

While `DLSS_SDK` is set, the game finds DLSS's DLLs in the SDK as it starts. Without it, as
on a player's machine, `nvngx_dlss.dll` and `nvngx_dlssd.dll` from
`%DLSS_SDK%\lib\Windows_x86_64\rel` go next to `noolith-bevy.exe`, with the licence text the
SDK's programming guide asks for.

On an RTX 5070 Ti (21 November), Ray Reconstruction takes 1.9 ms of the GPU, and Zaton runs
at some 64 frames a second with it, its grain gone, the hands' too.

Without Ray Reconstruction (built without the feature, or on a GPU without it), Bevy's
temporal anti-aliasing goes on the camera instead: it blends each pixel over the frames
before it, which takes most of the path tracing's grain away for some 0.04 ms of the GPU,
though what moves with the view (the hands) keeps a little, and it can smear behind
things that move fast.

DLSS works through Vulkan only, and the `dlss` feature has Bevy start on Vulkan. The log says
whether Ray Reconstruction is denoising ("Noolith: DLSS Ray Reconstruction denoises the path
tracing") or why not. CI runs Clippy with the feature, on the SDK's Linux libraries.

## Spaces

- **Converted data:** the `.nmesh` files and `level.json` are in Unreal space: (z, x, y) of
  X-Ray's, in centimetres, left-handed.
- **Bevy:** right-handed, Y up, -Z forward, metres. A point of Unreal's becomes
  (y, z, -x) / 100, as `space.rs` converts it.
- **Triangles:** that is a mirror image, so each triangle's second and third index change
  places. The `.nmesh` keeps X-Ray's clockwise order, and Bevy draws counter-clockwise front
  faces.
- **Tangents:** each tangent's sign (its w) flips, so the bitangent points the same way.
- **Trees:** a tree's 3x4 instance matrix becomes P·A·Pᵀ, with P the conversion and A the
  matrix's 3x3 part, and its translation is converted as a point.

The tests in `space.rs` and `scene.rs` check each of these.

## What isn't drawn yet

Solari is still experimental, so some of what's missing is Bevy's and some is the viewer's.

**Solari's limits:**

- **Lights:** Solari lights the scene from directional lights, emissive surfaces and the
  environment (here the game's sky, or Bevy's atmosphere without it) only. It doesn't take
  point or spot lights yet,
  so each lamp is a small glowing ball that Solari traces and nothing draws. A ball fades
  out, and leaves what Solari traces, at the distance X-Ray stops drawing its lamp, as the
  point lights do: Solari shares its light samples among all the lights it has, so a level's
  far lamps would take them from the sun and the lamps in view.
- **Alpha:** Bevy's Solari has no alpha. Noolith's (the patched copy) traces alpha-tested
  pieces (leaves, fences, grass) with their alpha test; see-through ones (glass, water) are
  drawn and lit, but rays aren't traced against them, so they cast no shadows and bounce no
  light. Rays against them would see solid cards.
- **Materials:** Solari takes Bevy's `StandardMaterial` only. A surface drawn with one of
  Noolith's shaders (bump maps, the terrain) is traced as a `StandardMaterial` of its
  colour, a stand-in nothing draws. What the camera sees comes from the shaders, so only
  the light bouncing off those surfaces misses their bumps and details.

**The viewer's gaps:**

- **Baked light:** the level's lightmaps and vertex light aren't used. Solari lights
  everything itself.
- **Weather and sky:** rain, thunder, the sun's disc and its shafts aren't drawn. The sky
  lights the level as Unreal's sky
  light took it from its dome: 2 x the hemisphere colour times the sky. A sky or fog of 1
  is as bright as a white surface in a sun of 1, as on X-Ray's screen; Unreal's sky dome
  was pi / 10 as bright. The eye adaptation's brightness is half X-Ray's look of the test
  level, which was too bright on the games' levels (Sam's call, 20 November 2026).
- **Leaves:** under Solari they don't let light through (its lighting is deferred, and
  Bevy's deferred buffers don't keep it).
- **See-through surfaces under Solari:** alpha-blended ones (smoke, dirty glass) cast no
  shadows and bounce no light: Solari traces them as solid or not at all, so they're left out.
  Alpha-tested ones (leaves, grass, fences) are traced with their alpha test, in Noolith's
  patched Solari, on Vulkan and DirectX 12 (on Metal, they'd be traced solid).
- **Water:** what's under it is coloured as through 1.5 m of water, not by its real depth
  as Unreal's single layer water did. On CI's CPU renderer the pond came out dark and
  opaque, so the bottom seen through it is still to be checked on a GPU.
- **Grass:** it doesn't sway in the wind yet. All of it casts shadows, not only the 25 m round
  the camera that Unreal's did (Sam's call): under Bevy's own lighting from the sun's shadow
  map, under Solari traced with its alpha test, which costs the rays more where it's dense.
  A block's detail objects of one texture are one mesh (Unreal had an instanced mesh for
  each object), so that a block is one thing to draw and, for Solari, to build and trace.
- **Shininess:** Unreal's `noolith.Matte` was on by default, so surfaces are fully matte, as
  they were there, and the Shininess setting changes nothing until it is turned off. The
  torch's and the lamps' own materials are matte too. Water and glass keep their
  reflections. Under Solari a matte surface keeps a faint sheen at a grazing angle, which
  its lighting gives every surface.
- **Other textures:** volume textures aren't drawn.
- **Sun blockers:** the hulls X-Ray puts over underground levels to keep the sun out (their
  "NO SUN" boxes) are drawn, and can be stood on: a player who lands on the level from above
  (a level with no start and no level changer leading to it) lands on the hull's top.
- **Memory:** meshes are kept in both Bevy's main world and its render world, which doubles
  what they take.
