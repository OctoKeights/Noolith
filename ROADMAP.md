# Noolith roadmap

## Decisions

- **Animation:** real Unreal skeletal meshes, built at runtime from the converted models and animation sets (`.nmesh`, `.nanim`), so they also work in packaged builds. X-Ray's motions are played by `UNoolithAnimInstance` (`Source/Noolith/NoolithSkeletal.h`).
- **Game logic:** port OpenXRay's xrGame and its Lua scripting (A-Life, scripts, dialogs, trading, inventory rules, weapon stats). Unreal draws and simulates the world. Plan: `docs/ALIFE_SCRIPT_PORT.md`.
- **Engine split:** X-Ray behaviour (data and config reading, weather, particles, scripts, A-Life, AI, items) in plain C++ libraries without Unreal types (`Converter/NoolithData`, the script engine's `Core`), tested outside Unreal; Unreal is the front end (drawing, physics, sound, input, UI), and its code only turns the libraries' results into Unreal objects.
- **Nanite:** optional. Levels are built at runtime by default, packaged builds included; `noolith.LevelNanite 1` uses Nanite imports in the editor.
- **Order:** animation first, then three tracks side by side:
  - weapons, inventory, HUD and PDA;
  - NPCs, A-Life and traders;
  - the world: physics for loose objects, opening doors, rain, heat haze.

## Status

1. **Animation (working):** runtime skeletal mesh builder, `.nanim` loader and sampler, `ANoolithAnimatedModel`, `noolith.SpawnCharacter <model> [motion]` and `noolith.PlayMotion <motion>`.
2. **X-Ray blending (written, not yet built):** motions play on their partition (a stalker's legs, torso and head separately), fading in and out at the game's accrue and falloff rates, mixed as MixInterlerp does; idles are picked per partition. `.nanim` version 2 keeps the partitions; older converted data has its animations converted again by itself when a level loads.
3. **FX motions and root motion (written, not yet built):** FX motions are added on their bone and the bones below it, rising to their power and falling away again (CBlend); root mover motions carry the object along with the root bone, as `animation_movement_controller` does.
4. **People in the level (written, not yet built):** Call of Pripyat's simulation start positions (squads at their spawn points or smart terrains, models from spawn sections and character profiles), and the creatures in Shadow of Chernobyl's and Clear Sky's `all.spawn`, standing in their idle. `noolith.LevelPeople 0` turns it off.
5. **Script engine (written, not yet built):** LuaJIT and luabind (OpenXRay's forks) in the NoolithScript module; scripts load as X-Ray's script engine loads them (namespaces, loading on first use, `require`) and run: X-Ray's script start, a new game at level load (`alife()`, the actor's `se_actor`, `start_game_callback`) and the actor's `actor_binder` every frame. The engine's script functions ported so far are the ones that start: logging, `ini_file`, `system_ini`, vectors, game time, the console, `getFS`, `device()`, the clsid table, `object_factory`, `game_object` basics and info portions, `level` basics, the server objects' base classes and `alife()`'s registry; the rest are placeholders made from the game's own `lua_help.script` that report themselves (`noolith.ScriptReport`). `noolith.Lua`, `noolith.CheckScripts [run]`, `noolith.ResetScripts`, `noolith.Scripts`, `noolith.ScriptLog`.
6. **Physics (written, not yet built):** the converter's new `physics` step writes every skeleton's bone shapes, joints and masses (`physics.json`); level objects of the physic object and hanging lamp classes get X-Ray's physics shell as an Unreal physics asset (bodies, hinges and other joints with the game's limits, friction, breakable joints, fixed bones), or a box for models without a skeleton. Hanging lamps get their light on the light bone. Older converted data gets its physics converted by itself when a level loads. `noolith.Physics 0` turns it off.
7. **Code review fixes (written, not yet built):** the high-priority findings of the November review across the converter, levels and assets, characters, environment, sound and scripts (`docs/CODE_REVIEW.md`, which also lists what's still open).
8. **Anomaly, step 1 (written, not yet built):** Anomaly is recognised (its launcher or `bin\AnomalyDX11.exe`; the version from its update notes) and converted as `anomaly`. Archives are mounted from the folders the game's `fsgame.ltx` names, in its order, as X-Ray's file system does (all games, not only Anomaly), and loose files come from its `$game_data$`. Folders the stores don't list are added with `noolith.AddGame <folder>` or the Install page's folder box. Next: Anomaly's scripts (its `lua_help.script` format, its extra script functions, `lua_extensions`), then A-Life on the game graph.

## Notes

- **Where NPCs come from:** Call of Pripyat's `level.spawn` and `all.spawn` have no NPCs: its scripts start them (the simulation's start positions, then smart terrains respawning). For now Noolith places the start positions itself; moving, talking and respawning come with the xrGame and Lua port.
- **Doors and lamps:** X-Ray's doors and hanging lamps move by physics (bone joints from the model's IK data), not by motions; their spawn data names the bones held still (a door's frame, a lamp's hook).

## Next

1. Scripts: the game graph for `game_graph()` (Call of Pripyat's `sim_board` fills its start positions from it when the actor registers), `set_callback`, the `level` functions the actor's script calls (`set_weather` to the day cycle, `show_indicators`, `enable_input`); then server entities and the A-Life simulator (`docs/ALIFE_SCRIPT_PORT.md`, steps 2 and 3).
2. Physics: game materials on the bodies (friction, bounce, impact sounds), items lying in the level, breakable objects.
3. Assets not imported yet:
   - UI (`ui_*.xml`, their textures, fonts) and localised text;
   - HUD models and hand animations;
   - weapon sounds and sound sets;
   - wallmark and decal shaders, light animations (`lanims.xr`);
   - `level.hom`/`level.som`, AI and level graphs;
   - videos (`.ogm`).
