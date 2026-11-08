# A-Life and script port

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
| `Source/ThirdParty/LuaJIT` | `Externals/LuaJIT` (same commit, 5a5cd82e) | done |
| `Source/ThirdParty/luabind` | `Externals/luabind` (same commit, 8da131b) | done |
| `Source/NoolithScript` (`Private/Core`, `FNoolithScriptEngine`) | `xrScriptEngine`, the first script exports | X-Ray's script start and a new game run; the actor's script runs every frame (see step 1) |
| `Source/Noolith/NoolithScripting` | `CLevel`'s side of the scripts | the game started at level load, the actor bound and updated each frame |
| `Source/Noolith/NoolithServerEntities` | `xrServerEntities` | `CSE_ALifeObject`, `CSE_ALifeObjectPhysic`, `CSE_ALifeObjectHangingLamp` |
| `Source/Noolith/NoolithPopulation` | spawn and config reading | `all.spawn` objects, patrol paths, game graph; `system.ltx` with inheritance; character profiles |
| `Source/Noolith/NoolithPhysics` | `xrPhysics` shells (`CPHShell`, `PHShellBuildJoint.h`) on Unreal's physics | loose objects, doors, hanging lamps |
| `Source/Noolith/NoolithSkeletal` | `CKinematicsAnimated`, `CBlend` | partitions, blending, FX motions, root motion |
| (to come) `Source/NoolithALife` | `xrGame/alife_*` | |
| (to come) `Source/NoolithGame` | the rest of `xrGame` | |

Rules kept throughout:

- Behaviour as in OpenXRay's source, file by file, so the scripts see what they expect.
- The ported logic is plain C++ without Unreal types (`Converter/NoolithData`, `NoolithScript/Private/Core`),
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
- A new game (`CALifeSimulator`): `alife()`, the actor's server object made from its script class
  (`se_actor`) and registered (`on_before_register`, `on_register`, `on_spawn`), the
  `start_game_callback` of `alife.ltx`.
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
  `cse_abstract`, `cse_alife_object`, `cse_alife_dynamic_object`, `cse_visual`,
  `cse_alife_dynamic_object_visual`, `cse_alife_creature_abstract` (team, squad, group, health,
  `alive`, `on_death`), `cse_alife_trader_abstract` (profile, community, rank, reputation),
  `cse_ph_skeleton`, `cse_alife_creature_actor`, `alife_simulator` (`actor`, `object`, `has_info`,
  `switch_distance`).
- Everything else the engine exports comes from the game's own `lua_help.script` as placeholders:
  classes the scripts can derive from (their constructors run the base's), constants with the
  game's values, functions that answer nil and report their name once (`noolith.ScriptReport`).

Next:

- `game_graph()` from the game's `game.graph`: Call of Pripyat's `sim_board` fills its start
  positions from it when the actor registers (until then that part of `se_actor:on_register` stops).
- The engine firing the `set_callback` callbacks (items taken and dropped, tasks, trade),
  `sound_object`, `particles_object`, the post-process and camera effectors drawn.
- Script processes and threads (`CScriptProcess`, `CScriptThread`) for the level's scripts.

### 2. Server entities

- Every `CSE_*` class's `STATE_Read` / `UPDATE_Read` (and the writes, for saves), by spawn version.
- Script server classes (`se_stalker`, `se_smart_terrain`, ... in the scripts) created through the
  exported `object_factory`, as X-Ray creates them.
- Check: `noolith.ALifeDump` lists every object of `all.spawn` with its class and fields.

### 3. The offline simulator

- `CALifeSimulator`: spawn registry, object registry, graph registry (objects per game graph
  vertex), story registry, time manager (`alife.ltx` time factor, already used by the day cycle),
  the scheduler (`alife.ltx` update rates), offline movement along the game graph.
- Call of Pripyat: the scripts' simulation board fills its start positions (replacing
  `NoolithLevelPopulation`'s fixed choices), squads pick targets, smart terrains respawn.
- Check: `noolith.ALife` shows squads moving between smart terrains while the clock runs fast.

### 4. Online and offline

- Objects within the switch distance (`alife.ltx`) come online as Unreal actors on the level, and
  go offline again; the actors are made from their server entity (model, profile, inventory).
- The level graph (`level.ai`) and game graph for positions, covers and paths: X-Ray's
  `CLevelGraph` and path finding, since the scripts name level vertices, patrols and smart covers.

### 5. AI and logic

- Stalkers: movement, sight, memory, the stalker planner and its animation manager on top of
  `UNoolithAnimInstance` (partitions and motions as the game names them).
- Monsters: their brains and states.
- `game_object`'s script API, so `xr_logic` schemes run: walking patrols, campers, remarks,
  meetings, combat.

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
