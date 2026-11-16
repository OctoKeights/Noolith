# The Rust rewrite

Decided on 14 November 2026: the game core moves from C++ to Rust. Rust owns the game (formats,
configs, game rules, the script engine, the simulation, the UI's windows); Unreal only draws and
plays what the core says and passes the player's input in. The C++ already had that shape (plain
C++ core, Unreal as front end), so this is a port module by module, not a redesign.

## What moves and what stays

| Now (C++) | Lines | Becomes |
|---|---|---|
| `Converter/NoolithData` (formats, game rules, UI) | about 50,700 | `Rust/noolith-data` |
| `Source/NoolithScript/Private/Core` (the script engine's core, luabind) | about 15,300 | `Rust/noolith-script` |
| `Converter/NoolithConverter`, `Converter/ScriptHarness`, `Converter/Tests` | about 5,000 | Rust binaries and `cargo test` |
| `Converter/NoolithData/third_party/stb/stb_vorbis.c` (the Ogg Vorbis decoder, third-party C) | 5,600, about 3,100 of them built | `rustb-vorbis`, a crate in a repository of its own (https://github.com/OctoKeights/rustb-vorbis) |
| `Converter/NoolithData/third_party/bc7enc_rdo` (texture block compression, third-party C++) | 6,300 and its tables | `rustbcx`, a crate in a repository of its own (https://github.com/OctoKeights/rustbcx), with `bc7e`, the encoder the C++ build leaves out |
| libogg (the Ogg container, third-party C; prebuilt in `Source/ThirdParty/Theora`) | 1,500 | `Rust/ogg-rs` (a working name), a crate to move to a repository of its own as the two above did |
| libtheora (the Theora video codec, third-party C; prebuilt in `Source/ThirdParty/Theora`) | 25,700, about 6,000 of them the decoder | `Rust/theora-rs` (a working name): the decoder, a crate to move the same way |
| `Source/Noolith`, `Source/NoolithScript` (Unreal modules) | about 25,000 | Stay C++ (Unreal needs it), reworked onto the core's C interface and thinned |
| `Source/NoolithData` (one-line wrappers) | | Goes: Unreal links the Rust library instead |

## Rules of the port

- **A port, not a rewrite of behaviour.** Each Rust module names the C++ file it comes from, and
  through it the OpenXRay class or function, and keeps its behaviour: the same parsing, the same
  order, the same numbers.
- **Checked against the C++ on the games' own data.** A module is done when (1) its C++ unit
  tests, carried over, pass under `cargo test`, and (2) the parity check finds no difference
  from the C++ on all four games' files. `Rust/parity.sh` runs it: the C++ tool
  (`Converter/Tests/NoolithParityDump.cpp`) and the Rust one (`Rust/noolith-parity`) print what
  each makes of a file in the same plain form, and the outputs are compared byte for byte. Each
  ported module adds its dump to both tools.
- **The C++ stays until it is replaced.** Nothing is deleted while Unreal still builds against
  it. The C++ library is the reference the Rust is compared with, so during the port it gets
  fixes only; new features wait for the Rust or go into both.
- **No third-party crates in the core.** `noolith-data` uses the standard library and Sam's
  own ports only: `rustb-vorbis` (the Ogg Vorbis decoder), `rustbcx` (texture block
  compression), `ogg-rs` (the Ogg container) and `theora-rs` (the Theora video decoder, on
  `ogg-rs`), each a port of the third-party code the C++ uses, with nothing else under it.
  X-Ray's formats and rules need nothing else, and it keeps the core building anywhere.
  The last two are in this workspace (`Rust/ogg-rs`, `Rust/theora-rs`) until they move to
  repositories of their own. Each of the first two comes from its own repository, held to one commit (`rev` in
  `noolith-data/Cargo.toml`): cargo downloads it the first time it builds, and `Cargo.lock`
  holds it there.
- **Game text is bytes.** The games' files are single-byte text, not UTF-8. A game string is a
  `String` whose every char is one of the file's bytes (`noolith_data::text`): nothing is lost,
  ASCII reads as itself, and sorting matches the C++'s byte order.
- The repository's other rules (`CLAUDE.md`) hold: nothing from the games is committed, no
  PowerShell, one logical change per commit.

## Order

Dependency order, with the riskiest piece pulled forward.

| Stage | What | State |
|---|---|---|
| 0 | The workspace, game text, paths, the config reader (`Ini`), the parity check | Done: 6,412 `.ltx` files of the four games load the same in both |
| 1 | Foundations: CRC32, the archive codecs (LZO, LZHUF, the scrambler), archives, the virtual file system, game installs, text encodings, JSON, the chunk reader, console, scheduler, saved games | Done. All 16 archives in the workspace (Shadow of Chernobyl's scrambled ones included; 58,368 entries) list the same in both and every file unpacks to the same bytes, each matching the CRC its archive records. The four installs are recognised the same and mount the same in both: mount order, every resolved file, where it comes from and what reading it gives, and the source fingerprint (51,372 lines of report), as do made-up installs with loose files, links, `mods\`, a broken archive and an empty `fsgame.ltx`. 21,134 text files (the installs' own, unpacked, and the converted ones) go through the encodings and the minimal ltx reader the same, and the JSON files and a set of odd ones read the same. The console gives the same after files of 600 random commands, the scheduler makes the same updates in the same order over 200 made-up levels (objects due at the same moment included), and saved games come back number for number. Not run anywhere yet: the search of the stores' registry entries, which is Windows-only code (type-checked here) |
| 2 | **The script spike:** LuaJIT through its C interface, and luabind's class system as the games' scripts use it (`class "x" (base)`, `super`, properties, C++ classes extended from Lua; the reference is `Source/ThirdParty/luabind`, with X-Ray's rule that a class joins the script's `this` table). Done when one game's scripts load and run `_g.script` and a binder. This is the piece most likely to change the plan, so it comes before the bulk | Done; the plan stands. `noolith-script` runs LuaJIT from Rust with a safe border both ways, loads a script as X-Ray's namespace, has luabind's script classes as a port of luabind's own functions, and engine classes registered from Rust (constructor, methods, virtual methods, static functions, properties, constants, a class built on another) that scripts extend with `class "x" (base)` and `super`; the engine calls an object's member by name and gets the script's override. `vector` is the first real export. `Rust/parity-lua.sh` runs reports of all this through the C++ engine's real luabind and the Rust engine: 73 lines of behaviour, the same line for line, quirks included; `cargo test` holds the Rust to the recorded C++ reports. With only this, 150 of Call of Pripyat's 271 scripts run their top level (its `_g.script` among them), 241 of Clear Sky's 357 and 308 of Shadow of Chernobyl's 434; nearly all the rest wait for an engine class to derive from or an engine function, which is stage 6's work, not a risk |
| 3 | Formats (the converter): textures, OGF meshes, animations, levels, details, AI graphs, spawns, particles, weather, sounds, materials, light animations, videos; then the converter program | Done: every module the converter builds from, and the converter program. Light animations (`lanims.xr`), game materials (`gamemtl.xr`), sound environments (`senvironment.xr`, `level.snd_env`), sounds (their X-Ray parameters and decoding them), a level's spawn objects and static particles (`level.spawn`, `level.ps_static`), and meshes (Noolith's own mesh, tangents, the `.nmesh` and `.glb` writers, how each X-Ray shader blends: 300 made-up meshes come out byte for byte the same from both, and the 358 shader names in the games' `shaders.xr` blend the same), OGF models with their bones' physics, and animations (`.omf`, the `.nanim` writer). The 274 models in the workspace (all rigid skeletons) and 60 made-up ones covering the static and the two-, three- and four-bone skinned vertex formats give the same `.nmesh` bytes and physics from both; the 13 animation files (several thousand motions) give the same `.nanim` bytes. Detail objects (`level.details`: the grass meshes, the slots, and where the game scatters each instance, with X-Ray's own random sequence) are done too: the workspace has no level's file, so the check is on 8 made-up ones, where both place the same 23,526 instances. Shadow of Chernobyl's and Clear Sky's files read the same in both (every key and colours over time; every material, pair and the pair table; every preset and its reverb settings; Clear Sky's 13 level spawns, 13,194 objects with their transforms, strings and state, and its 8 static particle files), the parameters of all 23,622 sounds of the three games are the same, and so is the preset found under 4,000 points of made-up level geometry (the workspace has no `level.snd_env`). Sounds decode too: stb_vorbis, the C decoder the C++ uses, is ported to Rust as its own crate (`Rust/rustb-vorbis`, see below), and all 23,622 sounds come out of both as the same samples. Textures are read (`Texture.cpp`: DDS in every layout, `.thm` parameters, the role a texture's path gives it, the `.ntex` writer): the 296 `.dds` and 10 `.thm` files in the workspace come out the same from both, and so do 9,000 made-up DDS files (every pixel layout, cube maps, volumes, DX10 headers, mip chains cut short, broken headers) and 3,600 made-up `.thm` files. The enhancer (`TextureEnhance.cpp`: the 2x bicubic upscale, the sharpening and contrast, the new mip chain packed in the source's block format, and `.ntex` decoded for the editor) gives the same bytes from both for those 296 textures (289 of them enhanced) and for 6,400 made-up images of every format with its settings varied. The conversion itself (`TextureConversion.cpp`: the parameters from every `textures.ltx` and `.thm`, each texture read, enhanced and written as `.ntex` on several threads, the report, and the `textures.json` index, which a run limited to a pattern merges into the one already there) writes the same files and the same index from both: for the 374 textures of the four installs in the workspace (the levels' lightmaps and terrain masks among them), and for 300 made-up installs of loose files (every role, cube maps and volumes, broken files, `textures.ltx` lines of every shape with names in Windows-1251 and in UTF-8, a second and third run on top of the first, and an index already there that is not JSON, of another version, or good). Levels are read and written too (`Level.cpp`: the vertex and index buffers of `level.geom`, every visual with its shader and textures, static geometry merged into 100 m cells, trees grouped with where each stands, the collision of `level.cform` cut into cells with a section for each game material, the static lights, and `level.json`). The workspace now has five real levels, from Anomaly's archives (the start level, the Brain Lab, the Hospital, Lab X-8 and Pole: 11,599 visuals): both write the same 754 files for them, 290 MB, byte for byte. So do 500 made-up levels with vertex buffers of every layout and element type, visuals of every kind, sliding windows, lights and collision, and faults in each (a visual without its header, ranges outside the buffers, indices outside a visual's vertices, a collision file cut short, visual numbers with a gap or used twice). The files that came with those levels were put through what was already ported, and read the same in both: three real `level.details` (Anomaly's Hospital and Pole, Call of Pripyat's Zaton, where before there were only made-up ones), six more level spawns (16,785 objects), four static particle files, 38 level models and 78 textures. The AI graphs are ported (`AiGraph.cpp`: `level.ai` in its versions 8 to 13 with the vertex at a position and near it, the ground's height and A* over the links; the cross table; the game graph with its levels, edges, death points and Dijkstra; and the graphs of a converted game's folder as the game asks for them). Both searches keep `std::priority_queue`'s order for entries of one cost (`cpp.rs` has the standard library's heap), so they give the same way where several are as short. The ten real level graphs in the workspace (Zaton's 1,851,251 vertices the largest; Shadow of Chernobyl's version 8 among them), the four games' game graphs (Anomaly's 5,345 vertices over 34 levels the largest) and the 18 `level.gct` of Shadow of Chernobyl read the same in both and answer the same to made-up questions: 300 positions and 60 ways in each level graph, 200 pairs of vertices in each game graph with ways through all vertices and through some. So do 300 made-up sets of graphs of every version, whole and damaged. The weather is ported (`Weather.cpp`: the hours of a weather in Call of Pripyat's files and in the older games' sections, the blend between two hours with the sun's own or worked-out direction, changing over from one weather to the next, the dynamic weather's chances, the ambient sound sets and the game clock). The four games' config folders give the same from both: 65 weathers, 1,224 hours, and 4,944 blends through a day and a half of each, bit for bit; and so do 300 made-up config folders of both styles (lines missing, without a value, with too few numbers or too many) with 60,000 positions of the sun. The action planner is ported (`ActionPlanner.cpp`: world states, the evaluators asked only when the search needs them, A* over the actions, the plan kept while what it was made from still holds, and the first action started, run and stopped). Where the C++ has classes to derive from, the Rust has traits, and a script's error comes out as an `Err` where the C++ throws. 1,000 made-up planners (properties that change their mind or fail, actions with odd costs, problems too large to search through) give the same plans, run the same actions and ask the same questions in the same order through 28,650 steps. The particles are ported (`Particles.cpp`: `particles.xr`'s effects and groups, the Particle System API's actions and domains, the noise, each particle's own random sequence, and the simulation in 33 ms steps with groups starting child effects as particles are born, live and die). An effect or a group keeps its definitions shared instead of pointing into the library, and a running effect tells a `ParticleEvents` of its particles where the C++ has callbacks. Call of Pripyat's and Shadow of Chernobyl's libraries (1,996 effects and 602 groups) read the same, and every one of them played for 36 frames of uneven length (moved, stopped, some started again, over a floor to collide with) has the same particles in both in every frame: 1.7 million particle-frames, each with its sprite. So do 1,000 made-up libraries with actions and domains of every kind, groups with children, and faults (compared with every not-a-number as one: which of them an operation gives is the processor's business). The records the graphics card simulates particles from are ported too (`ParticlesGpu.cpp`: the tables of definitions and actions, the emitters, items and pools of a player and the ranges they are given, commands, and the piece of level an effect collides with): the same tables and the same writes for a player of every group and effect of the two real libraries (2,598 players) and of 500 made-up ones. Not ported yet: the test program that runs the shader's code on the processor against this (`Converter/Tests/NoolithParticlesGpuTests.cpp`), which comes with the other test programs. Videos are ported (`Video.cpp`: an `.ogm` file's Theora stream decoded frame by frame by the time played, looping or held at its end, into a BGRA picture the size X-Ray gives the surface, with a second video as its alpha), on the ports of libogg and libtheora (see below). The six game videos in the workspace (Anomaly's five menu videos, 1920 by 1080 the largest, and Clear Sky's intro) and the twelve test videos of `theora-rs` give the same picture from both at every step of a play through, at times out of order, held at the end and with an alpha (2,361 pictures), and so do six damaged copies of each (bits flipped, cut short, a stretch zeroed or taken out), which both refuse or play alike. The conversion of an install is ported (`Conversion.cpp`: the steps for textures, models, animations, physics, levels, text and the files copied as they are, each on several threads with a file that cannot be converted counted and named; the indexes `models.json`, `animations.json` and `physics.json`, which a run limited to some files merges into the ones already there; and `manifest.json` with each step's converter version and the fingerprint of the install it was made from, which is how converted data is found to be missing, out of date or current). 300 made-up installs (textures, static models and skeletons with their physics, motions, a level, text in Windows-1251 and UTF-8 with XML declarations of every kind, files to copy, and faults in each) come out the same from both through nine runs each: everything, some steps for some files on top, a level by its name, into an empty folder, onto a manifest already there (not one, another format, the old layout, the new one whole or mixed or with odd numbers, empty), and after the install changes. Every file written, the three indexes and the manifest are the same each time, and so is what the data is taken for. The four installs in the workspace convert the same too, but for their textures and levels, which have their own checks above: 10,581 text files re-encoded or copied, 24,408 files copied, 312 models with their physics and 13 animation files. The converter program is ported too (`Converter/NoolithConverter/main.cpp`, as the crate `noolith-converter`, whose program has the C++ one's name, `NoolithConverter`): every command, with the same words to both outputs and the same exit code. `parity.sh` gives both programs the same command lines and compares what they print, how they end and every file they write: 13 wrong command lines, and 13 commands on each of the four installs (identify, archives, list, levels, verify, index, extract, textures and convert) |
| 4 | Game rules: items, characters, the actor, weapons, combat, anomalies, trade, tasks, dialogs, post-process, detectors, grenades, upgrades, the A-Life simulation | Every module of `Converter/NoolithData/src/Game` is ported; the A-Life simulation is in the script engine's `Core` and comes with stage 6. Items (`Game/Items.cpp`: what a section of `system.ltx` is as an inventory item), trade (`Game/Trade.cpp`: a trader's buying, selling and showing lists and an item's price by wear, attitude and discount), upgrades (`Game/Upgrades.cpp`: an item's tree of upgrades, what can be installed on what it has under Call of Pripyat's and Clear Sky's rules, and what the installed ones add to its settings) and detectors (`Game/Detector.cpp`: a detector's settings, and its beeps, lamp, arrow and screen among the artefacts around it) are ported, with their C++ unit tests carried over. The four games' configs give the same from both: 3,058 items; 68 trade lists with every item of every section priced; 1,884 upgrade installs tried in Call of Pripyat's configs and five times as many in Anomaly's; every detector carried for 40 frames. So do 300 made-up configs for each (values of every shape, not-a-number and infinity among them, lists that lead nowhere or in circles). A class that holds on to the game's config holds an `Rc<Ini>` where the C++ keeps a pointer, and the scripts' functors are boxed closures. Hits are ported (`Game/Combat.cpp`: the hit types, immunities, the bones' hit and wound scales, bone armour and outfits under each game's formula, wounds, what a hit does to a condition, and the condition of anything alive through hits and time), with its part of the C++ tests. Every immunity, damage and armour section of the four games reads the same, and the 5,365 entities in them come through 24 made-up hits and stretches of time each with the same health, wounds and worn armour, bit for bit; so do 300 made-up configs. The game's random numbers are `std::mt19937` through the standard library's distributions, which the C++ standard leaves each library to draw its own way: the Rust draws as GCC's library does, so that the two can be compared here (see "Things known to need care"). Post-process effectors are ported (`Game/PostProcess.cpp`: LightWave envelopes with every key shape and every behaviour outside the keys, a `.ppe` file's eleven curves, and the effectors playing summed into what the renderer applies), with the C++ test. Call of Pripyat's and Clear Sky's 86 `.ppe` files give the same from both (their curves at 23 times, and 40 frames of effectors added, stopped and given factors), and so do 500 made-up envelopes and files. Server entities are ported (`Game/ServerEntities.cpp`: a spawn packet's state as an A-Life object, its shapes, and a zone of each of the four server classes, for every packet version). The 91,597 objects of the four games' spawn files read the same in both, each tried as all four classes, and so do 3,000 made-up states written for the packet versions on each side of every change of the format. Walking on a level is ported (`Game/LevelWalker.cpp`: the way to a point over the level graph, its corners cut where a straight line stays on linked cells, walked at a speed on the ground's height), with its part of the C++ tests: 100 walks over the ten real level graphs in the workspace and 5,000 over made-up grids of cells take the same steps in both. The two modules that are a header alone are ported with their C++ tests: a space restrictor's shapes and its inside test (`Game/Shapes.h`; 1,000 made-up restrictors and 384,000 points, a tenth of them inside) and the actor's news (`Game/News.h`; 1,000 made-up runs of 40 steps). Anomalies are ported (`Game/Anomaly.cpp`: a zone's settings from its section; its states from idle through awaking, blowout and accumulation; what enters, stays and leaves; and what each kind does: a mine's hits at its blowout, a gravitational one's pulls, lifts and throws, a radiation field's dose, burning fuzz lashing out, an ameba's slowing, no gravity, campfires lit and put out, with the wind, the flash, the idle light, the camera's effector and the artefacts thrown out), with the C++ test. The 325 zone sections of the four games' configs read the same in both, and each zone, set up from a made-up spawn, does the same through 90 frames of made-up objects moving in and out of it, bit for bit; so do the 1,861 zones of 500 made-up configs. Weapons are ported (`Game/Weapon.cpp`: a weapon's and a cartridge's settings, the world's ballistics, the actor's accuracy, the weapon in hand with its trigger, fire modes, rate of fire, queues, misfires, wear, spread and the camera's recoil, the knife, and a bullet's flight, ricochets and way through materials), with the part of the C++ tests that needs no actor. The 1,210 sections with a rate of fire and the 388 cartridges of the four games read the same in both, and each weapon fires the same shots through 50 frames, bit for bit, with some of its bullets flown and stopped by made-up surfaces; so do 300 made-up configs. An item the inventory hands out is an `Rc<RefCell<Item>>` (`ItemRef`) where the C++ gives a pointer that the weapon in hand keeps and changes, and what the C++ reads once for each config (`WeaponParams::Get`, the cartridges) is kept for each thread with the config it was read from. The actor and the world's items are ported (`Game/Actor.cpp`: the inventory with its slots, belt and ruck, the actor's condition over the game's time with food, medicine and boosters, hits through the belt's artefacts, the outfit and the helmet, the two-hits death, reloading, the quick slots, a new game's character and supplies, and the saved game's part; `Game/World.cpp`: the items lying on each level, taken and dropped, the one to pick up, saved), with their C++ tests and the rest of the weapons' test but the hands. The four games' actors start a new game the same in both (Call of Pripyat's with its 27 items) and come through 150 made-up doings the same, as do 500 made-up games and characters and 300 made-up worlds. The inventory's catalogue is an `Rc<ItemCatalogue>`, what happens to an item is told to a boxed closure, and boxes holding the same rounds give them in the order taken (the C++ leaves that to `std::sort`, so the parity runs keep to few boxes of a kind). Grenades are ported (`Game/Grenade.cpp`: a grenade's settings, the throw wound up in the hand, its first velocity, the blast's falloff and lift, the fragments as bullets), with the C++ test: the 34 grenades of the four games and those of 500 made-up configs give the same from both. The player's hands are ported (`Game/PlayerHud.cpp`: an item's hud section with its model, measures and motions, and the hands drawing, idling with the walk, reloading, shooting and holstering, on their own and following the actor), with the C++ test and the hands' part of the weapons' one: the hud sections of the four games read the same in both and the hands go through 350 made-up doings the same, as do 500 made-up configs. A described hud section is an `Rc<HudItemDesc>` where the C++ keeps a pointer into its map. Characters are ported (`Game/Characters.cpp`: the specific characters and profiles of `gameplay\`, the choice of a character for a profile, the communities and their relations), with the C++ test: the 3,300 characters of the four games read the same in both and every profile's choice falls on the same one, as in 500 made-up sets of files. Info portions, dialogs and the talk are ported (`Game/Dialog.cpp`: what an info portion brings, a dialog's phrases from its file or its init function, a dialog between two speakers with its conditions, actions and goodwill, and a talk between the actor and a person), with the C++ test. The 4,929 info portions and 1,959 dialogs of the four games read the same in both (13,195 phrases), 320 made-up talks over them go the same way call for call, and so do 500 made-up sets of files. A dialog's data is an `Rc<RefCell<DialogData>>`, the host is a trait, and the talk is handed the library and the host at each call where the C++ keeps references to them: a host that ends the talk or adds a message from inside one of its own functions leaves a signal the talk takes up as soon as the function is back (`Talk::signals`). Tasks are ported (`Game/Tasks.cpp`: a task from `gameplay\game_tasks.xml` or built by the scripts, its objectives, the info portions and functions that complete or fail them and what that gives and calls, the time limit, the map locations, and the actor's tasks with the active one of each type), with the C++ test. Shadow of Chernobyl's 164 task definitions and Clear Sky's 91 read the same in both and go through some 800 made-up steps the same, call for call, as do 500 made-up task files. A task is an `Rc<RefCell<GameTask>>` with its own objective as `root` where the C++ task is an objective by inheritance, an objective is reached through its task and its place in it, and the manager is handed the host at each call. Before these, the one piece stage 3's files lead to: `all.spawn` (the spawn graph and its packets, the roots, a new game's pick of each group, the patrol paths). The four games' spawn files, and Clear Sky's four benchmark ones, read the same in both (314,000 lines of report: 45,325 spawn packets field by field) |
| 5 | The UI: X-Ray's window tree, its XML, the HUD, the menus, the actor menu, the PDA, the talk and the sequences | Begun with the piece four of stage 4's modules need: the XML reader (`Ui/UiXml.cpp`: the parser, `a:b:c` paths with an index, attributes with defaults, a local root, `#include` lines and the widescreen `_16.xml` file), with its part of the C++ tests. The 2,670 XML files of the four games' configs give the same tree and the same answers from both, loaded narrow and widescreen with what they include, and so do 1,000 made-up texts (attributes of every form, entities, CDATA, tags left open). The reader's local root is kept as the way down from the root, in a cell, where the C++ keeps a pointer. The core's shared parts are ported (`Ui/UiCore.cpp`: the file system under a game's converted data, the texture descriptions in both games' forms, the fonts of `fonts.ltx` with their character tables of every form, the string table with the keys of actions put into its texts, the colour names, and the context's scissors and draw list), with the C++ tests' part. The four games' UI resources give the same from both at three screen sizes (every texture description, every string, every colour), and so do 500 made-up sets of files. The fonts' character tables are checked on the made-up ones alone: the workspace has no converted textures. The file system's two functions are shared closures (`Rc`), a font is an `Rc<Font>`, and what the C++ context has for the windows (the options manager, the console, the way the windows reach the current context) came with them. The keys and their bindings are ported (`Ui/UiInput.cpp`: the DirectInput key codes by their names, the actions in X-Ray's order by their bind and script names, and the bindings from `default_controls.ltx` and the console's `bind` lines), with the C++ test's part: the four games' default bindings come out the same in both and take 120 made-up console lines the same way, as do 500 made-up files. The window tree is ported (`Ui/UiWindow.cpp`: the window with its children, places, mouse and keyboard routing, captures and messages, the callbacks by control and message, the options' groups, a static's texture and text with colours, lines and word wrap, the button, the three-state button and the check button). A made-up tree of them goes through 150 made-up doings the same in both, 500 times: every message, each frame's quads and each window's state. Windows are shared (`Rc<dyn Window>`) and changed through `&self`, their state in cells, so that a child can call back into the parent that is calling it as the C++ does; the virtual methods are one trait's, with the base class's code as their bodies and each class's code in functions named for it (`button_on_mouse_action`), and a type says which function each method it overrides goes to (`window_type!`). The context the windows use is an `Rc<RefCell<Context>>` that is the thread's current one, borrowed for a statement at a time (`with_ui`). Where the C++ deletes a window, `window_destroy` does what its destructor does. The controls and their making from XML are ported together, each needing the other (`Ui/UiControls.cpp`: scroll bar and scroll view, frame window and line, progress bar, tabs, list box with its items, edit box, combo box and track bar, the last three with their console options; `Ui/UiXmlInit.cpp`: a control's place, texture, text, colours and settings from its node). The four games' layouts give the same from both: each of the 26,904 nodes under their 571 files' roots, and under those nodes, made into each of fifteen kinds of control, with the tree it came to and what it draws. One of each control from a made-up layout goes through 220 made-up doings the same, 600 times. Every window has every class's methods, so where two C++ classes have a method of one name the Rust names say whose it is (`set_scroll_range`, `set_progress_range`). Two things the C++ left open showed: a scroll view kept a removed window as its selected one after deleting it (fixed in the C++: `ScrollView::RemoveWindow` forgets it), and a list box takes whatever is in it for an item, so a list laid out with `<text>` children writes outside them when one is selected (no game's layout has such a list; the Rust passes over what isn't an item, and the parity run selects nothing there). Dialogs are ported (`Ui/UiDialog.cpp`: the dialog and the holder whose top dialog takes the input, the message box from its template with its buttons, keys and edit boxes, the message box as a dialog, and the scripts' dialog with its named callbacks and hooks), with the message box's part of the C++ test. Every template of the four games' `message_box.xml` comes out the same as a dialog and answers Enter and Escape the same, and two holders with four dialogs go through 160 made-up doings the same, 600 times. A holder is an `Rc<DialogHolder>` that keeps the dialogs open on it, a dialog knows its holder weakly, and what a class's destructor does before the window's is the window's `on_destroy` (a dialog leaves its holder). The Controls tab's list of keys is ported (`Ui/UiKeyBinding.cpp`: every action of `ui_keybinding.xml` in its group with its two keys, a key clicked and another pressed to rebind it, taken from the action that had it, and the bindings written when the options are saved): the four games' lists come out the same and take 150 made-up doings the same, as do 500 made-up sets of files. The bindings the list edits are the engine's, shared as an `Rc<RefCell<KeyBindings>>`. The inventory's drag and drop lists and UIHelper's makers are ported (`Ui/UiDragDrop.cpp`, `Ui/UiHelper.cpp`: cell items of their grid size placed in the first free room or where dropped, similar ones grouped under a count, a list growing and scrolling, an item dragged from one list to another): every list of the four games' layouts takes 80 made-up doings the same, as do 500 made-up layouts. A cell item's own virtual methods (`equal_to`, `update_item_text`, `condition_value`, `draw_icon`) are in the `Window` trait; what an item stands for is an `Rc<dyn Any>`. The HUD's message list is ported (`Ui/UiMessages.cpp`: each news as an item with its icon, time, caption and text, shown for its time): the four games' lists take 120 made-up news and waits the same, as do 500 made-up sets of files. The HUD is ported (`Ui/UiHud.cpp`: the health and stamina bars, the weapon's rounds and fire mode, the warning circles, the boosters, the quick slots, the pick-up icon, the use tip and the crosshair): the four games' HUDs over their actors come out the same through 150 made-up doings, as do 500 made-up layouts and games. The actor a window shows is the game's, shared as an `ActorRef` (`Rc<RefCell<Actor>>`). |
| 6 | The script engine in full: every export of `Source/NoolithScript/Private/Core`, and the harness. Done when all three games start a new game with no script errors and the harness prints what the C++ one does | |
| 7 | The C interface (`noolith-ffi`: input in, a frame's state and events out, the host's queries) and the Unreal modules moved onto it; then the C++ core is removed | |

## Things known to need care

- **X-Ray's object graphs.** Its windows, server objects and game objects point at each other
  freely (parents, message targets, owners). In Rust these become indices into an owning store,
  not references; stage 5 and the simulation in stage 4 are where this matters most.
- **Lua errors and Rust.** LuaJIT raises errors by unwinding the stack. A Rust function called
  from Lua must not have values with destructors alive when it raises one. The script crate's
  binding layer has to make that impossible to get wrong, not leave it to each export.
- **luabind.** The scripts rely on its class system; nothing ready-made in Rust reproduces it,
  so it is written here (stage 2, done). Two things learned from comparing with the real one:
  an engine class's ordinary methods can't be reached as `Class.method` (only virtual ones,
  constructors and static functions can), and X-Ray's build doesn't refuse a call with the wrong
  arguments: it does nothing and returns nothing, or, for a method with one form, calls it
  anyway (which could crash or hang the game). The Rust exports do nothing in those cases.
- **Numbers the C++ wrote to disk.** The source fingerprint kept with converted data holds each
  file's time as the C++ standard library counted it (Windows' own count under MSVC), so the
  Rust prints the same count; otherwise every player's data would look out of date once. The
  same goes for anything else a stage reads back from files the C++ converter wrote.
- **Oddities kept.** A port keeps what the C++ does even where it looks wrong, and the oddity is
  written down here to be fixed in both or after the C++ is gone. So far: a loose file in
  `gamedata\` that is a link is named by where the link leads, not by where it is; text sent
  to Windows-1251 turns a broken or four-byte UTF-8 character into byte 0x98, not '?'.
- **Dead C++.** `Converter/NoolithData/src/AllSpawn.cpp` and its header are not built any more
  (`Game/AllSpawn` replaced them; `Source/NoolithData/Private/NoolithData_AllSpawn.cpp` says
  so). They are not ported. Before porting a file, check that CMake still builds it.
- **Where C++ left it open.** A few results in the C++ depend on the compiler or are undefined:
  a whole number too large for the console (the Windows build stops at the largest 32-bit
  number, the Linux build wrapped it), a game time outside 64 bits in a saved game. A whole
  number in a config that fits no 32 bits is the same kind of thing (`std::atoi`,
  `std::strtoul`: Windows stops at the largest, Linux wraps), and the games have one: Clear
  Sky's minefield gathers itself for `accamulate_time 10000000000`, which is forever either way.
  The parity check prints a time above a thousand million ms as "huge" for that reason, and its
  made-up anomaly configs leave such numbers out. `std::clamp` with its range the wrong way
  round is another (GCC's library gives the upper end whatever the value; another library need
  not): the games' upgrade sections read as weapons have a spread below zero, which leads there,
  so `text::clamp_f32` does what GCC's does and the parity check can compare it. The Rust does
  what the Windows build does where that is defined, and stops at the nearest number where it is
  not.
- **What the converter prints.** The C++ program writes bytes: a game file's name as the game
  has it (Windows-1251 or UTF-8) and a name from the disk as UTF-8. The Rust one does the same
  by keeping the two kinds of text apart. An error's message can be either, and is taken for a
  game's own text unless it has a character no game string has; a message naming a folder with
  an accented Latin letter in it would come out in Windows-1252, not UTF-8. And the message
  for an output folder that cannot be made is the system's, in the Rust's own words (the C++
  standard library's differ from one compiler to the next).
- **The game's random numbers.** `Game/Combat.cpp` draws them from `std::mt19937` (the same
  numbers everywhere) through `std::uniform_real_distribution` and
  `std::uniform_int_distribution`, which each C++ library implements its own way: the Windows
  build's numbers differ from the Linux build's for the same seed. `cpp.rs` has the generator
  and GCC's two ways of drawing (`Mt19937::uniform_f32`, `uniform_below`), so the Rust gives
  what the C++ built here gives and the parity check can compare wounds and everything else
  that is drawn. Nothing is stored that depends on them.
- **Where Rust can't follow.** A Rust string is always real Unicode. The C++ passed on bytes
  that only looked like UTF-8, and wrote half of a `\u` pair from JSON as bytes; the Rust puts
  U+FFFD there. No game file or converter output has either.
- **The front end's answers.** The core asks the host things mid-frame (ray casts, sound
  lengths, film lengths). A one-way snapshot each frame is not enough; the C interface keeps a
  table of host functions, as the C++ `Host` does.
- **Third-party C in the converter.** The C++ leans on third-party C compiled into the library,
  and `noolith-data` takes no third-party crates (this workspace can't download any either), so
  each needs a decision when its module is ported: compile the same C file into the Rust
  library, take a crate after all, or port it.
- **stb_vorbis, ported.** The C++ decodes Ogg Vorbis with stb_vorbis. It is ported to Rust
  whole (the API for a file in memory, which Noolith uses, and the ones for a file on disk and
  for a file that arrives in pieces, which it doesn't), as a crate with nothing under it and
  no `unsafe`, `rustb-vorbis`. It was written here and moved to a repository of its own
  (https://github.com/OctoKeights/rustb-vorbis, public, and on crates.io), which `noolith-data` depends on at
  one commit; this repository no longer holds a copy. It keeps stb_vorbis's float operations
  in order, so the samples are the same to the bit, and it is checked against the C library itself,
  not only through `parity.sh`: its `compare/compare.sh` runs every function of both over a
  folder of sounds (see its README for what has been compared). Since its version 0.1.2 it
  also decodes in less time than the C library does (its README has the measurements). After
  moving `rev` on to a newer commit of it, run `parity.sh`'s `sounds`. A commit that `rev`
  names has to stay in that repository: squashing or rewriting its history there leaves `rev`
  pointing at nothing. Two things found on the way:
  - stb_vorbis's tables depend on how it is built. It uses `<math.h>`'s `M_PI`, a double, and
    where there is none (Microsoft's compiler, which builds the game) a float of its own; and
    built as C++ with the float, some cosines and sines are the float functions. The samples
    differ in their last bits (a 16-bit sample by one, now and then), so the C++ converter gave
    slightly different sounds built on Linux than on Windows. `Sound.cpp` now sets stb_vorbis's
    own float everywhere, which is what the Windows build always had, and the Rust decodes the
    same way (`Pi::FloatCpp`). The float cosine and sine are the system's, so the last bits can
    still differ between systems; on one system the C++ and the Rust agree.
  - The C++ takes any first comment of 24 bytes or more whose first four bytes are a number of
    3 or more for X-Ray's sound parameters (`ReadOggParams`), so a sound with an ordinary text
    comment (one a mod made with another encoder) gets nonsense distances. Kept, as the port
    keeps what the C++ does; to be fixed in both.
- **bc7enc_rdo, ported.** The texture enhancer unpacks BC1 to BC5 and BC7 and packs them again
  with Richard Geldreich's bc7enc_rdo (C++, MIT or public domain). Its three parts are ported
  to Rust as a crate with nothing under it and no `unsafe`, `rustbcx`: `bc7decomp` (BC7
  to pixels), `rgbcx` (BC1 to BC5 both ways, every level and flag) and `bc7enc` (pixels to BC7).
  The tables the C++ fills at start-up in globals are values here (`Rgbcx::new`,
  `Bc7Enc::new`). It keeps the C++'s float operations in order and turns floats into ints as
  the x86 instruction does, so a block comes out as the same bytes: its `compare/compare.sh`
  builds a small C++ program against the library and compares the two on made-up blocks
  (millions of each kind, the settings varied; the C++ built without contraction of a
  multiply and an add, which Rust never does). It was written in this workspace (as
  `Rust/bc7enc-rdo`, its working name) and then moved to a repository of its own, as
  `rustb-vorbis` did: https://github.com/OctoKeights/rustbcx.
- **bc7e, ported too, into the same crate.** bc7enc_rdo's own encoder uses two of BC7's eight
  modes for opaque blocks and three for blocks with alpha. The encoder that uses all eight is
  the `bc7e.ispc` that comes with it (Binomial, Apache 2.0), written in ISPC, which packs
  several blocks at once in the lanes of a vector register and is usually compiled with
  fast-math, so that its output is not one fixed answer. Built for SSE2 without fast-math it
  is: the same bytes on every instruction set, vector width and optimisation level, whatever
  blocks are packed beside a block (tested with ISPC 1.32.0 before porting).
  `rustbcx`'s `bc7e` is a port of it to plain Rust, one block at a time, checked byte for
  byte against that build by the crate's `compare/compare.sh` (that part needs the ISPC
  compiler; `cargo test` does not: it compares with results the reference printed). It was a
  crate of its own at first, for its licence; the two are now one code base, and the whole
  crate is under Apache 2.0, with both originals credited in its `NOTICE` and bc7enc_rdo's
  own notice kept beside it. They share what the originals share (the partition tables, the
  pixel type, the decoder the tests unpack with) and one comparison script; the two encoders
  stay two files, since each has to give its own original's bytes. Nothing in Noolith uses
  `bc7e` yet: the texture enhancer keeps bc7enc_rdo's encoder, as the C++ converter has no
  ISPC to build the other with, and the two converters have to agree. Its upstream source is
  not in this repository.
- **libogg and libtheora, ported.** The C++ plays the games' videos (`.ogm`: Ogg with a Theora
  stream) with two C libraries of the Xiph.Org Foundation, of which Noolith has only prebuilt
  binaries for Windows (`Source/ThirdParty/Theora`, from OpenXRay); elsewhere the C++ links the
  system's, or plays no video. Both are ported, each to a crate with no `unsafe`: `ogg-rs` is
  libogg 1.3.5 whole (bytes into pages, pages into packets and back, and the bit packers);
  `theora-rs` is the decoder of libtheora 1.1.1 (the headers, the frames, and its
  post-processing filters, which Noolith does not turn on), on `ogg-rs` for the packet. Not
  ported: libtheora's encoder (about 10,000 lines; nothing in Noolith encodes video), its old
  `theora_` API, and the telemetry that draws on the picture. Each crate has a
  `compare/compare.sh` that builds a small C program against the C library's sources and
  compares what the two print: for `ogg-rs` on made-up packets and damaged files, for
  `theora-rs` a hash of every plane of every picture of a video, at each post-processing level
  and with the video's packets damaged. Twenty-six videos give the same from both (test
  patterns in every pixel format made with ffmpeg, five made up bit by bit for what no encoder
  at hand writes, and six of the games'), whole and with their packets damaged in a hundred
  ways each (thirty for five of the games'): 4,708 runs; see `Rust/theora-rs/README.md`. `cargo test` checks both crates against what the C libraries
  printed, without them. The names are working names, and the crates are to move to
  repositories of their own as the other two did.
- **A build without videos.** The C++ has a build without libtheora, in which `TheoraVideo`
  opens nothing ("this build has no Theora decoder"). The Rust always has its decoder, so it
  has no such build, and `supported` is always true.
- **A role the Rust can't hold.** `DecodeNtex` hands on an `.ntex` file's role as the number in
  the file, whatever it is. The Rust has the roles as an enum, so a file with a number that is
  no role is refused there ("unknown texture role"). The converter writes no such file.
- **A DDS layout the C++ got wrong.** An 8-bit luminance image (L8) is kept one byte a pixel,
  but `ReadDds` sent it through the expansion to four bytes a pixel, past the end of its buffer:
  the converter stopped on such a file, or wrote on. Fixed in the C++ when the reader was
  ported (L8 is copied as it is), since Rust can't do what it did; no texture in the workspace
  has that layout.
- **Numbers a level file should never hold.** `Level.cpp` turns a float into a cell number
  with a cast, and a colour into a byte with `lround`; for a float that fits neither (not a
  number, or beyond the type) C++ leaves the result open. The Rust gives what the C++ build
  gives on x86: the lowest `int` for the cell, 0 for the byte. No level in the workspace has
  such a value.
- **A level graph with a box turned inside out.** `LevelGraph::Read` took the number of rows
  and columns from the bounding box and divided by them later; a file whose box gave none
  stopped the program. Both now refuse such a file ("bad bounding box"); the fix is in the C++
  too.
- **Two particle effects of one name.** `ParticleLibrary::Load` sorts by name with `std::sort`,
  which does not say which of two equal names comes first; the Rust keeps them in the file's
  order, so the first is the one found. Neither Call of Pripyat's nor Shadow of Chernobyl's
  `particles.xr` has a name twice.
- **LuaJIT and Theora on Windows.** Unreal's build compiles LuaJIT's C sources today. The Rust
  script crate will need that library built outside Unreal (CMake, or a build script).
- **Building for Unreal.** The core becomes a static library for `x86_64-pc-windows-msvc`,
  linked from a module's `Build.cs`; the PC needs the Rust toolchain (rustup) next to Visual
  Studio.

## Running it

```
cd Rust
cargo test                                   # the unit tests
./parity.sh <C++ build folder> <game folder>...        # installs (archives) and converted games (configs)
cargo run --release -p noolith-converter -- convert <game folder> <out folder>   # the converter
```

The converter is `target/release/NoolithConverter` once built; without arguments it lists its
commands, which are the C++ program's (`Converter/README.md`).

The script crate needs LuaJIT's static library: set `NOOLITH_LUAJIT_LIB_DIR` to the folder that
holds it (`libluajit.a`, or `luajit.lib` / `lua51.lib`) before `cargo test`. Without it the crate
builds empty and the rest still tests. `noolith-lua-check [--run] <scripts folder>...` compiles
a game's scripts through the Rust engine and, with `--run`, says how many get through their top
level with what the engine has so far. `./parity-lua.sh <C++ harness> <converted game folder>
<level>` compares the two script engines on the Lua reports in `noolith-script/tests`.

On Windows run `cargo test` from a command prompt; `parity.sh` needs a POSIX shell (Git Bash).
