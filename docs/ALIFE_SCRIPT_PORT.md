# A-Life and script port

> Written for the Unreal version. Unreal was removed on 19 November 2026 for Bevy: the logic
> this plan ports is now in the Rust core (`Rust/noolith-script`, `Rust/noolith-data`), and what
> it says of the Unreal side is to be ported to Bevy (`docs/BEVY_FRONT_END.md`).

Noolith keeps X-Ray's game logic: OpenXRay's xrGame (A-Life, AI, items, weapons, the UI's
behaviour) ported to Unreal, running the games' own Lua scripts unchanged. Unreal draws, animates
and simulates the world; the ported logic decides what happens in it.

This file is the plan for that port: what X-Ray has, where it goes in Noolith, and the order.

## What X-Ray has

| OpenXRay | What it does | Size |
|---|---|---|
| `src/xrScriptEngine` | Lua VM (LuaJIT), script namespaces, auto-loading, script threads, functors and callbacks | ~40 files |
| `Externals/luabind` | C++ classes and functions exported to Lua (`class "name" (base)`, `game_object`, `alife()`) | header library + 22 sources |
| `src/xrServerEntities` | Server entities (`CSE_*`): every object's spawn data, saved state, network updates | ~110 files |
| `src/xrGame/alife_*` | The A-Life simulator: object registry, game graph, scheduler, offline movement, switching online and offline, story objects, respawn | ~114 files |
| `src/xrGame` (rest) | Online objects (stalkers, monsters, items, weapons, doors), AI (level graph, path finding, stalker planner, monster brains), inventory, trading, dialogs, PDA, HUD | ~2,100 files |
| `src/xrGame/*_script*.cpp` | The engine's API for scripts (`game_object` alone has hundreds of methods) | ~90 files |

The scripts (`gamedata\scripts`, converted with the game) are the other half: in Call of Pripyat
they run the simulation board (`sim_board`, `smart_terrain`, squads), every NPC's logic
(`xr_logic` schemes: walker, camper, remark, ...), dialogs, tasks, traders and the UI's windows.

## Where it goes

| Noolith | Port of | Status |
|---|---|---|
| `ThirdParty/LuaJIT` | `Externals/LuaJIT` (same commit, 5a5cd82e) | done |
| `ThirdParty/luabind` | `Externals/luabind` (same commit, 8da131b) | done |
| `Source/NoolithScript` (`Private/Core`, `FNoolithScriptEngine`) | `xrScriptEngine`, the first script exports | X-Ray's script start and a new game run; the actor's script runs every frame (see step 1) |
| `Source/Noolith/NoolithScripting` | `CLevel`'s side of the scripts | the game started at level load, the actor bound and updated each frame |
| `Converter/ScriptCore/ServerEntities` | `xrServerEntities` | the `CSE_*` classes of the released games' spawn data with their `STATE_Read` (step 2); the Unreal module's `NoolithServerEntities` keeps the physics' own reader |
| `Converter/NoolithData/Scheduler.h` (`ObjectScheduler`) | `xrEngine` `CSheduler` (`xrSheduler.cpp`, `ISheduled.h`) | the people's and monsters' level objects update through it (their binder's update and planner every 100 to 625 ms by camera distance, within the frame's time); the actor is still updated every frame by its host |
| `Source/Noolith/NoolithPopulation` | spawn and config reading | `all.spawn` objects, patrol paths, game graph; `system.ltx` with inheritance; character profiles |
| `Source/Noolith/NoolithPhysics` | `xrPhysics` shells (`CPHShell`, `PHShellBuildJoint.h`) on Unreal's physics | loose objects, doors, hanging lamps |
| `Source/Noolith/NoolithSkeletal` | `CKinematicsAnimated`, `CBlend` | partitions, blending, FX motions, root motion |
| (to come) `Source/NoolithALife` | `xrGame/alife_*` | |
| (to come) `Source/NoolithGame` | the rest of `xrGame` | |

Rules kept throughout:

- Behaviour as in OpenXRay's source, file by file, so the scripts see what they expect.
- The ported logic is plain C++ without Unreal types (`Converter/NoolithData`,
  `NoolithScript/Private/Core`),
  tested outside Unreal; Unreal code only turns its results into Unreal objects.
- Lua runs on the game thread only (as in X-Ray).
- Each step ends with a console command that shows it working on the player's own converted game.

## Order

### 1. Script engine (running)

Done:

- LuaJIT and luabind built inside the NoolithScript module (exceptions and RTTI on for it alone).
  The engine (`Private/Core`) is plain C++ with no Unreal types, so it also builds outside Unreal
  for tests; `FNoolithScriptEngine` gives it Unreal's files, log, clock and camera.
- `CScriptEngine`: namespaces, auto-load, `require`, X-Ray's libraries, the `class` system
  (`bind_class_info`, `super`), the pcall callback with tracebacks.
- `CAI_Space::SetupScriptEngine`: `_g.script`, the class registrators of `script.ltx`
  (`object_factory`, script client and server classes), the clsid table, the common scripts.
- A new game (`CALifeSimulator`): `alife()`, the `start_game_callback` of `alife.ltx`, then every
  object of `all.spawn` made from its class (the scripts' server classes through the object
  factory, the engine's own in `ServerEntities.cpp`), read from its spawn packet (`Spawn_Read`,
  each class's `STATE_Read`, the scripts' own `STATE_Read` after it) and registered as X-Ray's
  load registers them: every object's `on_before_register` first (smart covers and smart
  terrains put themselves in their registries there), then every `on_register` and `on_spawn`;
  the actor last with id 0, since its `on_register` fills the simulation's start positions from
  the smart terrains. The scripts then make the squads and their members (`alife():create`),
  which join their smart terrains.
- `CScriptBinder`: the actor (a `game_object`) bound by its section's `script_binding`
  (`bind_stalker.actor_init`), its binder's `reload`, `reinit`, `net_spawn` (with its server
  object) and `update` every frame from `UNoolithScriptSubsystem`.
- Exports: `log`, `flush`, `bit_*`, `time_global`, `ini_file`, `system_ini`, `game_ini`,
  `create_ini_file`, `vector`, `vector2`, `Fbox`, `Frect`, `fcolor`, `flags*`, `game.CTime`,
  `game.time`, `game.get_game_time` (the day cycle's clock from `alife.ltx`'s start date),
  `get_console`, `getFS`, `device()`, `level.name`, `level.object_by_id`, `level.get_time_*`,
  `level.get_game_difficulty`, `game_object` (id, name, section, position, direction, info
  portions, `bind_object`, `set_callback`: kept per object, fired by nothing yet), `object_binder`,
  `level.show_indicators` / `hide_indicators` (the HUD), `level.enable_input` / `disable_input`
  (the player's movement and look), `level.set_weather` / `get_weather` (onto the environment
  subsystem, which then leaves the hourly weather to the scripts' weather manager),
  `level.add_pp_effector` / `remove_pp_effector` (kept by id and logged; no effector is drawn),
  `net_packet`, the server classes of the released games' spawn data (`cse_abstract` with
  `Spawn_Read`, `cse_alife_object` with `spawn_ini`, `cse_alife_dynamic_object`, `cse_visual`,
  `cse_ph_skeleton`, `cse_shape`, `cse_motion`, `cse_alife_space_restrictor`,
  `cse_alife_smart_zone`, `cse_alife_level_changer`, `cse_smart_cover`, the zones
  (`cse_custom_zone`, `cse_anomalous_zone`, `cse_torrid_zone`, `cse_zone_visual`,
  `cse_alife_team_base_zone`), the objects (`cse_alife_object_physic`, `_hanging_lamp`,
  `_breakable`, `_climable`, `_projector`, `cse_alife_inventory_box`, `cse_alife_helicopter`), the
  items (`cse_alife_inventory_item`, `cse_alife_item` and its ammo, weapons, grenades, explosives,
  torch, detectors, PDA, documents, artefacts, outfits, helmets), the creatures
  (`cse_alife_creature_abstract` with team, squad, group, health, `alive`, `on_death`;
  `cse_alife_monster_abstract` with `group_id`, `m_smart_terrain_id`, `brain()`;
  `cse_alife_trader_abstract`; `cse_alife_human_abstract`, `cse_alife_human_stalker`,
  `cse_alife_monster_base`, `cse_alife_trader`, `cse_alife_creature_actor`),
  `cse_alife_online_offline_group` (`register_member`, `squad_members`, `commander_id`, the
  location types), `CALifeSmartTerrainTask`, `CALifeMonsterBrain`; `patrol` and
  `level.patrol_path_exists` (the paths of `all.spawn`); `alife_simulator` (`actor`, `object`,
  `story_object`, `create`, `release`, `has_info`, `switch_distance`, `level_name`, `level_id`).
  `noolith.ALifeReport` sums the simulation up (its objects, squads, who's online, where the
  actor is).
- Everything else the engine exports comes from the game's own `lua_help.script` as placeholders:
  classes the scripts can derive from (their constructors run the base's), constants with the
  game's values, functions that answer nil and report their name once (`noolith.ScriptReport`).

Next:

- The engine firing the `set_callback` callbacks (items taken and dropped, tasks, trade),
  `sound_object`, `particles_object`, the post-process and camera effectors drawn.
- Script processes and threads (`CScriptProcess`, `CScriptThread`) for the level's scripts.

### 2. Server entities (reading done)

- Every `CSE_*` class's `STATE_Read` / `UPDATE_Read` (and the writes, for saves), by spawn version.
- Script server classes (`se_stalker`, `se_smart_terrain`, ... in the scripts) created through the
  exported `object_factory`, as X-Ray creates them.
- Check: `noolith.ALifeDump` lists every object of `all.spawn` with its class and fields.
- **Status (written, not yet built in Unreal):** every class's reads for Call of Pripyat's spawn
  version (the smart terrains' save markers come out where they should, so the reads are exact),
  the script classes made through `object_factory` with every overridable function exported.
  Missing: the writes (`STATE_Write`, `UPDATE_Write`) for saves. `noolith.ALifeReport` sums the
  simulation up instead of a full dump. A parallel port on the `build-fixes-and-unattended-check`
  branch read every class of all three games' `all.spawn` (spawn versions 128, 118 and 124) and
  had a few more classes (projectors, cars, zombies, rats, team base zones); it was set aside for
  this one, which also runs the simulation, and the reads still have to be checked against
  Shadow of Chernobyl's and Clear Sky's spawn versions.

### 3. The offline simulator

- `CALifeSimulator`: the spawn registry and object registry are done (a new game's objects from
  `all.spawn`, `alife():create` and `release`); to come: the graph registry (objects per game
  graph vertex), the story registry, the time manager (`alife.ltx` time factor, already used by
  the day cycle), the scheduler (`alife.ltx` update rates: the smart terrains' and squads'
  `update()`), offline movement along the game graph.
- Call of Pripyat: the scripts' simulation board fills its start positions when the actor
  registers (done: the squads and their members exist as server objects); next the scheduler, so
  squads pick targets and smart terrains respawn, and the level's people made from these objects
  instead of `NoolithLevelPopulation`'s fixed choices.
- Check: `noolith.ALifeReport` and the people walking in from far off show squads moving
  between smart terrains.
- **Status (written, not yet built in Unreal):** the object and story registries, the spawn
  registry's new game (`all.spawn`: 6968 objects on Call of Pripyat, then the scripts' 120-150
  squads), the specific characters and communities, goodwill, info portions, the scheduler. The
  scripts' simulation board fills its start positions and the smart terrains give out their jobs;
  squads and lone creatures travel offline along the game graph to their tasks (the brains and the
  detail path manager), so squads go from smart terrain to smart terrain and respawn. Missing: the
  time manager's own clock (the day cycle's is used), the surge manager.

### 4. Online and offline

- Objects within the switch distance (`alife.ltx`) come online as Unreal actors on the level, and
  go offline again; the actors are made from their server entity (model, profile, inventory).
- The level graph (`level.ai`) and game graph for positions, covers and paths: X-Ray's
  `CLevelGraph` and path finding, since the scripts name level vertices, patrols and smart covers.
- **Status (written, not yet built in Unreal):** switching as `CALifeSwitchManager` does (online
  within `switch_distance * (1 - switch_factor)`, offline past `* (1 + switch_factor)`, a squad by
  its nearest member and with all of them, a dead body staying online); `UNoolithScriptSubsystem`
  shows the online people and monsters as their models with their condition, a squad's members
  around its spot, and sends their deaths back (`on_death`, the squad's `on_npc_death`). Missing:
  their level objects and binders (step 5), positions going back from the level.

### 5. AI and logic

- Stalkers: movement, sight, memory, the stalker planner and its animation manager on top of
  `UNoolithAnimInstance` (partitions and motions as the game names them).
- Monsters: their brains and states.
- `game_object`'s script API, so `xr_logic` schemes run: walking patrols, campers, remarks,
  meetings, combat.
- **Status (written, not yet built in Unreal):** step one, before the schemes: the online people
  and monsters walk the level graph (`NoolithData/Game/LevelWalker.h`) to where their smart
  terrains' jobs are and stand there; Unreal plays their walk and run motions. Step two: they are
  level objects with their binders (`xr_motivator`, `bind_monster`: reload, reinit, net_spawn,
  update, net_destroy, the death callback); the action planner (`NoolithData/ActionPlanner.h`,
  exported by `Core/ScriptPlanner.cpp`) and a person's motivation planner (`Core/StalkerPlanner.h`)
  run the state manager and the logic schemes; `Core/ScriptPeople.cpp` answers `game_object` for
  them (condition, community, relations, sounds, restrictions, and the movement, sight and
  animation wishes, kept and taken at once). Missing: walking the schemes' paths, the animations
  and sight played, memory, combat.

### 6. Items, weapons, traders, UI

- Inventory, items, weapons (stats from the configs, HUD models and hand animations), trading,
  dialogs, tasks, PDA.
- The UI from the game's `ui_*.xml`, textures and fonts (to be imported), with its script windows.

## Risks

- luabind needs RTTI and exceptions; Unreal is built without RTTI. Kept to the modules that need it,
  with exported classes Noolith's own.
- The script API is large: `game_object`, `alife()`, `level`, `CUIWindow` and others. It is added
  as scripts need it, with the missing calls reported by name.
- Saves: X-Ray's save format is the server entities' writes; they're ported with the reads.
