# Noolith status

This file was last updated on 5 November 2026.

## Session 2 (written to disk, not yet compiled)
- **Footsteps by surface:**
  - Collision now records each triangle's game material. This needs the levels converted again; `noolith.Test` does that automatically, re-running only the level steps.
  - Walking, running, crouching and landing play the game's material-pair sounds from `gamemtl.xr`.
- **Reverb:**
  - Uses the `senvironment.xr` presets, converted to Unreal reverb effects.
  - Where a level has `level.snd_env`, the preset comes from it. Otherwise it is guessed from traces around the listener.
  - `noolith.SoundEnv` shows the current preset.
- **Spawns:**
  - The player starts at the level's actor spawn.
  - Props come from `level.spawn` as instanced meshes, with box collision for larger ones.
  - Characters and monsters are skipped.
- **Grass:**
  - Ported from X-Ray's detail manager, using the same random sequences.
  - Placed in 16 m blocks around the camera, on the collision surface.
  - Sways with the new `M_NoolithGrass` material.
- **Particles:**
  - The Particle System API actions are ported. All 921 CoP effects and 350 groups parse and simulate without NaNs.
  - Drawn as camera-facing sprites with `M_NoolithParticle` and `M_NoolithParticleAdd`.
  - The level's `level.ps_static` effects play.
  - Distortion (heat-haze) effects are not drawn.
- **Water and glass:** new `M_NoolithWater` (ripples, drifting texture, fresnel) and `M_NoolithGlass` materials.
- **Clouds:**
  - The X-Ray cloud layer is added to `M_NoolithSky`.
  - Clouds use the weather's `clouds_texture` and `clouds_color`.
- **Weather:**
  - Weather changes blend over gradually.
  - Call of Pripyat weather changes by itself each game hour, using `dynamic_weather_graphs.ltx`.
- **Texture streaming:**
  - Each Play records the textures used.
  - `noolith.ImportTextures` turns them into texture assets that Unreal streams, and `noolith.Test` runs it.
- **Packaging:**
  - `noolith.SetupPackaging` cooks `/Game/Noolith` and the maps, and never cooks `/Game/Converted`.
  - A packaged build stores its data in `%LOCALAPPDATA%` when there is no `ConvertedData` folder next to the game.
- **Settings:** new options for footstep volume, reverb, grass, particles, clouds, changing weather and props.

## Still to do
1. Skeletal meshes and animation: characters, monsters, door and lamp animations. This needs an editor import, like the Nanite import.
2. Physics for physic objects, which are static for now.
3. Opening doors.
4. Heat haze.
5. Particle bounce and collision.
6. Child effects of particles.
7. Hemi AO.
8. Rain, which `rain_density` already gives.
9. A real packaged-build run.

## Unverified
- Everything above, since none of it has been compiled yet.
- From session 1: sky orientation, fog density, lamp brightness and terrain detail scale.
