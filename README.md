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
| `Converter` | Standalone C++ converter that reads the original game data (see `Converter/README.md`) |
| `Config` | Project settings |
| `ConvertedData/` | Output of the asset converter (git-ignored, never committed) |

## Trying converted data

Everything happens inside the Unreal editor; no external tool is needed.

### Quick start: one command

In the editor console, run `noolith.Test`. It does whatever is still missing, then presses Play:
converts the game, creates the base materials, imports the level with Nanite, creates and opens the
test map, and loads the level with the test models. Steps that are already done are skipped, so
afterwards it just starts Play.

Options: `noolith.Test [game] [level] [nanite=0|1] [reconvert] [reimport] [noplay]`, e.g. `noolith.Test cop_original zaton nanite=0`
to compare with runtime-built meshes. Default: `cop_original zaton nanite=1`.

### The test map

1. Once: in the editor console run `noolith.CreateTestLevel`. It creates `/Game/Noolith/Maps/L_NoolithTest` (and the base materials if they're missing). Commit `Content/Noolith`.
2. Open that map and press **Play**. Its **NoolithTestBootstrap** actor selects the game, converts it first if it hasn't been converted yet, loads the level and places the models. Change the game, level, models and extra console commands in its Details panel.
3. Optional: make it the default under **Project Settings → Maps & Modes** (*Editor Startup Map* and *Game Default Map*).

Long tasks (conversion, loading a level, `noolith.TestTextures`) show a progress bar with a time estimate that updates in place, on screen (editor viewport and Play) and in the editor's status-bar progress indicator. The Output Log gets one line when a task starts, one per finished stage and FINISHED (or FAILED) at the end.

### Comparing with Nanite (editor only)

Runtime-built level meshes can't use Nanite (only the editor can build Nanite data). To compare:

1. Without Play, run `noolith.ImportNanite zaton`. It imports Zaton's meshes as Nanite assets in `Content/Converted` (git-ignored, never shipped). Run `noolith.CreateBaseMaterials` again first so the base materials allow Nanite.
2. Play and load Zaton as usual: the level uses the imported meshes (the summary line says how many).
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
