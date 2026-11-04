# Noolith status

This file was last updated on 5 November 2026.

## Done (written to disk, not yet compiled)
- **Startup map:** the main menu (`L_NoolithMenu`) is now the editor startup map and the game default map, so the OpenWorld template's landscape no longer cuts into levels. `noolith.CreateMenuLevel` sets this up, and `noolith.Test` calls it.
- **Main menu:**
  - Play: one button per converted level.
  - Install: convert each detected game.
  - Settings: saved to `GameUserSettings.ini` under `[Noolith]`.
  - Quit.
- **Level picker:** a "Main menu" button was added.
- **Player character (`ANoolithCharacter`):**
  - Walk 300, sprint 550 (Shift), jump (Space), crouch (Ctrl).
  - `noolith.Fly` and `noolith.Noclip` switch between walking, flying and noclip.
  - The player is placed on the ground after each level load.
- **Sound (`UNoolithSoundSubsystem`):**
  - Decodes the game's `.ogg` files, using their X-Ray min/max distance and volume parameters.
  - Plays static level sounds from `level.snd_static`.
  - Plays random ambient sounds from the weather's sound channels.
  - Volume controls: `noolith.SoundVolume`, `noolith.AmbientVolume`.
  - Test command: `noolith.PlaySound <path>`.
- **Textures:** `noolith.TextureMaxSize` caps texture size by skipping the top mips.

## Still to do
1. Footsteps by surface material (`gamemtl.xr`) and reverb zones (`senvironment.xr`).
2. Real texture streaming, beyond the size cap.
3. A packaged (non-editor) build test.
4. Detail grass (`level.details`).
5. Props and spawns (`level.spawn`), including the player start position.
6. Particles (`level.ps_static`).
7. Water and glass.
8. Skeletal meshes and animation.
9. Hemi AO.
10. Cloud layer.
11. Weather transitions.

## Unverified
- Sky orientation.
- Fog density mapping.
- Lamp brightness calibration.
- Terrain detail scale. It needs `noolith.Test reconvert`.
