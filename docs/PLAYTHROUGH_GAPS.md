# What a playthrough needs that Noolith doesn't have yet

> "What Noolith has" here is the Unreal version, before Unreal was removed on 19 November 2026
> for Bevy (`docs/BEVY_FRONT_END.md`). The gaps in the games' logic still stand.

Written 13 November 2026.

**Where this comes from.** Not from watching playthrough videos (they couldn't be viewed). It
comes from the three games' own converted scripts and configs, a scan of every engine function
those scripts call against what Noolith's script engine exports, and how the games play from
start to end. Story details are from memory of the games and should be checked against the data
as each part is built.

## How the three games tell their story

All three use the same machinery. Nothing in a story is hard-coded in the engine: it is data
that the engine's small set of story systems plays.

| Piece | What it is | SoC | CS | CoP |
|---|---|---|---|---|
| Info portions | Named flags the player "knows". Everything else tests them | 1762 | 1351 | 844 |
| Dialogues | Phrase graphs with conditions and actions (script functions, info portions) | 209 | 251 | 502 |
| Tasks | Titles, objectives, map markers, rewards, completion conditions | 166 (XML) | 91 XML + 338 ltx | 114 (ltx) |
| Logic schemes | Per-object ltx: what a person, monster, trigger zone or door does, switching on conditions | 197 files | 906 | 972 |
| Camera animations, post-process | Cutscenes and effects the scripts start by name | 92 / 32 | 153 / 47 | 204 / 39 |
| Tutorial sequences | `game_tutorials.xml`: intro films, endings, credits, sleep fades | yes | yes | yes |

The loop is always: the player does something → an info portion is given → dialogues
unlock, a task appears or completes, people's logic switches section, a trigger zone spawns or
teleports something, a cutscene plays. A story beat is a chain of those.

So the story cannot start in any of the games until **dialogues, tasks and the info-portion
callbacks** exist, and it cannot continue until **people act** (walk their paths, play their
animations, see, fight) and **saves keep the simulation and the scripts' state**.

## Shadow of Chernobyl, start to end

1. **Opening.** Intro film. The Marked One wakes in Sidorovich's bunker: a dialogue gives the
   first tasks, the PDA shows them and marks the map. Needs: tutorial sequence, dialogue,
   tasks, PDA task page, map markers.
2. **Cordon.** Wolf in the rookie village, the car park assault alongside rookies, Nimble
   rescued, the flash drive carried back for a reward, first trade. Needs: allied and enemy
   combat, a wounded/prisoner person, items handed over in a dialogue, money, trading.
3. **To Agroprom.** The army checkpoint (bribe or sneak), Fox wounded (give a medkit), Garbage
   skirmishes, Agroprom: Mole, the army raid with a helicopter, the underground with Strelok's
   stash, documents from the base. Needs: wounded/help scheme, helicopters, level changes,
   stashes, underground monsters (bloodsucker, controller).
4. **Bar and the labs.** Barman's tasks, the arena, Dark Valley's bandit base, lab X18 (coded
   doors, poltergeists, pseudogiant, a vision), Yantar: Kruglov's escort, the psi helmet, lab
   X16 (zombies, a timed shutdown, a flashback). Needs: keypad UI, scripted doors, escort,
   timers on the HUD, psi post-process, cutscene cameras.
5. **North.** Army Warehouses (Duty or Freedom), the Barrier, the Brain Scorcher and lab X10
   (psi field, phantoms), Pripyat, the power plant under a countdown with helicopters and
   armour, the Sarcophagus. Needs: psi antenna zones, phantoms, countdown, blowout.
6. **Endings.** The Wish Granter gives one of five false endings by the player's state (money,
   reputation, and so on). With the decoder the hidden door leads to the C-Consciousness
   dialogue, a refusal, the teleport run and the true ending. Needs: ending films chosen by
   conditions, teleports.

Also throughout: stashes revealed by corpses' PDAs, the PDA's contacts, diary and encyclopedia,
the minimap with its contact counter, random side tasks from traders and leaders.

## Clear Sky, start to end

1. **Opening.** An in-engine cutscene (the scientists' escort and the emission). Scar wakes in
   the Clear Sky base: Lebedev, the trader, the barman, then a guide to the first sortie, where
   an emission knocks him out. Needs: camera-animation cutscene, dialogue, tasks, guides
   (travel by dialogue), emissions.
2. **The swamps war.** Clear Sky against the Renegades for the swamps: squads take and hold
   points, the PDA shows the war. Needs: the faction war scripts running (they are scripts, but
   lean on squad movement, combat and PDA pages).
3. **Cordon to Agroprom.** The army's machine gun at the outpost, Sidorovich, the loners' war
   with the army, the bandits' robbery in Garbage (knocked out, inventory taken), Dark Valley
   and Freedom, Agroprom and Duty, the underground flooded on a timer. Needs: stationary
   machine guns, inventory taken and given back by script, timers, animated water.
4. **The chase.** Yantar (the factory defence against zombies), Red Forest (the chase after
   Strelok, the Forester), Army Warehouses, the bridge to Limansk held while it lowers, Limansk
   and the Hospital (linear fighting, a helicopter fight), the power plant: Strelok's psi
   shield shot down through teleports, the closing emission. Needs: wave defence, helicopter
   combat, teleports, a boss health bar, the ending sequence.

Also throughout: weapon and outfit upgrades and repair at technicians, detectors and artefacts
hidden inside anomaly fields, emissions with shelters, joining factions, stash coordinates
bought or found.

## Call of Pripyat, start to end

1. **Opening.** Intro film, then Degtyarev stands on a hill in Zaton with the whole map open.
   Nothing forces a direction: the main task (five crashed helicopters) and everything else are
   found by walking and talking. Needs: tutorial sequence, tasks, dialogue.
2. **Zaton.** Skadovsk: Beard, Owl, Cardan (tools for upgrade tiers), the medic, Nimble's
   special orders. Tasks with choices that people remember (Sultan or Beard, the bloodsucker
   lair, the chimera hunt at night, Noah, the mercenaries' camp). Needs: dialogue choices
   writing info portions, trading, upgrades, sleeping, companions on a task, monsters asleep
   until disturbed.
3. **Jupiter.** Yanov station (Duty and Freedom), the scientists' bunker, the Oasis, the
   anomalous plant, the Jupiter factory's papers, the team recruited for the underpass. Needs:
   escorts, anomaly research tasks, scripted teleport puzzles.
4. **Pripyat.** The underpass (a linear run with the team), the laundromat base, lab X8, the
   Monolith's antenna, the gauss rifle, Strelok, then the evacuation under fire to the
   helicopters. Needs: companions, wave fights, helicopters.
5. **Ending.** Leave or stay for free play. The ending is a slideshow, one slide per person and
   faction, chosen by some twenty info portions set through the game. Needs: tutorial sequence
   with conditions.

Also throughout: emissions (people run for cover, artefacts respawn afterwards), sleeping to
pass time, achievements, personal stash boxes, no-weapon zones in bases, campfire talk and
music, guides between the maps.

## What is missing, in the order a player meets it

"Calls" counts how often the three games' scripts call functions Noolith doesn't export yet for
that system.

### 1. The story's machinery

| System | What it has to do | State |
|---|---|---|
| **Dialogues** | X-Ray's phrase dialogs: XML and script-built graphs, conditions and actions, the person's start dialogue and the actor's topics, the talk window, voiced lines | **Done outside Unreal**: logic, the talk window, the use key on a person (written for Unreal, not built). Still to do: portraits, voiced lines |
| **Tasks** | SoC's `game_tasks.xml` objectives; CS/CoP's `task_manager` with `CGameTask`; `give_task`, states, the task callback; PDA page; map markers and the HUD arrow | **Done outside Unreal**: logic, the PDA's active task and the map's locations. Still to do: the task list, the spots' pointers and hints, the HUD arrow, the minimap |
| **Info-portion callbacks** | Giving one fires the actor's `info_callback`, opens dialogues, gives SoC's tasks and articles | Done, except SoC's tasks and articles (they come with tasks) |
| **News and tips** | `give_game_news`, `give_talk_message`: the HUD's message list with icon and sound, PDA log | **Done outside Unreal**: kept and shown on the HUD's message list. Still to do: the fade, the PDA's log page |
| **Trading and people's inventories** | Traders' buy/sell lists and prices (the scripts' `trade_manager`), `iterate_inventory`, `transfer_item`, `transfer_money`, the trade window, searching bodies | **Inventories done; trading half done**: people's items, the scripts' inventory functions, the player's inventory in step with them, traders' terms, prices and stock. Still to do: the trade window and the deal, searching bodies |
| **Saving the game's state** | The simulation's objects, every binder's `save`/`load`, info portions, tasks, quick save and load | Player only |
| **Level changes** | Level changers with their invitation, the simulation carried across levels | Each level starts a new game |

### 2. People and monsters act

| System | What it has to do | State |
|---|---|---|
| Movement and animation | The movement manager on the schemes' paths; the state manager's animations with their finished callbacks; looking where the scheme asks | Next AI step (already planned) |
| Senses and memory | Sight, hearing, hits remembered; enemies chosen; `see`, `best_enemy`, `enable_memory_object` | Missing |
| Combat | Cover, firing, grenades, danger, panic; wounded and help; looting bodies; smart covers (CoP) | Missing |
| Meeting the player | Greeting, lowering the weapon, the use key starting a talk, trade refusal when hostile | Missing (needs dialogues) |
| Monsters | Each kind's behaviour (dog packs, bloodsucker's invisibility, controller's psi, poltergeist, pseudogiant, snork's leap, burer, chimera, zombies) and script control (`script`, `command`, `action`) | They only walk |
| Helicopters, machine guns, armour | `get_helicopter` and its 20-odd functions, stationary guns, the BTR | Missing (about 200 calls) |

### 3. The world's events

| System | What it has to do | State |
|---|---|---|
| Camera animations | `add_cam_effector`, `add_cam_effector2`, `remove_cam_effector`, `add_complex_effector`: the `.anm` cameras of cutscenes, hits, drunkenness, emissions | Missing (about 70 calls) |
| Post-process | `.ppe` effectors drawn, `set_pp_effector_factor` | Asked for, not drawn (31 calls) |
| Tutorial sequences | `game.start_tutorial`: intro, endings, credits, sleep | Missing (about 40 calls) |
| Emissions | The scripts' surge manager: `set_weather_fx`, effectors, sounds, shelter test, hits; psi storms and fallout in CoP | Missing pieces above, plus weather effects (about 20 calls) |
| Trigger zones | Space restrictors' schemes: teleports, psi antenna, timers, no-weapon zones, cutscene and post-process zones, monster triggers | **Running**: they come onto the level as level objects with their logic (261 on Zaton without script errors); `inside`, `center`, `hide_weapon`, `restore_weapon`. Each scheme works as far as the functions it calls are ported |
| Scripted physics | Doors (locked, coded, sounds), buttons, forces, hit and death callbacks, animated objects (`run_anim_forward`, `stop_anim`), lamps switched (`get_hanging_lamp`) | Physics is there; script control missing (about 280 calls) |
| Moving the player | `set_actor_position`, `set_actor_direction`, `hide_weapon`, input off and on | Partly (input, indicators) |
| Script windows | `start_stop_menu`, `add_dialog_to_render`: the keypad, the sleep window, messages | Missing (about 100 calls) |
| Time | `change_game_time` (sleeping), `get_time_factor` | Missing |

### 4. The player's kit

Detectors and hidden artefacts (CS, CoP), bolts, grenades and launchers, binoculars and scopes,
night vision, upgrades and repair (CS, CoP), boosters (CoP), sleeping (CoP), stash boxes and
the stash manager, the PDA's contacts, diary and encyclopedia (SoC), rankings, the faction war
page (CS), achievements (CoP), the minimap and its contact counter, tracers and wallmarks.

### 5. Each game's own set pieces

- **SoC:** arena, psi phantoms, the labs, the countdown at the plant, the seven endings.
- **CS:** faction war, the robbery, the flood, the bridge, the helicopter fight, Strelok's
  shield, the closing emission.
- **CoP:** achievements, companions, the underpass, the evacuation, the ending slides.

These are almost entirely scripts and configs. Once the systems above exist they run as data;
each one is a test of those systems more than new engine work.

## Each game's new game, run outside Unreal (14 November)

The script engine and the library were run on each game's real data in the script harness (the
engine driven as `UNoolithScriptSubsystem` drives it: start, new game, the actor, 10 to 60 s of
frames), on the first level of each game. The harness only had the games' configs, scripts,
spawns, the first levels' AI maps and the voices; other sounds were taken as present (the first
file of each numbered set), so the sound checks don't stop the scripts.

| | New game | People and monsters online | Talk | Tasks at the start | Script errors |
|---|---|---|---|---|---|
| Shadow of Chernobyl, Cordon | starts | 91 | all 31 people | `storyline_eliminate_gunslinger`, its news | none |
| Clear Sky, the Swamps | starts | 67 | 14 of 22 | none in the first minute | none |
| Call of Pripyat, Skadovsk | starts | 27 | 8 of 16 | the five helicopter tasks | none |

Fixed on the way: `error_log` lost the scripts' own message ("Unknown C++ exception"); Shadow
of Chernobyl's UI read none of its files (its folder is `config`, not `configs`) and its
texture descriptions (a file each in `config/ui`, the older form); `GetTextureInfo`,
`GetTextureName`, `GetTextureRect` for its task and news icons.

Engine functions the first levels still ask for (`noolith.ScriptReport` lists them in Unreal):

- **Shadow of Chernobyl:** the scripts' direct control of a person (`game_object:script`,
  `get_script`, `command`, `entity_action` with `move`, `cond` and the rest), `profile_name`,
  `get_enemy`, `hit()`, `set_default_panic_threshold`.
- **Clear Sky:** smart covers (`set_dest_smart_cover`, `set_dest_loophole`,
  `set_smart_cover_target` and its `_idle`, `_lookout`, `_selector` forms, `idle_min_time`,
  `idle_max_time`, `lookout_min_time`, `lookout_max_time`), `profile_name`.
- **Call of Pripyat:** none on Zaton's start.

### Anomaly

Its new game now makes its objects from `all.spawn` (its `lua_help.script` is read for the
placeholders, and `require` finds modules in the scripts folder), but its scripts stop on what
Anomaly's own engine adds to X-Ray. In the order they stop it:

1. **`marshal`**, the library Anomaly's engine builds in for saving tables (`_g.script`
   requires it at its start; nothing after that line runs without it). Also **`lfs`**
   (LuaFileSystem), required by `lua_ext.script`.
2. **`ini_file`'s additions**: `set_override_names`, `set_readonly`, `section_for_each` (and
   the writing functions `ini_file_ex` uses). `axr_main` and `ui_options` stop at their first
   `ini_file_ex`, and with them every callback (`SendScriptCallback`) and every option.
3. **The string and table additions** of its `lua_extensions`: `string.trim` first (every smart
   terrain's logic), then `table.size`, `table.values`, `string.gsplit` and the rest.
4. Then the exports its `lua_help.script` lists over Call of Pripyat's: 119 more `game_object`
   functions (the `cast_*` family, `change_health` and the other condition changes, ammo and
   belt counts, ...), nine new classes (`CInventoryItem`, `CWeapon`, `CCustomOutfit`,
   `CHelmet`, `CEatableItem`, `CInventoryOwner`, `CActorCondition`, `ScriptLight`,
   `ScriptGlow`), the `weather`, `hud_adjust` and `debug` namespaces, 19 in `game` (HUD
   animations, `world2ui`, ...) and 11 in `level` (`get_target_obj`, `iterate_nearest`, ...),
   and additions to `CCar`, `CArtefact`, `CWeaponAmmo`, the UI classes and `alife_simulator`.

Items 1 to 3 aren't in Anomaly's `lua_help.script`; they come from the run.

## How this goes into Unreal

The rule stays: X-Ray's behaviour in the plain C++ libraries, tested outside Unreal on the real
game data; Unreal only shows the result.

| System | Library (plain C++) | Script engine | Unreal front end |
|---|---|---|---|
| Dialogues | `Game/Dialog`: dialog files, phrase graph, a talk between two speakers | `CPhraseDialog`, `CPhrase`, `CPhraseScript`; talk functions on `game_object`; conditions and actions call the game's functions | Use key on a person starts the talk; the ported talk window is drawn by the existing UI layer; lines' voice files play at the speaker's head |
| Tasks | `Game/Tasks`: tasks, objectives, states, map locations | `CGameTask`, `give_task`, task callback | PDA page and HUD pop-up from the UI port; markers on the PDA map, minimap and the HUD arrow |
| News | A message list with lifetimes | `give_game_news`, `give_talk_message` | Drawn by the HUD port; PDA beep through the sound layer |
| Trading | Trade lists, prices, the deal | Inventories on `game_object`; the scripts' `trade_manager` | Trade window from the UI port |
| Saving | One file: player, simulation, script packets, info portions, tasks | Binders' `save`/`load` through `net_packet` | Menus already exist; F5/F9 bound |
| Level change | The simulation outlives the level | Level changers | The single level loader with the loading screen |
| People | Movement manager, sight, memory, combat choices | The schemes and state manager (already running) | Skeletal mesh and the X-Ray animation player pose them; line traces answer "can it see"; bullets from the library's ballistics |
| Camera animations | `.anm` keys read and sampled | `level.add_cam_effector` and friends | A camera modifier on the player camera manager adds the sampled offset each frame (not Sequencer: scripts start and stop them by name at run time) |
| Post-process | `.ppe` curves sampled (colours, grey, blur, duality, noise) | `level.add_pp_effector`, factor | One post-process material on the camera with those values as parameters |
| Tutorial sequences | `game_tutorials.xml` items: film, sound, text, timing, conditions | `game.start_tutorial` | The existing video player and UI layer |
| Emissions | Nothing new: the scripts drive it | Weather effects, effectors, hits | Sky and weather blending already exist |
| Trigger zones | Shapes and inside tests | The zones' schemes | Nothing: no Unreal volumes are needed |
| Helicopters | `CHelicopter`'s flight and fire | `get_helicopter` | Animated model, rotor sound, bullets and rockets |

## Order of work

1. Dialogues, tasks, news, the trigger zones and people's inventories work outside Unreal, with
   their windows (talk, HUD messages, PDA task and map locations). Next: the trade window and
   the deal, then saving and level changes.
2. Trading and people's inventories; saving the simulation and scripts; level changes.
3. People: movement on scheme paths, animations, sight, memory, combat, meeting the player.
4. Camera animations, post-process, tutorial sequences, script windows; then emissions and the
   trigger zones' schemes.
5. Monsters' behaviours; helicopters and guns.
6. The player's kit (detectors, grenades, upgrades, sleeping, stashes).
7. Each game's set pieces, played through in order as the test.
