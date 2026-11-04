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

1. Build the converter (see `Converter/README.md`) and convert a game into `ConvertedData/<game>`:
   ```powershell
   cd Converter
   .\build\NoolithConverter\Release\NoolithConverter.exe convert "C:\Program Files (x86)\GOG Galaxy\Games\S.T.A.L.K.E.R. Call of Pripyat" ..\ConvertedData\cop_original
   ```
2. Open the project. Once, in the editor console: `noolith.CreateBaseMaterials`. This creates Noolith's base materials in `Content/Noolith`; commit them.
3. Press Play, open the console and try:
   - `noolith.Game cop_original` (or `soc_ee`, `cs_original`, ...) to pick which converted game to use
   - `noolith.ListLevels`, then `noolith.LoadLevel zaton`
   - `noolith.SpawnModel dynamics/weapons/wpn_lr300/wpn_lr300`
   - `noolith.ShowTexture wood/wood_board1`
