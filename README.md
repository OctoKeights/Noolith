# Noolith

A non-commercial Unreal Engine 5.6 remake of the S.T.A.L.K.E.R. trilogy
(Shadow of Chernobyl, Clear Sky, Call of Pripyat).

- Game assets are **not** included. An install step converts them from the player's own copy of the games.
- Builds on code from [OpenXRay](https://github.com/OpenXRay/xray-16), used under GSC Game World's
  [EULA](https://www.gsc-game.com/eula/) and [Fan Content Guidelines](https://www.gsc-game.com/guidelines/).
- Not affiliated with GSC Game World. Not for sale.

## Getting started

1. Install Unreal Engine 5.6 and Visual Studio 2022 with the "Game development with C++" workload.
2. Right-click `Noolith.uproject` and choose **Generate Visual Studio project files**.
3. Open `Noolith.sln`, set the `NoolithEditor` target to *Development Editor*, and build.
4. Open `Noolith.uproject`.

## Layout

| Path | Purpose |
|---|---|
| `Source/Noolith` | Main game module |
| `Source/NoolithScript` | Script engine: LuaJIT and luabind running the game's own scripts the way X-Ray does (`Private/Core`: the port of X-Ray's script engine and its script functions) |
| `Source/ThirdParty/LuaJIT` | OpenXRay's LuaJIT (sources, and its interpreter built for Windows x64) |
| `Source/ThirdParty/luabind` | OpenXRay's luabind (sources), the C++/Lua binding the engine's script functions are written with |
| `Converter` | Standalone C++ converter that reads the original game data (see `Converter/README.md`) |
| `Config` | Project settings |
| `ConvertedData/` | Output of the asset converter (git-ignored, never committed) |

## Playing

The editor opens Noolith's main menu (`/Game/Noolith/Maps/L_NoolithMenu`; created by `noolith.Test`, or
`noolith.CreateMenuLevel`, which also makes it the startup and default map). Press Play:

- **Play** lists every converted level of every game.
- **Install games** finds your S.T.A.L.K.E.R. installs and converts them.
- **Settings**: graphics quality, field of view, mouse sensitivity, sound and ambient volume, fog, shininess, lamps,
  terrain detail, game time speed, original skies, Nanite levels. Saved automatically.

In a level: W A S D walk, mouse look, Space jump, Ctrl crouch, Shift sprint, L torch. `noolith.Fly` toggles flying
(Space/E up, Ctrl/Q down, Shift faster), `noolith.Noclip` flies through walls. The top-right picker switches
level or goes back to the main menu (Shift+F1 frees the mouse in the editor).

You start where the game starts you on that level (its `level.spawn`), among the level's props: boxes, barrels,
furniture, stash items, lamps and doors (`noolith.LevelProps 0` leaves them out). People and monsters aren't placed
yet (they need skeletal animation).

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
the game's spacing), `noolith.Grass 0`, `noolith.GrassShadows 1`.

Particle effects: the level's static effects (`level.ps_static`: fires, anomaly glows, ...) and any effect or group
from `particles.xr` run the game's own particle simulation, ported line by line from OpenXRay and checked against
it (every effect of Shadow of Chernobyl and Call of Pripyat gives the same particles, bit for bit), with groups,
child effects, collision with the level and the game's sprite alignment. It runs on the graphics card
(`Shaders/NoolithParticles.usf`, Shader Model 6; `noolith.GpuParticles 0` or an older card: on the CPU, the same
simulation). `noolith.PlayParticles <name>` plays one in front of you, e.g. `noolith.PlayParticles explosions\gas_light`;
`noolith.Particles 0`, `noolith.ParticleDistance`. Heat-haze (distortion) effects aren't drawn yet.
`Converter/Tests/NoolithParticlesGpuTests <particles.xr>` runs the graphics card code on the CPU against the CPU
simulation.

Water and glass use their own materials (reflective, see-through; water ripples and drifts).

Textures: `noolith.ImportTextures` (editor) imports the textures you've seen in play as Unreal texture assets, which
stream (only the detail the camera needs is in memory); `noolith.Test` does this for you on the next run. Until
then textures load whole; `noolith.TextureMaxSize 2048` loads large ones from a smaller mip.

## Trying converted data

Everything happens inside the Unreal editor; no external tool is needed.

### Quick start: one command

In the editor console, run `noolith.Test`. It does whatever is still missing, then presses Play:
converts the game, creates the base materials, imports the level with Nanite, creates and opens the
test map, and loads the level with the test models. Steps that are already done are skipped, so
afterwards it just starts Play.

Options: `noolith.Test [game] [level] [nanite=0|1] [textures=0|1] [reconvert] [reimport] [noplay]`, e.g. `noolith.Test cop_original zaton nanite=0`
to compare with runtime-built meshes. Default: `cop_original zaton nanite=1`.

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
- Tuning: `noolith.SunIntensity`, `noolith.SkyIntensity`, `noolith.FogScale`, `noolith.LampIntensity`, `noolith.Exposure` (stops, default -0.5); `noolith.Environment 0` turns it off
- Terrain: drawn like X-Ray's terrain shader (base colour x four detail textures blended by the terrain mask); `noolith.TerrainDetailScale` sets how finely the details repeat
- Materials: `noolith.Shininess` (default 0.5) scales highlights on everything, `noolith.GroundShininess` (default 0, fully matte) the terrain and ground

### Physics, characters and scripts

- Loose objects move with the physics as in the game: boxes and barrels fall and roll, doors swing on their hinges, hanging lamps sway on their chains with their light (the shapes, joints and masses are the game's own, `physics.json`; a game converted before it existed has that part converted again by itself when a level loads). `noolith.Physics 0` keeps them still.
- People and monsters stand at the game's start positions playing their idles (`noolith.LevelPeople 0` turns them off); `noolith.SpawnCharacter <model> [motion]` and `noolith.PlayMotion <motion>` try models and motions, effect (FX) motions and the ones that move the character (root motion) included.
- The game's own scripts run: when a level is built they start a game on it as X-Ray does (`_g.script`, the class registrators, `alife()`, the actor's server object `se_actor`, `start_game_callback`), and the actor comes in bound to its script (`bind_stalker`'s `actor_binder`), which runs every frame (weather manager, game stats, sound manager, info portions, ...). The engine functions the scripts use that aren't ported yet answer nil and are listed by name: `noolith.ScriptReport` shows what runs and that list. `noolith.Scripts 0` keeps the scripts from running; `noolith.ScriptLog 1` shows what they print.
- `noolith.Lua <code>` runs Lua in the game's script engine (`noolith.Lua _VERSION`, `noolith.Lua db.actor:id()`); `noolith.CheckScripts` compiles every script of the game and lists the ones with errors (`noolith.CheckScripts run` runs each one's top level too); `noolith.ResetScripts` starts the script engine again. What's ported and what's next: `docs/ALIFE_SCRIPT_PORT.md`.

### Testing other levels and games

- `noolith.Test soc_original l01_escape` (or any game and level) prepares and plays that level.
- `noolith.Test all all noplay` prepares every level of all three games (one install per game, originals
  first): converts each game and imports each level with Nanite. Slow the first time; later runs skip what's done.
- `noolith.Levels` lists the converted games and levels (`*` = imported with Nanite).
- While playing, the level picker in the top-right corner lists every level of every converted game as `game / level` (Shift+F1 frees the mouse in the editor). Installed games that aren't converted yet are listed too; picking one converts it.
- While playing, `noolith.LoadLevel <game> <level>` (or `noolith.LoadLevel <level>` within the same game) switches level.

### The test map

1. Once: in the editor console run `noolith.CreateTestLevel`. It creates `/Game/Noolith/Maps/L_NoolithTest` (and the base materials if they're missing). Commit `Content/Noolith`.
2. Open that map and press **Play**. Its **NoolithTestBootstrap** actor selects the game, converts it first if it hasn't been converted yet, loads the level and places the models. Change the game, level, models and extra console commands in its Details panel.
3. Optional: make it the default under **Project Settings → Maps & Modes** (*Editor Startup Map* and *Game Default Map*).

Long tasks (conversion, loading a level, `noolith.TestTextures`) show a progress bar with a time estimate that updates in place, on screen (editor viewport and Play) and in the editor's status-bar progress indicator. The Output Log gets one line when a task starts, one per finished stage and FINISHED (or FAILED) at the end.

### Comparing with Nanite (editor only)

Runtime-built level meshes can't use Nanite (only the editor can build Nanite data). To compare:

1. Play and load a level as usual. In the editor, loading a level imports its meshes as Nanite assets in `Content/Converted` (git-ignored, never shipped) when they're missing or were imported by an older version, with progress on screen, then loads it. This happens once per level (and again only for the meshes an update changes). `noolith.ImportNanite <level> [game] [all]` does the same by hand.
2. The level uses the imported meshes (the summary line says how many).
3. To compare, set `noolith.LevelNanite 0` and load again (Play again, or `noolith.LoadLevel zaton` in a fresh Play). Useful: `stat fps`, `stat unit`, `stat gpu`.

### By hand

1. Open the project and open the console (**Window → Output Log**, then the `Cmd` box at the bottom).
2. `noolith.DetectGames` lists the S.T.A.L.K.E.R. installs found through GOG, Steam and Epic, with their names (`soc_original`, `cop_ee`, ...).
3. `noolith.Convert cop_original` converts that install into `ConvertedData/cop_original` in the background. Progress shows on screen and in the Output Log. Other forms: `noolith.Convert all`, `noolith.Convert <game folder>`, and options `glb`, `level=zaton`, `steps=textures,models,levels`.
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

