# Noolith

A non-commercial Unreal Engine 5.6 remake of the S.T.A.L.K.E.R. trilogy
(Shadow of Chernobyl, Clear Sky, Call of Pripyat), and of S.T.A.L.K.E.R. Anomaly.

- Game assets are **not** included. An install step converts them from the player's own copy of the games.
- Builds on code from [OpenXRay](https://github.com/OpenXRay/xray-16), used under GSC Game World's
  [EULA](https://www.gsc-game.com/eula/) and [Fan Content Guidelines](https://www.gsc-game.com/guidelines/).
- Not affiliated with GSC Game World. Not for sale.

## Progress

How much of the three games Noolith covers so far (November 2026), weighted by how much each part
of the games involves. The world looks and sounds like the games; the gameplay is mostly still to
come. A lot of it, Call of Pripyat's especially, is in the games' own scripts, which already run:
each engine function they get brings their behaviour with it.

| Area | Done | What's there, and what's missing |
|---|---|---|
| Converting the games | ~90% | Levels, models, animations (the hands' and weapons' first-person models included), textures, particles, sounds, physics, spawns, the UI files, fonts and text; the AI graphs (`level.ai`, `game.graph`, the cross tables) and light animations (`lanims.xr`) are read as they are. Missing: `level.hom`/`level.som` |
| The world | ~70% | Levels (Nanite or built at runtime), terrain, water, the games' skies, day cycle and weather, grass, lamps, particles, ambient sound, footsteps, reverb. Missing: heat haze, rain, decals, light animations |
| The player | ~40% | Walking, jumping, crouching, the torch, fly mode; X-Ray's condition (health, stamina, hunger, radiation, bleeding and wounds, the boosters of food and medicine) worked out every frame, stamina spent by running and jumping, no sprinting when out of breath or overweight; the hands and the weapon in them in front of the camera, drawn, idling, firing, reloading and holstered with the games' own first-person animations; damage as X-Ray works it out (hit types, immunities, the outfit's and helmet's protection by bone, the belt's artefacts, the difficulty), death. Missing: aiming down the sights' offsets, the hands' inertia |
| Objects | ~45% | Props, doors and hanging lamps with the games' physics; the level's items lying about (picked up with the use key, dropped from the inventory, taken ones stay taken); anomalies (X-Ray's zones: mines, fields, gravitational mines, burning fuzz, campfires) with their states, hits, pulls, particles, sounds, lights and the artefacts they throw out. Missing: breakable objects, moving fireballs, bolts, detectors |
| People and monsters | ~25% | They come from the A-Life simulation: squads and the people and monsters of the game come onto the level around the player as X-Ray switches them online (within `alife.ltx`'s switch distance) and leave it as they switch offline, each with its model (its specific character's), X-Ray's animation blending and its condition; they walk the level graph (A* with the corners cut) to where their smart terrains' jobs are and stand there, walking or running with the games' motions; a death goes back to the simulation (its squad and smart terrain hear of it, the body stays). Their scripts run: each is a level object bound to its script (`xr_motivator`, `bind_monster`) with X-Ray's action planner, and a person's logic schemes and state manager choose what to do. They carry X-Ray's supplies (their character's items, a trader's stock) and talk: the use key on a person starts their dialogue. Missing: walking the schemes' paths and playing their animations (they still walk to their jobs as before), sight, memory, combat, turning to the player |
| Scripts | ~20% | The script engine runs the games' scripts as X-Ray does; the actor's script runs every frame, the server objects' script classes (`se_stalker`, `se_smart_terrain`, `sim_squad_scripted`, ...) run in the simulation; the AI graphs answer `game_graph()`, `level.vertex_position`, `level.vertex_id`, `level.vertex_in_direction`, objects' `level_vertex_id()` and `game_vertex_id()`; `patrol` paths. The people's and monsters' binders and logic run, with X-Ray's action planner. They update through X-Ray's object scheduler (every 100 to 625 ms by distance from the camera, not every frame). The scripts' dialogues, tasks, news, inventories and trading terms, sound objects and the people's voices, goodwill and ranks, the actor's statistics, and the trigger zones (`bind_restrictor`) with their logic. Missing: many of the level objects' script functions (`noolith.ScriptReport` lists what the scripts asked for) |
| A-Life | ~40% | A new game made from `all.spawn` as X-Ray makes it (every server entity read by its class, the scripts' own classes included), registered with the story objects, `alife():create` and `release`, the specific characters and communities, goodwill, the scheduler updating the smart terrains, squads and offline creatures (Call of Pripyat's simulation board fills its start positions and makes its squads), squads and lone creatures travelling offline along the game graph to their smart terrains' tasks (their location masks, their going speed), switching online and offline around the player. Missing: saving the simulation, keeping it across levels, the surges |
| Weapons, inventory, trading, upgrades | ~40% | The inventory: a new game's supplies, slots, belt, ruck, weight, money, quick slots; eating and medicine, reloading and unloading from the ammo carried; kept in saved games. Weapons as X-Ray fires them: rate of fire, fire modes, misfires and wear, dispersion and recoil, the crosshair, zoom, knives, shotguns; bullets flying with X-Ray's ballistics (air resistance, gravity, ricochets, piercing by material) and hitting people, monsters and bodies by bone. Trading: traders' terms and stock from the games' `trade_manager`, prices, the deal for items and money. Missing: grenades and launchers, tracers and wallmarks, upgrades |
| Game UI (HUD, PDA, dialogs, inventory) | ~45% | X-Ray's UI core (its windows laid out from the games' own `ui\*.xml`, textures and fonts) and the games' main menu with its option dialogs (key bindings and drop-down lists included), load and save dialogs, menu music and videos, run by the games' scripts; the HUD (health, stamina, ammo, warning icons, boosters, quick slots), the inventory (drag and drop, double click, the right click's menu, item descriptions, the actor's state) the PDA (the map with the player on it, the active tasks and the map's locations, stats, logs), the talk window, the search window on a body or a box, the trade window (with Shadow of Chernobyl's own layouts), the actor's news and messages on the HUD, the tip under the crosshair, the scope's picture, and the intro and ending sequences. Missing: the minimap, the PDA's task list, Shadow of Chernobyl's PDA, the technician's window, portraits and voiced lines in the talk |
| Quests, story, saving | ~15% | The games' dialogues (every dialog of the three games builds), info portions, tasks (given, completed and failed by the scripts, with their map locations) and news; the trigger zones' logic gives the story's tasks (Call of Pripyat's start gives its five helicopter tasks by itself). Saved games keep the level, where the player stands, the game's clock and weather, and the player's inventory, money and condition. Missing: saving the A-Life objects, the scripts' own data, info portions, tasks and news; level changes that keep them |

Anomaly is converted like the three games (its data is in Call of Pripyat's formats); its scripts
need more of the engine than Call of Pripyat's (Anomaly's own script functions and `lua_extensions`),
so they don't start yet.

Overall, roughly 30% of the whole (last updated 14 November 2026). The percentages count what's
written: nothing since 8 November (animation blending, people in the level, physics, the script
engine, weapons, damage, items, anomalies, the A-Life simulation, dialogues, tasks, trading terms and
the story's windows) has been built and tested in Unreal yet, only outside it (the library's tests
and the script harness on Call of Pripyat). More detail:

- [ROADMAP.md](ROADMAP.md): what's done, in what order the rest comes.
- [docs/PLAYTHROUGH_GAPS.md](docs/PLAYTHROUGH_GAPS.md): what a playthrough of each game still needs.
- [docs/PLAYTHROUGH_VIDEO_NOTES.md](docs/PLAYTHROUGH_VIDEO_NOTES.md): what playthrough recordings show, against what's here.
- [docs/ALIFE_SCRIPT_PORT.md](docs/ALIFE_SCRIPT_PORT.md): the plan for the game logic and scripts.
- [docs/CODE_REVIEW.md](docs/CODE_REVIEW.md): the latest code review, with what's fixed and what's open.

## Getting started

1. Install Unreal Engine 5.6 and Visual Studio 2022 with the "Game development with C++" workload.
2. Right-click `Noolith.uproject` and choose **Generate Visual Studio project files**. The solution
   leaves out Epic's C# tools (see `Saved/UnrealBuildTool/BuildConfiguration.xml`), so Visual Studio
   never restores their NuGet packages or reports those packages' security advisories.
3. Open `Noolith.sln`, set the `NoolithEditor` target to *Development Editor*, and build.
4. Open `Noolith.uproject`.

## Layout

How the code is split: X-Ray's behaviour (reading the games' data and configs, and the games' own
logic and maths: weather, particles, scripts, and later A-Life and AI) lives in plain C++ libraries
with no Unreal types, which build and are tested outside Unreal too: `Converter/NoolithData` and the
script engine's `Source/NoolithScript/Private/Core`. Unreal is the front end: it draws, simulates
physics, plays sound and handles input and UI, and the Unreal code only turns what the libraries
work out into Unreal objects (lights, fog, materials, actors).

| Path | Purpose |
|---|---|
| `Source/Noolith` | Main game module: the Unreal side (levels, materials, lights, sound, the player, menus, tools) |
| `Source/NoolithData` | Builds `Converter/NoolithData` as an Unreal module |
| `Converter/NoolithData/AiGraph.h` | X-Ray's AI graphs (xrAICore): the level graph (`level.ai`: the walkable cells with their links, covers and ground planes; a position's vertex, the nearest vertex, A*), the game graph (`game.graph` or `all.spawn`'s: the levels, the A-Life vertices with their edges, Dijkstra) and the cross tables between them |
| `Converter/NoolithData/.../Game` | The player as X-Ray's game keeps them: items, inventory, condition, the actor; the first-person hands and the item in them (`PlayerHud.h`: which models, where they sit, which motion plays when); weapons, bullets and hits; items in the world; anomalies; the game's spawn (`AllSpawn.h`: `all.spawn`'s objects, groups and patrol paths) and characters (`Characters.h`: specific characters, profiles, communities) |
| `Converter/NoolithData/.../Ui` | X-Ray's UI (xrUICore): the window classes laid out from the games' `ui\*.xml`, their texture descriptions, fonts, string table and the main menu, producing a draw list; `Source/Noolith/NoolithGameUi` draws it with Slate |
| `Source/NoolithGpu` | Graphics-card passes: texture enhancing, grass placement, the particle simulation |
| `Source/NoolithScript` | Script engine: LuaJIT and luabind running the game's own scripts the way X-Ray does (`Private/Core`: the port of X-Ray's script engine and its script functions, the server entities and the A-Life simulator) |
| `Source/ThirdParty/LuaJIT` | OpenXRay's LuaJIT (sources, and its interpreter built for Windows x64) |
| `Source/ThirdParty/luabind` | OpenXRay's luabind (sources), the C++/Lua binding the engine's script functions are written with |
| `Source/ThirdParty/Theora` | libtheora and libogg (headers, and static libraries for Windows x64 from OpenXRay), playing the games' `.ogm` videos |
| `Converter` | `NoolithData`, the plain C++ library: the games' formats and configs (X-Ray's ini reader), conversion, weather, particles; also a command-line converter and tests (see `Converter/README.md`) |
| `Config` | Project settings |
| `ConvertedData/` | Output of the asset converter (git-ignored, never committed) |

## Playing

The editor opens Noolith's main menu (`/Game/Noolith/Maps/L_NoolithMenu`, made by the editor when it's missing,
or by `noolith.CreateMenuLevel`, together with the level map `L_NoolithTest`; the menu is the startup and default
map). Press Play, and nothing loads until you pick a level:

- **Play** lists every converted game: **Main menu** opens the game's own main menu (its scripts, `ui_mm_main.xml`,
  textures and fonts, as X-Ray draws them: New game loads its first level, Options opens its option dialogs, Exit
  comes back here); the level buttons load a level straight away.
- **Install games** finds your S.T.A.L.K.E.R. installs and converts them.
- **Settings**: graphics quality, field of view, mouse sensitivity, sound and ambient volume, fog, shininess, lamps,
  terrain detail, game time speed, original skies, Nanite levels. Saved automatically.

In a level: W A S D walk, mouse look, Space jump, Ctrl crouch, Shift sprint, L torch, Escape the game's menu over
the paused game (`noolith.MainMenu [on|off]` from the console). The game's HUD is drawn over the level, and its own
keys (the ones in the Options' Controls tab) work: I the inventory, P the PDA, F1 to F4 the quick slots, 1 to 6 the
slot in hand, R reloads it, the left mouse button fires (the right one aims, or a knife's second strike), F picks up
the item you look at (its icon shows on the HUD) or talks to the person you look at. `noolith.Fly` toggles flying (Space/E up, Ctrl/Q
down, Shift faster), `noolith.Noclip` flies through walls, `noolith.Goto <x> <y> <z> [pitch] [yaw]` flies to a place
(Unreal cm; without arguments it says where you are). The top-right picker switches level or goes back to the
launcher (Shift+F1 frees the mouse in the editor).

You start where the game starts you on that level (its `level.spawn`), among the level's props: boxes, barrels,
furniture, stash items, lamps and doors (`noolith.LevelProps 0` leaves them out), and the people and monsters at the
game's start positions (see below).

Sound: the games' sounds play through Unreal's audio engine:

- the level's own sounds (frogs, wind in houses, ...) and the weather's ambient sounds, which change with the time of day;
- footsteps that sound like the ground underfoot (the game's material pairs from `gamemtl.xr`: earth, gravel, wood,
  metal, water, ...), louder when running, softer crouched, and a landing sound after a jump;
- reverb from the games' sound environments (`senvironment.xr`): from the level's `level.snd_env` where it has one,
  else judged from the space around you (room, house, hall, corridor, yard). `noolith.SoundEnv` shows the current
  one and the surface underfoot.

`noolith.SoundVolume`, `noolith.AmbientVolume`, `noolith.FootstepVolume`, `noolith.Reverb` (0 off, 1 as the game, up to 2),
`noolith.ReverbOutdoor <preset>` (empty = no reverb on open ground, as X-Ray), `noolith.PlaySound <path>`.

Grass and detail objects come from `level.details`, placed as the game places them (on the graphics card;
`noolith.GpuGrass 0` for the CPU), around you out to `noolith.GrassDistance` (60 m); `noolith.GrassDensity` (0.3,
the game's spacing), `noolith.Grass 0`. The grass within `noolith.GrassShadowDistance` (25 m) casts shadows, as the game's
grass shadow option draws it into the sun's near shadows only; `noolith.GrassShadows 0` turns them off.

Particle effects: the level's static effects (`level.ps_static`: fires, anomaly glows, ...) and any effect or group
from `particles.xr` run the game's own particle simulation, ported line by line from OpenXRay and checked against
it (every effect of Shadow of Chernobyl and Call of Pripyat gives the same particles, bit for bit), with groups,
child effects, collision with the level and the game's sprite alignment. It runs on the graphics card
(`Shaders/NoolithParticles.usf`, Shader Model 6; `noolith.GpuParticles 0` or an older card: on the CPU, the same
simulation). `noolith.PlayParticles <name>` plays one in front of you, e.g. `noolith.PlayParticles explosions\gas_light`;
`noolith.Particles 0`, `noolith.ParticleDistance`. Heat-haze (distortion) effects aren't drawn yet.
`Converter/Tests/NoolithParticlesGpuTests <particles.xr>` runs the graphics card code on the CPU against the CPU
simulation.

Water and glass use their own materials (reflective, see-through; water ripples and drifts: the ripples bend the
light on a still surface; the water material's `SurfaceDisplacement` moves the surface with the longer waves too).
Leaves (X-Ray's `flora\leaf_wave` shaders) use `M_NoolithFoliage`, which lets sunlight through them, so the side of a
bush or tree crown turned from the sun isn't black.

Textures: `noolith.ImportTextures` (editor) imports the textures you've seen in play as Unreal texture assets, which
stream (only the detail the camera needs is in memory); `noolith.Test` does this for you on the next run. Until
then textures load whole; `noolith.TextureMaxSize 2048` loads large ones from a smaller mip.

## Trying converted data

Everything happens inside the Unreal editor; no external tool is needed.

### Quick start: one command

In the editor console, run `noolith.Test`. It does whatever is still missing, then presses Play:
converts the game, creates the base materials, creates and opens the test map, and loads the level
with the test models (its meshes built at runtime, as in a packaged build). Steps that are already done are skipped, so
afterwards it just starts Play.

Options: `noolith.Test [game] [level] [nanite=0|1] [textures=0|1] [reconvert] [reimport] [noplay] [shot[=seconds]] [cmd=<command>] [endplay[=seconds]] [quit]`, e.g. `noolith.Test cop_original zaton nanite=1`
to import the level with Nanite and use it. Default: `cop_original zaton nanite=0`. `shot` saves a screenshot of the loaded level (HUD included) to `Saved/Screenshots` and logs `noolith.ScriptReport`, for checking a build without watching it; `cmd=<command>` runs a console command first (`+` for a space, and `cmd=4:noolith.MainMenu+on` runs it 4 seconds later; `noolith.Key <key>` presses a game or dialog key, `noolith.Shot 0 <name>` saves another screenshot, `noolith.Lua <code>` runs Lua in the game's scripts; no commas on the `-ExecCmds` line, which Unreal splits on them, so Lua arguments go through `unpack{a;b}`). `endplay` ends Play that many seconds after the level has loaded and `quit` then closes the editor, so `UnrealEditor Noolith.uproject -ExecCmds="noolith.Test cop_original zaton shot=10 endplay=15 quit"` checks a build unattended.

### Day/night cycle and weather

While playing, the game's own day/night cycle drives Unreal's sun, sky light and fog: game time runs at the
game's speed (`alife.ltx` time_factor, 10 in Call of Pripyat) from its start time, the weather's hourly
settings are blended as in X-Ray, and the sun follows the weather's own sun direction (Shadow of Chernobyl,
Clear Sky) or X-Ray's dynamic sun path (Call of Pripyat). All three games' weather formats are read.

- `noolith.Time` shows the time, `noolith.Time 21:30` sets it
- `noolith.TimeFactor 600` speeds the clock up (`-1` = the game's speed, `0` = stopped)
- `noolith.Weather` lists the game's weathers; `noolith.Weather rain` (Shadow of Chernobyl, Clear Sky) or `noolith.Weather default_cloudy` (Call of Pripyat) switches
- The sky is the game's own: its cube maps on a sky dome, blended between the hours as in X-Ray (`noolith.GameSky 0` for Unreal's sky atmosphere, `noolith.SkyDomeIntensity` for brightness), with the game's moving cloud layer (`noolith.Clouds 0` hides it)
- Weather changes blend over gradually; in Call of Pripyat the weather also changes by itself every game hour (clear, cloudy, rain, thunder, by the game's own chances); `noolith.DynamicWeather 0` keeps the current one
- Mixing in Unreal's look: `noolith.SkyAtmosphere 1` keeps Unreal's atmosphere (distance haze, sky light) with the game's sky, `noolith.SkyFog 1` lets the fog cover the sky, `noolith.WeatherFog 0` leaves the fog at the map's own Unreal settings
- Tuning: `noolith.SunIntensity`, `noolith.SkyIntensity`, `noolith.FogScale`, `noolith.LampIntensity`, `noolith.LampFade` (how far lamps still light, as the game's r2_slight_fade), `noolith.Exposure` (stops, default -0.5); `noolith.Environment 0` turns it off
- Terrain: drawn like X-Ray's terrain shader (base colour x four detail textures blended by the terrain mask); `noolith.TerrainDetailScale` sets how finely the details repeat
- Materials: `noolith.Shininess` (default 0.5) scales highlights on everything, `noolith.GroundShininess` (default 0, fully matte) the terrain and ground

### Physics, characters and scripts

- Loose objects move with the physics as in the game: boxes and barrels fall and roll, doors swing on their hinges, hanging lamps sway on their chains with their light (the shapes, joints and masses are the game's own, `physics.json`; a game converted before it existed has that part converted again by itself when a level loads). `noolith.Physics 0` keeps them still.
- People and monsters stand at the game's start positions playing their idles (`noolith.LevelPeople 0` turns them off); `noolith.SpawnCharacter <model> [motion]` and `noolith.PlayMotion <motion>` try models and motions, effect (FX) motions and the ones that move the character (root motion) included.
- The game's own scripts run: when a level is built they start a game on it as X-Ray does (`_g.script`, the class registrators, `alife()`, the actor's server object `se_actor`, `start_game_callback`), and the actor comes in bound to its script (`bind_stalker`'s `actor_binder`), which runs every frame (weather manager, game stats, sound manager, info portions, ...); the weather it asks for (`level.set_weather`) is the sky's, and `level.disable_input` stops the player's controls. The engine functions the scripts use that aren't ported yet answer nil and are listed by name: `noolith.ScriptReport` shows what runs and that list. `noolith.Scripts 0` keeps the scripts from running; `noolith.ScriptLog 1` shows what they print. Profiling them (LuaJIT's sampling profiler, every millisecond): `noolith.ScriptProfile 1` profiles their start of a game on each level loaded, `noolith.ScriptProfileNow [seconds]` that many seconds of play (only the scripts' own time counts); the busiest functions and lines go to the log, the call stacks to `Saved/Profiling/Noolith/*.folded` for flame graph tools (speedscope, flamegraph.pl). Time in C (`[C]`) is the engine's functions the scripts call, charged to the Lua line that called them.
- The people and monsters come from the game's A-Life simulation: the level is built without them, the scripts' new game makes them (`all.spawn`, Call of Pripyat's squads at their start positions), and the ones near the player come onto the level (a few models a frame) and leave it as X-Ray switches them. `noolith.ALifeReport` sums the simulation up; `noolith.ALife 0` places them where the game starts them instead, standing still (`noolith.LevelPeople 0`: none at all).
- `noolith.Lua <code>` runs Lua in the game's script engine (`noolith.Lua _VERSION`, `noolith.Lua db.actor:id()`); `noolith.CheckScripts` compiles every script of the game and lists the ones with errors (`noolith.CheckScripts run` runs each one's top level too); `noolith.ResetScripts` starts the script engine again. What's ported and what's next: `docs/ALIFE_SCRIPT_PORT.md`.

### Testing other levels and games

- `noolith.Test soc_original l01_escape` (or any game and level) prepares and plays that level.
- `noolith.Test all all noplay` prepares every level of every installed game (one install per game, originals
  first): converts each game (add `nanite=1` to import each level with Nanite too). Slow the first time; later runs skip what's done.
- `noolith.Levels` lists the converted games and levels (`*` = imported with Nanite).
- While playing, the level picker in the top-right corner lists every level of every converted game as `game / level` (Shift+F1 frees the mouse in the editor). Installed games that aren't converted yet are listed too; picking one converts it.
- While playing, `noolith.LoadLevel <game> <level>` (or `noolith.LoadLevel <level>` within the same game) switches level.

### The level map

`/Game/Noolith/Maps/L_NoolithTest` is the map levels are played in (made by the editor when it's missing, or by
`noolith.CreateTestLevel`). The main menu opens it with the level you picked; its **NoolithTestBootstrap** actor
selects the game, loads the level (converting the game first if needed) and runs any extra console commands. Played
on its own it opens the main menu, unless you set a level on the bootstrap in its Details panel (then Play loads that
level directly), or `noolith.Test` set one. Commit `Content/Noolith`.

While a level loads (and while its game is converted first, if needed), a loading screen covers the view: the level's name, the stage and a progress bar with a time estimate; it fades out once you're placed in the level (`noolith.LoadingScreen 0` shows the level being built instead). Long tasks (conversion, loading a level, `noolith.TestTextures`) also show a progress line with a time estimate that updates in place, on screen (editor viewport and Play) and in the editor's status-bar progress indicator. The Output Log gets one line when a task starts, one per finished stage and FINISHED (or FAILED) at the end. `noolith.LoadTimes 1` also lists where a level build's time went when it finishes: each stage's own work, the time between the stages (frames drawn) and the timed parts inside them (reading files, building mesh descriptions, `BuildFromMeshDescriptions`, cooking collision, textures). Set it before the level loads, e.g. `-ExecCmds="noolith.LoadTimes 1, noolith.Test cop_original zaton endplay=5 quit"`.

### Comparing with Nanite (editor only)

Levels are built at runtime by default: the games' levels are light enough not to need Nanite, and
packaged builds can't make Nanite data (only the editor can). To try Nanite:

1. Set `noolith.LevelNanite 1` (or the Settings page's "Nanite levels", or `noolith.Test nanite=1`), then Play and load a level. In the editor, loading a level imports its meshes as Nanite assets in `Content/Converted` (git-ignored, never shipped) when they're missing or were imported by an older version, with progress on screen, then loads it. This happens once per level (and again only for the meshes an update changes). `noolith.ImportNanite <level> [game] [all]` does the same by hand.
2. The level uses the imported meshes (the summary line says how many).
3. To compare, set `noolith.LevelNanite 0` (the default) and load again (Play again, or `noolith.LoadLevel zaton` in a fresh Play). Useful: `stat fps`, `stat unit`, `stat gpu`.

### By hand

1. Open the project and open the console (**Window → Output Log**, then the `Cmd` box at the bottom).
2. `noolith.DetectGames` lists the S.T.A.L.K.E.R. installs found through GOG, Steam and Epic, with their names (`soc_original`, `cop_ee`, ...). A game the stores don't know about (Anomaly, or a copy installed by hand) is added once with `noolith.AddGame C:\- Anomaly` or the folder box on the menu's Install page, and is listed from then on as `anomaly` (or `cop_original`, ...); `noolith.RemoveGame <folder>` forgets it.
3. `noolith.Convert cop_original` converts that install into `ConvertedData/cop_original` in the background. Progress shows on screen and in the Output Log. Other forms: `noolith.Convert all`, `noolith.Convert <game folder>`, and options `glb`, `level=zaton`, `steps=textures,models,levels`. Its `manifest.json` records, per step, the converter version and a fingerprint of the install (the sizes and dates of its archives, `fsgame.ltx` and the loose files in `gamedata\`): loading a level converts again the steps a newer converter changed, and every step if a patch or a mod has changed the game's files since.
4. Once, ever: `noolith.CreateBaseMaterials` creates Noolith's base materials in `Content/Noolith` (commit them).
5. Press **Play**, open the console (`` ` ``) and try:
   - `noolith.Game cop_original` to pick which converted game to use
   - `noolith.ListLevels`, then `noolith.LoadLevel zaton`
   - `noolith.SpawnModel dynamics/weapons/wpn_lr300/wpn_lr300`
   - `noolith.ShowTexture wood/wood_board1`

The converter library lives in `Converter/NoolithData` and is compiled into the game as the `NoolithData` module (`Source/NoolithData`). The same code can also be built as a command-line tool (see `Converter/README.md`), but that's optional.

## Packaging a game build

`noolith.Test` (or `noolith.SetupPackaging`) sets Project Settings > Packaging: always cook `/Game/Noolith` (the
base materials and maps are loaded by name) and the menu and level maps, never cook `/Game/Converted` (assets made
from your game data must not ship). Then use Platforms > Windows > Package Project in the editor.

A packaged game converts the player's games from its own main menu (Install games) into its own folder's
`ConvertedData` if that exists, else `%LOCALAPPDATA%\Noolith\ConvertedData`, and builds levels at runtime from it
(no Nanite: Nanite meshes are made by the editor import). To try it with data you've already converted, copy your
`ConvertedData` folder into the packaged game's `Noolith` folder (`Windows\Noolith\ConvertedData`).

