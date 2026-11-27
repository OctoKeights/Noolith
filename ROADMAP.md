# Noolith roadmap

## Decisions

- **Front end:** Monorok (`https://github.com/OctoKeights/Monorok`), in `Rust/noolith-monorok`
  (`docs/MONOROK_FRONT_END.md`), giving the entire repository zero crates.io dependencies.
  Bevy, Solari and Avian were replaced on 25 November 2026 (`bevy-last` at `9b8f60b` keeps the
  completed Bevy front end; `docs/BEVY_FRONT_END.md`). Unreal was removed on 19 November 2026
  (`unreal-last` at `48f6052`).
- **Core:** Rust (`Rust/`), ported from the C++ core and checked against it on the games'
  files (`docs/RUST_REWRITE.md`).
  - It holds X-Ray's behaviour: the formats, configs, weather, particles, scripts, A-Life, AI,
    items, combat and UI windows.
  - The front end only turns its results into what is drawn and played, and passes input
    back.
- **Game logic:** port OpenXRay's xrGame and its Lua scripting (A-Life, scripts, dialogs,
  trading, inventory rules, weapon stats). Plan: `docs/ALIFE_SCRIPT_PORT.md`.
- **The C++ core:** it stays as the reference until the game no longer needs the comparisons.
- **Animation:** skinned meshes built at runtime from the converted models and animation sets
  (`.nmesh`, `.nanim`), with X-Ray's own blending.
- **Order:** the Bevy port's stages (`docs/BEVY_FRONT_END.md`):
  1. the game shell;
  2. the level;
  3. models and animation;
  4. the player;
  5. sound;
  6. the game (scripts, A-Life, anomalies);
  7. the game's UI;
  8. particles;
  9. tools.

  As of 28 November 2026, all nine front-end stages (1 to 9) and all five post-port game and
  polish stages (*Call of Pripyat*, *Clear Sky*, *Shadow of Chernobyl*, *Anomaly* and physics /
  world polish) run natively on the **Monorok Engine** (`Rust/noolith-monorok`, zero crates.io
  dependencies): the game shell, levels and Vulkan 1.3 ray-traced lighting (`gHiResPbrArray`
  `512x512` hardware-wrap textures, dual `sky2` weather cubemaps + scrolling clouds, 4-channel
  terrain splatting + triplanar cliffs, SVGF-safe `*_bump` + `*_bump#` normal maps, and `48`
  deterministic punctual lamps), zero-readback GPU compute skeletal skinning (`csSkinVerticesBatch`)
  and `JoltWorld` physics with `gamemtl.xr` friction/bounce/impacts, breakable joints, `O_BRKBL`
  shattering glass panes and `CPHDestroyable` crates, the player (`CharacterVirtual`), weapons,
  static/dynamic wallmarks, `level.hom` view occlusion and `level.som` 3D sound occlusion with FDN
  reverb, LuaJIT scripting across all three trilogy games and Anomaly, persistent A-Life across
  level changers, `SavedGame` v2 serialization, online NPC and monster AI, anomalies, GPU `.ppe`
  post-process curves, detectors, bolts, hand and launched grenades, technician upgrades, the
  games' `1024x1024`-atlas UI (with rotated/quarter-turned/additive sprites and `.ogm` videos),
  multi-threaded particles, and Stage 9's developer console, `ShowTexture` viewer, unattended
  `noolith.Test` runner and `--benchmark` profiler.

## What the Unreal version had (to 19 November 2026)

The list below is history: what was written for Unreal before it was removed. "Written, not yet
built" means it was never built in Unreal. Each item's X-Ray part, in `NoolithData`, the
script engine's `Core` or the converter, is now in the Rust core, ported and checked against the
C++. Its Unreal part is on the branch `unreal-last`, and is to be ported to Bevy, as
`docs/BEVY_FRONT_END.md` lays out.

### 1. Animation

*Working.*

Runtime skeletal mesh builder, `.nanim` loader and sampler, `ANoolithAnimatedModel`,
`noolith.SpawnCharacter <model> [motion]` and `noolith.PlayMotion <motion>`.

### 2. X-Ray blending

*Written, not yet built.*

Motions play on their partition (a stalker's legs, torso and head separately), fading in and
out at the game's accrue and falloff rates, mixed as MixInterlerp does; idles are picked per
partition. `.nanim` version 2 keeps the partitions; older converted data has its animations
converted again by itself when a level loads.

### 3. FX motions and root motion

*Written, not yet built.*

FX motions are added on their bone and the bones below it, rising to their power and falling
away again (CBlend); root mover motions carry the object along with the root bone, as
`animation_movement_controller` does.

### 4. People in the level

*Written, not yet built.*

Call of Pripyat's simulation start positions (squads at their spawn points or smart terrains,
models from spawn sections and character profiles), and the creatures in Shadow of Chernobyl's
and Clear Sky's `all.spawn`, standing in their idle. `noolith.LevelPeople 0` turns it off.

### 5. Script engine

*Written, not yet built.*

LuaJIT and luabind (OpenXRay's forks) in the NoolithScript module; scripts load as X-Ray's
script engine loads them (namespaces, loading on first use, `require`) and run: X-Ray's script
start, a new game at level load (`alife()`, the actor's `se_actor`, `start_game_callback`) and
the actor's `actor_binder` every frame. The engine's script functions ported so far are the
ones that start: logging, `ini_file`, `system_ini`, vectors, game time, the console, `getFS`,
`device()`, the clsid table, `object_factory`, `game_object` basics and info portions, `level`
basics, the server objects' base classes and `alife()`'s registry; the rest are placeholders
made from the game's own `lua_help.script` that report themselves (`noolith.ScriptReport`).

`noolith.Lua`, `noolith.CheckScripts [run]`, `noolith.ResetScripts`, `noolith.Scripts`,
`noolith.ScriptLog`.

### 6. Physics

*Written, not yet built.*

The converter's new `physics` step writes every skeleton's bone shapes, joints and masses
(`physics.json`); level objects of the physic object and hanging lamp classes get X-Ray's
physics shell as an Unreal physics asset (bodies, hinges and other joints with the game's
limits, friction, breakable joints, fixed bones), or a box for models without a skeleton.
Hanging lamps get their light on the light bone. Older converted data gets its physics
converted by itself when a level loads. `noolith.Physics 0` turns it off.

### 7. Code review fixes

*Written, not yet built.*

The high-priority findings of the November review across the converter, levels and assets,
characters, environment, sound and scripts (`docs/CODE_REVIEW.md`, which also lists what's
still open).

### 8. Anomaly, step 1

*Written, not yet built.*

Anomaly is recognised (its launcher or `bin\AnomalyDX11.exe`; the version from its update
notes) and converted as `anomaly`. Archives are mounted from the folders the game's
`fsgame.ltx` names, in its order, as X-Ray's file system does (all games, not only Anomaly),
and loose files come from its `$game_data$`. Folders the stores don't list are added with
`noolith.AddGame <folder>` or the Install page's folder box. Its `lua_help.script` is read for
the placeholders and its new game makes its objects (14 Nov).

Next: what Anomaly's engine adds (`marshal`, `lfs`, `ini_file`'s additions, `lua_extensions`'
string and table functions, then the exports its `lua_help.script` lists;
`docs/PLAYTHROUGH_GAPS.md`), then A-Life on the game graph.

### 9. The games' UI, step 1

*Written, not yet built.*

X-Ray's UI core ported to the library (`NoolithData/Ui`): the UI XML reader with its paths and
widescreen variants, texture descriptions, bitmap fonts, the string table, colour definitions,
the window tree (statics, text, buttons, check boxes, frames, progress bars, scroll views,
lists, tabs, edit boxes, combo boxes, track bars), dialogs and the message box, key bindings,
and the main menu with its sliding list and magnifier (`CUIMMShniaga`); exported to the scripts
(`CUIWindow` and the controls, `CScriptXmlInit`, `CUIScriptWnd`, `ui_events`, `main_menu`, the
keys).

Call of Pripyat's `ui_main_menu.script` and its option dialogs run on it outside Unreal (the
harness renders them).

In Unreal, `UNoolithGameUiSubsystem` draws the core's quads with one Slate widget and feeds it
the mouse and keys; the launcher's **Main menu** button opens the game's own menu, New game
loads its first level, Escape in a level opens it over the paused game.

Since then: the key-binding list (`CUIKeyBinding`, `CUIEditKeyBind`; `bind`, `bind_sec`,
`unbind`, `default_controls`, saved with the options in `user.ltx`), the combo boxes' drop-down
lists, the menu's music (`music\menu`, as `CUIMMShniaga` picks it), its videos (`.ogm` with
libtheora: a texture with a video next to it plays, looping, as X-Ray's `CTheoraSurface` does),
a loading screen while a level loads, and saved games: the Load and Save dialogs list and show
them (`FS_file_list_ex`, `CSavedGameWrapper`), loading one starts its level where the player
stood, at its time and weather (`<Project>/Saved/Noolith/Saves/<game>`, Noolith's own format
until the A-Life objects and inventory are saved).

Next: the HUD, PDA and inventory on the same core.

### 10. The player, HUD, inventory and PDA

*Written, not yet built.*

The player as X-Ray's game keeps them, in the library (`NoolithData/Game`): the items of
system.ltx (`CInventoryItem`, weapons' magazines, ammo boxes, food and medicine with their
boosters, outfits' protections, artefacts), the inventory (`CInventory`: slots, belt, ruck,
weight, a new game's supplies from the actor's `specific_character`), the condition
(`CActorCondition`: health, stamina, hunger, radiation, bleeding, worked out over the game's
time) and the quick slots; kept across levels and in saved games.

On the UI core: the HUD (`CUIMainIngameWnd`, `CUIHudStatesWnd`), the inventory
(`CUIActorMenu`'s inventory mode with `CUIDragDropListEx`, `CUICellItem`, `CUIPropertiesBox`,
`CUIItemInfo`, the actor's state) and the PDA (`CUIPdaWnd` with the map: the global map and the
levels' maps from game.ltx and level.ltx, the player's place and heading; the stats and logs
pages).

In Unreal the HUD draws over the level and the game's keys open the dialogs; the character is
slowed by its stamina and load.

Next: the minimap, tasks and news (`task_manager`, the scripts' `news_manager`), weapons in
hand, items in the world to pick up, then talking and trading.

### 11. AI graphs and the hands

*Written, not yet built.*

X-Ray's AI graphs read as they are into the library (`NoolithData/AiGraph.h`): `level.ai`
(versions 8 to 13: the cells with their packed links, covers and ground planes; a position's
vertex and the nearest one; A* over the links), the game graph (Call of Pripyat's inside
`all.spawn`, the others' `game.graph`, Shadow of Chernobyl's header too: the levels, the
vertices with their level nodes and edges, the death points, the embedded cross tables;
Dijkstra) and `level.gct`. The scripts get `game_graph()` with its vertices and `levels()`,
`gg_*`, `level.vertex_position`, `vertex_id`, `valid_vertex_id`, `vertex_count`,
`vertex_in_direction`, `game_object:level_vertex_id()` and `game_vertex_id()`,
`alife():level_name()` and `level_id()`; server objects get their `m_level_vertex_id` and
`m_game_vertex_id` when they register.

The first-person hands and weapon (`player_hud`): the library's `PlayerHud` reads `[actor_hud]`
and the items' hud sections (models, `hands_position/orientation` for 4:3 and 16:9,
`item_position/orientation`, the anchor bones, the `anm_*` motions; Shadow of Chernobyl's
models with the hands inside and fixed motion names) and runs the states (draw, idle standing,
walking or sprinting, reload, holster, the switch between items); `UNoolithPlayerHudComponent`
on the character shows the models under the camera and plays the motions from the converted
`*_hud_animation` sets.

Next: firing (`anm_shots`, the fire point, shells), the weapons' sounds, aiming
(`aim_hud_offset`), the hands' inertia.

### 12. Weapons and damage

*Written, not yet built.*

In the library (`NoolithData/Game/Weapon.h`, `Combat.h`): weapons as
`CWeapon`/`CWeaponMagazined` fire them (rate of fire, single, burst and automatic modes,
misfires by condition, wear per shot, the knife's two strikes, shotguns' buckshot), the
cartridges' `k_*` factors, `CActor::GetWeaponAccuracy` and the crosshair (`hud_cursor`), recoil
(`CWeaponShotEffector`), zoom; bullets as `CBulletManager` flies them (air resistance, gravity,
the materials' shoot factor and density, ricochets, piercing; Shadow of Chernobyl's rules for
its data); hits as X-Ray works them out (`EHitType`, immunities, `CDamageManager`'s bone
scales, the bones' protection and `CCustomOutfit::HitThroughArmor`, wounds and bleeding, the
belt's artefacts, the difficulty's immunities, the two-hits death).

In Unreal: the shots fly as traces against the level, people and monsters have a body and a
health, die with a death motion; the player's hits come back through the game's actor; muzzle
flash, smoke and shells at the hands' fire bone; the weapons' sounds.

Next: grenades and launchers, tracers, wallmarks.

### 13. Items in the world

*Written, not yet built.*

The level's own items from `level.spawn` lie about with physics (`NoolithData/Game/World.h`
keeps them with the player's game: taken ones stay taken, dropped ones stay where they fell,
saved games keep both); the item the player looks at shows on the HUD
(`CActor::PickupModeUpdate_COD`) and the use key picks it up.

### 14. Anomalies

*Written, not yet built.*

In the library (`NoolithData/Game/Anomaly.h`): `CCustomZone` and its kinds (`CMosquitoBald`,
`CMincer`, `CRadioactiveZone`, `CHairsZone`/`CVisualZone`, `CAmebaZone`, `CNoGravityZone`,
`CZoneCampfire`, `CTorridZone` standing still for now) with their sections' settings, the
spawns' shapes and power (`NoolithData/Game/ServerEntities.h`: the start of the server entities
in the library), their states (idle, awaking, blowout, accumulate, switched off by time),
what's in them and what they do to it (hits by distance, pulls, telekinesis, the radiation
dose, gravity off), their particles, sounds and lights (light animations from `lanims.xr`,
`NoolithData/LightAnimations.h`), the artefacts they throw out at a blowout.

In Unreal `UNoolithAnomalySubsystem` gives each zone what's near it each frame and applies what
comes back.

Next: the fireballs' paths (object animations, `.anm`), bolts, detectors, the zones' camera
effects (`.ppe`).

### 15. The A-Life simulation, steps 2 to 4

*Written, not yet built.*

The server entities (`CSE_*`, NoolithScript's `Core/ServerObjects.h`) read as X-Ray reads them,
class by class (`STATE_Read`, `UPDATE_Read`), and exported to the scripts with every function a
script class can override (`cse_alife_*`, `net_packet`, `CALifeSmartTerrainTask`, the brains);
`all.spawn` in the library (`NoolithData/Game/AllSpawn.h`: the spawn graph, a group giving one
of its children, the patrol paths) and the specific characters and communities
(`NoolithData/Game/Characters.h`: `character_desc_*.xml`, `npc_profile.xml`,
`game_relations.ltx`).

The simulator (`Core/ALife.h`) makes a new game as `CALifeUpdateManager::new_game` does (the
objects of `all.spawn` made by their class, the scripts' overrides included, registered, then
each one's `on_register`), gives traders their specific characters, keeps the story objects,
info portions and goodwill (`relation_registry`), answers `alife()` (`create`, `release`,
`object`, `story_object`, `iterate_objects`, `set_switch_*`, `teleport_object`, `kill_entity`,
...) and `patrol`, runs the scheduler (`objects_per_update`: smart terrains, offline squads and
creatures), moves the offline squads and creatures along the game graph to their tasks
(`CALifeOnlineOfflineGroupBrain`, `CALifeMonsterBrain`, `CALifeMonsterDetailPathManager`:
Dijkstra through the vertices their location masks allow, at their going speed) and switches
objects online and offline around the actor (`switch_distance`, `switch_factor`; a squad with
its members, a dead body staying).

Call of Pripyat's scripts run on it: the simulation board fills its start positions, makes its
squads and sends them to their smart terrains, and the smart terrains give them jobs.

In Unreal `UNoolithScriptSubsystem` shows the online people and monsters as their models with
their condition, and their deaths go back to the simulation.

Next: the people's and monsters' binders and AI, saving the simulation and keeping it across
levels.

### 16. AI, step 1

*Written, not yet built.*

The online people and monsters walk: `NoolithData/Game/LevelWalker.h` finds the way on the
level graph (A*), cuts its corners where a straight line stays on linked cells, and walks it
with the ground's height from the cells' planes; the simulator (`Core/ALife.h`) sends each one
to where its smart terrain's job is (the smart terrain's `task` for it, else its squad's), at
its walking or running speed (a stalker's `movement_speeds`, a monster's
`Velocity_*FwdNormal`), spreads a squad out where it comes in, and keeps its server object's
position, level and game vertex up to date.

`CALifeSmartTerrainTask::position` as X-Ray works it out (the level vertex's on the current
level).

In Unreal the models follow with their walk and run motions
(`ANoolithAnimatedModel::PlayMove`).

Next: the level objects and binders with the logic schemes (step 2), sight and memory, combat.

### 17. AI, step 2

*Written, not yet built.*

The people and monsters on the level are level objects with their scripts, as X-Ray makes its
client objects from the server ones: each one coming online gets a `game_object` bound to its
section's `script_binding` (`xr_motivator` for people, `bind_monster`), its binder's `reload`,
`reinit` and `net_spawn`, then its `update` every frame and `net_destroy` as it goes offline;
its death calls its `callback.death`. X-Ray's action planner is in the library
(`NoolithData/ActionPlanner.h`: `CProblemSolver`'s A* over world states, evaluated only as the
search asks, a plan kept while what it was made from holds) and exported to the scripts
(`world_property`, `world_state`, `property_evaluator`, `action_base`, `action_planner`,
`planner_action`, `cast_planner`); a person has its motivation planner (`CStalkerPlanner` with
its death and A-Life planners, `motivation_action_manager`) the scripts' state manager and
logic schemes build on, updated after its binder.

`game_object` answers for people and monsters (`Core/ScriptPeople.cpp`): health and the other
condition values (the player's own for the actor), community, relations and goodwill,
`spawn_ini`, team, money, the NPC sound player's collections, space restrictions, talking and
trading flags, and what the scripts ask of movement, sight, animations and weapons, kept and
taken at once.

Call of Pripyat's people come in with their logic running (walkers, campers, animation points,
the state manager) without errors.

Next: the movement manager walking the paths the schemes ask for (patrol paths, level vertices,
desired positions), the animations and sight they ask for played and turned to in Unreal, then
memory, sight and combat.

### 18. Dialogues, step 1

*Written, not yet built.*

X-Ray's phrase dialogs in the library (`NoolithData/Game/Dialog.h`): the dialog files of
`[dialogs]`, each dialog's phrase graph (from its file or filled by the game's init function),
a phrase's conditions and actions (`CDialogScriptHelper`), the info portions' data
(`CInfoPortion`), and a talk between the actor and a person as `CUITalkWnd` and the two dialog
managers run it (the person's start dialog or `hello_dialog`, the actor's topics, the person
answering by themselves, empty phrases said without asking).

The scripts get `CPhraseDialog`, `CPhrase`, `CPhraseScript` and `game_object`'s talking
functions (`Core/ScriptDialogs.cpp`); receiving an info portion runs its actions, drops the
portions it makes stale and fires the actor's info callback.

Every dialog of the three games builds (191, 251, 502); outside Unreal, Call of Pripyat's
people at Skadovsk talk through their phrases.

Not yet: the talk window and the use key in Unreal, the lines' voice files.

### 19. Tasks and news

*Written, not yet built.*

X-Ray's tasks in the library (`NoolithData/Game/Tasks.h`: `SGameTaskObjective`, `CGameTask`,
`CGameTaskManager`): tasks from `gameplay\game_tasks.xml` or built by the scripts, their
completing and failing conditions (info portions, script functions, a time limit), map
locations, the active task of each type, the update each frame. The scripts get `CGameTask`,
`SGameTaskObjective`, the `task` constants and `game_object`'s task functions
(`Core/ScriptTasks.cpp`); Shadow of Chernobyl's info portions give their tasks.

`give_game_news` in each game's form keeps the news in `NoolithData/Game/News.h`
(`Core/ScriptNews.cpp`).

Not yet: the PDA's task page, the map's markers drawn, the HUD's message list.

### 20. Trigger zones

*Written, not yet built.*

The space restrictors bound to `bind_restrictor` come onto the level with it as level objects,
so their logic schemes run (tasks given, no-weapon zones, the rest as the functions they call
are ported). `game_object:inside` tests their shapes as `CSpaceRestrictor` does
(`NoolithData/Game/Shapes.h`); `center`, `hide_weapon`, `restore_weapon` and `IsImportantSave`
came with them.

Outside Unreal, Call of Pripyat's start logic gives its five helicopter tasks by itself.

### 21. People's inventories and trading terms

*Written, not yet built.*

New people and traders get X-Ray's `spawn_supplies` (their PDA, their character's supplies,
their spawn data's `[spawn]` items) as the simulation's item objects; the scripts reach them
through `game_object` (`Core/ScriptInventory.cpp`: `iterate_inventory`, `object`,
`transfer_item`, `transfer_money`, `drop_item`, `item_in_slot`, `eat` and the rest), each item
getting its level object when a script asks for it. The player's own inventory and the actor's
item objects are kept as one set (`Engine::SyncActorInventory`), with the actor's
`on_item_take` and `on_item_drop` callbacks.

Trading terms in the library (`NoolithData/Game/Trade.h`: which items a trader buys, sells and
shows, at what factors, and `CTrade::GetItemPrice`); `buy_condition`, `sell_condition`,
`show_condition` and `buy_supplies` fill them and stock the traders (`Core/ScriptTrade.cpp`).

Not yet: the trade window and the deal.

### 22. The story's windows

*Written, not yet built.*

The talk window (`NoolithData/Ui/UiTalk.h`, `CUITalkWnd`/`CUITalkDialogWnd`) over the library's
talk, opened by the use key on a person in front of the player and closed with the talk; the
HUD's message list (`NoolithData/Ui/UiMessages.h`) showing the news; the PDA's active task item
and its map's locations (`CMapLocation` spots from `map_spots.xml`).

Checked outside Unreal by drawing Call of Pripyat's windows from the draw list.

Not yet: portraits and voiced lines in the talk, the messages' fade, the spots' blinking
borders, pointers and hints, the task list, the minimap.

### 23. Searching bodies and boxes

*Written, not yet built.*

The actor menu's dead body search mode (`CUIActorMenu`'s mmDeadBodySearch,
`ui::SearchPartner`): their things on the left with their name, community and portrait, the
weight and Take all; a double click or a drag takes or gives a thing. `Engine::StartSearch` on
a dead person or an inventory box moves the simulation's item objects and gives the actor a
dead person's info portions; the use key on a body opens it.

From the playthrough video (`docs/PLAYTHROUGH_VIDEO_NOTES.md`).

### 24. Trading

*Written, not yet built.*

The actor menu's trade mode (`CUIActorMenu`'s mmTrade, `ui::TradePartner`): the trader's stock
and the player's ruck with the table's two lists between, the price and weight of each side,
Buy and Sell, what they won't take in red. `Engine::StartTrade` (the talk window's Trade
button): stock from what they hold and sell, prices as `CTrade::GetItemPrice` with their terms,
attitude and the scripts' discounts, money without end for those who have it, the actor's trade
callback. People with generated names get them.

Not yet: Shadow of Chernobyl's traders checked, the item card's price, the "not enough money"
message seen in Unreal.

### 25. What the playthrough videos showed

*Written, not yet built.*

From `docs/PLAYTHROUGH_VIDEO_NOTES.md`: the tip under the crosshair for people, bodies and
boxes; the scope's picture when aiming; the `.ppe` post-process effectors and night vision
(`NoolithData/Game/PostProcess.h`); the HUD's messages (weapon jammed, the active task on its
key, item used, can't walk); the games' sequences (`NoolithData/Ui/UiSequencer.h`,
`CUISequencer`: intro and ending slides and films, credits, tips; `game.start_tutorial`);
Shadow of Chernobyl's inventory, search and trade layouts in the actor menu, trading terms for
everyone, and the older games' `start_stop_menu` (the door code pad).

### 26. Detectors, grenades and upgrades

*Library only.*

`NoolithData/Game/Detector.h` (the artefact detectors' beep, lamp, arrow and screen; hiding
artefacts), `Grenade.h` (throw force, blast, fragments), `Upgrades.h` (the upgrade tree, the
rules for installing, what the upgrades add).

Nothing in the game uses them yet.

## Notes

- **Where NPCs come from:** Call of Pripyat's `level.spawn` and `all.spawn` have no NPCs: its
  scripts start them (the simulation's start positions, then smart terrains respawning). The
  A-Life simulation runs those scripts; without it (the A-Life setting off, or a game converted
  without its scripts) the Bevy version has no people on the level yet, where the Unreal
  version placed the start positions itself.
- **Doors and lamps:** X-Ray's doors and hanging lamps move by physics (bone joints from the
  model's IK data), not by motions; their spawn data names the bones held still (a door's
  frame, a lamp's hook).

## After the port: what the games still need

Now that all nine stages of the Bevy port are done and `noolith-ffi` is retired, completion
proceeds game by game in order of closeness to a full loop (`docs/PLAYTHROUGH_GAPS.md`):

1. **First vertical slice — *Call of Pripyat*:** implemented across `noolith-data`, `noolith-game`,
   `noolith-script` and `noolith-bevy`, and verified with zero script errors, zero warnings and
   zero missing exports across all five levels (`zaton`, `jupiter`, `jupiter_underground`,
   `pripyat`, `labx8`) in `noolith-script-harness`:
   - persistent A-Life simulation and script state across level changers (`CSE_ALifeLevelChanger`,
     `ChangeLevel` and `jump_to_level`);
   - full saved games (`SavedGame` v2: `STATE_Write`/`UPDATE_Write` on server entities, online
     `object_binder:save`/`load` packets with `keep_saved_data_anyway`, info portions, goodwill,
     tasks, news, map spots, world items, weapon addons, upgrades and scenario autosaves);
   - AI (`docs/ALIFE_SCRIPT_PORT.md`, step 5): movement manager on scheme paths, script
     animations and sight, perception/memory, stalker and monster combat with incoming hits on
     the player, plus scripted doors (`ph_door`, `bind_door_labx8`), wall buttons/codelocks,
     hanging lamps, campfires, anomalies (`enable_anomaly`/`disable_anomaly`, moving
     `CTorridZone` fireballs, `FollowByPath` artefacts) and Pripyat evacuation helicopters
     (`CHelicopter`);
   - camera animations (`.anm`), tutorial/cutscene sequences (`game.start_tutorial`), script
     dialog windows (`start_stop_menu`), weather FX / surge playback (`set_weather_fx`),
     sleeping (`change_game_time`, `g_sleep_time`), artefact detectors (left-hand model, beeps,
     LED flash, ranked artefact reveal), bolts, hand grenades (`grenade_blast`,
     `grenade_fragments`), under-barrel grenade launchers (`wpn_addon_grenade_launcher`,
     launched `VOG-25`/`M209` ballistic missiles, context-menu addon mounting/detaching), bullet
     tracers and surface wallmarks, anomaly camera/wind effects and frame-rate-independent
     secondary hits, navmesh-clamped local NPC obstacle steering, unified `STATE_Read` shape and
     zone decoding across crates, technician repairs and upgrades (`mmUpgrade`), and CoP
     minimap/PDA secondary tasks.
2. ***Clear Sky*:** implemented and verified across all 12 single-player levels (`marsh` through
   `stancia_2`) in `noolith-script-harness` with zero script errors: `smart_cover` and loophole
   exports (`smart_cover.object`, `loophole.enterable`, `set_dest_smart_cover`,
   `set_dest_loophole`, `set_smart_cover_target*`, `target_fire`/`target_fire_no_lookout`/
   `target_default` and torso `set_sight` vectors), `profile_name`, the `CUIFactionWarWnd` /
   `FactionState` faction war PDA tab, and *Clear Sky Enhanced Edition* (`mtb-*` / `platform_ids`)
   compatibility.
3. ***Shadow of Chernobyl*:** implemented and verified across all 18 single-player levels
   (`l01_escape` through `l12_stancia_2`) in `noolith-script-harness` with zero script errors and
   zero missing exports on `l01_escape` and `l12_stancia`: `maingame.xml` + `motion_icon.xml` HUD,
   the 7-tab PDA (`Tasks`, `Map`, `Diary`, `Contacts`, `Ranking`, `Statistics`, `Encyclopedia`),
   `ArticleLibrary` encyclopedia/journal unlocks (`callback.article_info`), 3-arg XML task state
   callbacks and ms-to-seconds `give_task`, `CUIListWnd` / `CUIListItemEx` and 4-arg
   `SetTextColor`, `entity_action` / `move` / `look` scripted stalker and monster control,
   Sidorovich `CAI_Trader` animations and sounds, `CCar` BTR turrets, and `color` / `noise` /
   `duality` / `effector_params` / `effector` post-process classes.
4. ***Anomaly*:** implemented in `noolith-data` and `noolith-script`: cycle-safe binary `marshal`
   (`encode`, `decode`, `clone` with `constants` and raw binary strings), sandboxed `lfs`
   (`attributes`, `dir`, `mkdir`, `rmdir`, `touch`, virtual per-engine `currentdir`/`chdir` and
   writable `$app_data_root$`), DLTX overrides (`![section]`, `!key`) and `ini_file` read/write
   additions (`ini_file(fname, readonly)`, `set_override_names`, `set_readonly`, `save`,
   `save_as`, `section_for_each`, `collect_section`, `remove_section`, typed `w_*` and `r_*`),
   `lua_extensions` (`string.trim*`/`gsplit`, `table.size`/`keys`/`values`/`random`/`spairs`/
   `copy`/`merge`/`invert`, `math.clamp`/`round`/`lerp`/`isnan`), 16-slot inventory support, and
   the extended `lua_help.script` classes and namespaces (`CInventoryItem`, `CWeapon`,
   `CCustomOutfit`, `CHelmet`, `CEatableItem`, `CWeaponAmmo`, `CInventoryOwner`, `CActor`,
   `CActorCondition`, `ScriptLight`, `ScriptGlow`, `ray_pick`, `cast_*`, belt/ruck/slot/ammo/uses
   helpers, `main_hud_shown`, `weather`, `hud_adjust`, `game.*`, `level.*`, and
   `alife_simulator:clone_weapon`/`objects`/`children`).
5. **Physics and world polish:** implemented across `noolith-data`, `noolith-game`, `noolith-script`
   and `noolith-bevy`:
   - `gamemtl.xr` physics on static level collision cells (split per `gamemtl:<id>`) and dynamic
     rigid bodies (`fPHFriction`, `BOUNCEABLE`-gated `fPHBouncing`, `SGameMtlPair` speed-scaled
     impact sounds, particles and surface marks, plus bullet material resolution on dynamic props
     and static panes);
   - breakable joints (`break_force`, `break_torque`, `remove_after_break`, and scripted
     `is_breakable`/`is_breaking`/`block_breaking`/`unblock_breaking`), shattering `O_BRKBL`
     window panes (`CSE_ALifeObjectBreakable`) into timed dynamic shards, and destroyable
     `CPHDestroyable` crates/objects (`OGF_S_USERDATA` `[destroyed]` debris parts, `[immunities]`,
     `[collision_damage]`, and `callback.hit`/`callback.death` item drops via
     `bind_physic_object.script`);
   - custom `shaders/wallmark.wesl` (`WallmarkMaterial`) for both static level wallmarks
     (`effects\wallmark*`, `MATERIAL_MODULATE`) and dynamic `WallmarksEngine` bullet holes,
     modulated blast scorch marks, `[bloody_marks]` splatters and physics collision scuffs with
     GPU lifetime fade-out, grazing-angle/rim softening and depth bias;
   - `level.hom` CPU `1/w` depth-buffer rasterizer (`HomRasterizer`, `160x90` with `8x8` min-depth
     tiles) culling occluded static pieces and animated props while keeping `RaytracingMesh3d`
     intact in Solari's TLAS, and `level.som` (`SomMesh`) + static-wall `GameMaterial`
     `sound_occlusion` muffling on 3D spatial sounds.
