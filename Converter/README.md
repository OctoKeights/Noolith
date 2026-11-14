# Noolith Converter

A C++17/20 library that reads the player's own S.T.A.L.K.E.R. install and, over time, converts it into the formats Noolith loads. It's separate from the Unreal project so it can run during install, from a launcher, or on its own.

## Inside Unreal (normal use)

The library is compiled into the game as the `NoolithData` module (`Source/NoolithData` includes these sources), so the editor and the game convert installs themselves: `noolith.DetectGames`, then `noolith.Convert <name>` in the console. See the project README. The command-line tool below is optional, for batch use and debugging.

| Part | What it is |
|---|---|
| `NoolithData/` | Static library: install detection, archive reading, codecs, and the game's virtual file system. |
| `NoolithConverter/` | Command-line front end. |
| `Tests/` | Self-tests (`ctest`). |
| `ScriptHarness/` | The games' scripts run outside Unreal on a converted game (off by default: `NOOLITH_BUILD_SCRIPT_HARNESS`; see its README). |

## Supported installs

Every game in both editions: Shadow of Chernobyl, Clear Sky and Call of Pripyat, original (final patches) and the 2025 Enhanced Editions. Installs are found through GOG Galaxy, Steam and the Epic Games Launcher, or by passing a folder.

## Build (Windows, Visual Studio 2022)

Either open the `Converter` folder in Visual Studio (**File → Open → Folder**; Visual Studio picks up `CMakeLists.txt` automatically), or from a Developer PowerShell:

```powershell
cmake -S . -B build -G "Visual Studio 17 2022"
cmake --build build --config Release
ctest --test-dir build -C Release
```

The program ends up at `build\NoolithConverter\Release\NoolithConverter.exe`.

## Commands

```text
NoolithConverter detect                                   find installs (GOG, Steam, Epic)
NoolithConverter identify <game-folder>                   show the game and edition
NoolithConverter archives <game-folder>                   list archives and how each is stored
NoolithConverter list     <game-folder> [pattern]         list files after patches are applied
NoolithConverter index    <out-dir> [game-folder...]      write a .tsv file index per install
NoolithConverter extract  <game-folder> <pattern> <out-dir>
NoolithConverter verify   <game-folder> [pattern]         decompress files and check CRCs
NoolithConverter textures <game-folder> <out-dir> [pattern]   convert textures to .ntex + textures.json
NoolithConverter levels   <game-folder>                    list the levels in an install
NoolithConverter convert  <game-folder> <out-dir> [options] the full install-time conversion
    --steps textures,models,animations,physics,levels,text,copy     (default: all)
    --level <name>      only this level (repeatable)
    --pattern <pattern> only matching game paths (models, animations, physics, text, copy)
    --glb               also write .glb copies of models and level cells (view in Blender)
    --threads N
```

The normal way to run it, for each install:

```powershell
.\build\NoolithConverter\Release\NoolithConverter.exe convert "C:\Program Files (x86)\GOG Galaxy\Games\S.T.A.L.K.E.R. Call of Pripyat" ..\ConvertedData\cop_original
```

## What `convert` produces

| Output | From | Notes |
|---|---|---|
| `*.ntex`, `textures.json` | `*.dds`, `*.thm`, `textures.ltx` | GPU-compressed data kept as is |
| `meshes/**.nmesh`, `models.json` | `meshes\*.ogf` | static, hierarchical, progressive and skinned models; highest LOD; bones + weights kept |
| `meshes/**.nanim`, `animations.json` | `meshes\*.omf` | every motion, bone-local keys at 30 fps, motion flags and blend parameters |
| `physics.json` | `meshes\*.ogf` (skeletons) | every bone's collision shape (box, sphere, cylinder), joint type and limits, friction, break force, mass, in Unreal space |
| `levels/<name>/` | `level`, `level.geom`, `level.cform` | geometry merged per 100 m cell, instanced trees, collision per cell, static lights, `level.json` |
| `config(s)/**`, `scripts/**` | configs, UI (`ui\*.xml`, `textures_descr`), text, fonts, Lua | re-encoded to UTF-8 (XML declarations updated); the UI fonts' character tables (`textures\ui\*.ini`) copied |
| `sounds/**`, `spawns/**`, `ai/**`, per-level game files | | copied unchanged for later steps |
| `manifest.json` | | game, edition, source folder, and per step the converter version, whether it covered every file, the install's source fingerprint (`VirtualFileSystem::SourceFingerprint`: sizes and dates of `fsgame.ltx`, the archives and `gamedata\`'s loose files), counts; data is current once every step has run completely from the install as it is |

All geometry is converted to Unreal space: centimetres, X forward, Y right, Z up. File layouts are documented in the headers (`Texture.h`, `Mesh.h`, `Animation.h`, `Level.h`); the Unreal loaders in `Source/Noolith` read the same layouts.

Patterns use `*` and `?` and ignore case, e.g. `"levels\zaton\*"` or `"*.ogf"`.

Example: index every detected install:

```powershell
.\build\NoolithConverter\Release\NoolithConverter.exe index out
```

## Converting textures

```powershell
.\build\NoolithConverter\Release\NoolithConverter.exe textures "C:\Program Files (x86)\GOG Galaxy\Games\S.T.A.L.K.E.R. Call of Pripyat" ..\ConvertedData\cop_original
```

Writes one `.ntex` per texture (same folders as in the game, e.g. `textures/wood/wood_board1.ntex`, `levels/zaton/lmap#1_1.ntex`) and a `textures.json` index with each texture's format, role (diffuse, bump, lightmap, ...), sRGB flag and its bump/detail/material parameters. `.ntex` keeps the original GPU-compressed data, so there's no quality loss. The format is documented in `NoolithData/include/NoolithData/Texture.h`, and the Unreal loader in `Source/Noolith/NoolithTextureLoader.cpp` reads it.

Folder names under `ConvertedData` follow `<soc|cs|cop>_<original|ee>`, which is what the game's `noolith.Game` setting expects.

## How game data is resolved

Archives are mounted in X-Ray's order: archives in the game root, then those in the folders the game's `fsgame.ltx` names, in its order (recursing where it says so: Anomaly's `db\` and its subfolders), then `mods\`. Without an `fsgame.ltx` the folders are `mp\`, `levels\`, `resources\`, `localization\`, `patches\`. Loose files come from the folder `fsgame.ltx` gives as `$game_data$` (`gamedata\`). A later archive replaces files from an earlier one, so patches win. Loose files in `gamedata\` override everything. Archives whose header says `auto_load = false` (multiplayer map packs) aren't mounted. `languages\` (Clear Sky's alternative localisations) isn't mounted either.

Shadow of Chernobyl's original archives have encrypted file tables. The reader tries the worldwide key, then the Russian one.

## Status

- [x] Find and identify installs
- [x] Read every archive format; decompress and CRC-check files
- [x] Texture conversion: DDS + THM/textures.ltx → `.ntex` + `textures.json` (2D, cube, volume)
- [x] Models (OGF → `.nmesh`, optional `.glb`)
- [x] Animations (OMF → `.nanim`)
- [x] Levels (geometry, trees, collision, lights)
- [x] Configs, scripts and text re-encoded to UTF-8
- [ ] Cube and volume textures in Unreal; sky and weather
- [ ] Skeletal meshes and animation playback in Unreal
- [ ] Sounds, particles, details (grass), level spawn data
