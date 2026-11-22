# Notes from the playthrough videos

> "What Noolith has" here is the Unreal version, before Unreal was removed on 19 November 2026
> for Bevy (`docs/BEVY_FRONT_END.md`).

What the games do on screen, taken from no-commentary playthrough recordings (still frames; the
sound wasn't heard), against what Noolith has. The recordings are cut in places, so times are the
recording's, not the game's. `docs/PLAYTHROUGH_GAPS.md` is the list by system; this one is what was
seen, in the order it was seen. Nothing from the recordings is in the repository.

Status words: **has** (written, by the library's tests or the script harness), **partly**,
**not yet**.

## Call of Pripyat

### 0:00 to 10:00 (the start, the first talk, Skadovsk, a body)

| Time | What the game shows | Noolith |
|---|---|---|
| 0:15–3:55 | The intro: still pictures in an old-film frame, one after the other, each with two or three lines of small white text at the bottom centre (1986, the Zone, Strelok, Operation Fairway, Degtyarev) | Not yet: the tutorial sequences (`game_tutorials.xml`, `game.start_tutorial`) |
| 3:55 | Play starts on Zaton, 09:00, overcast. The AK-74 is in the hands at once (slot 3 active), not holstered | Partly: the hands and weapons are there; check the new game's active slot |
| 3:55 | Bottom right, small: "Game saved: <player> - beginning of the game" | Not yet: the new game's autosave and its HUD line |
| 3:55 | Five messages stacked bottom left, above the quick slots: icon, "09:00  New mission:", "Stingray 5: investigate the crash site." down to Stingray 1 (the newest on top). They stay about ten seconds and fade | Has: the five tasks and their five news, in that order of giving (harness); the HUD list is ported, its fade isn't |
| 3:55 on | HUD: minimap top left with a small clock under it; bottom right the health bar (red) over the stamina bar (blue), the rounds in the magazine, the rounds carried, the fire mode, the weapon's icon; bottom left four quick slots (F1 to F4) with counts | Has, except the minimap |
| 4:10 | Key 2: pistol; then binoculars; the hands switch with their animations | Has (not built in Unreal) |
| 4:25 | Two stalkers of a squad walk up to the player from far off and stop in front of him | Not yet: the squad comes online and walks to its smart terrain, but people don't meet the player |
| 4:28 | Talk window: their name in orange, the player's in green, each line under its name; in the talk an icon with "New mission: Safe spot: reach Skadovsk."; below, the numbered questions; at the very bottom a wide "Trade" button | Has: the talk and its window, the message with an icon; the Trade button does nothing yet |
| 4:40 | Asking about the helicopters adds a second iconed message (a new task) while the talk goes on | Has (the scripts' actions run; tasks given in a talk) |
| 4:50 | The inventory (I): the outfit, helmet, both weapons, detector, quick slots, the state bars, the ruck on the right with the money (2500 RU) and the weight | Has |
| 5:30 | Skadovsk, inside: a yellow round "no weapon" sign at the right edge of the screen, the weapon put away by itself; people at tables and behind the bar | Partly: the no-weapon zone's logic reaches `hide_weapon`; the sign on the HUD isn't drawn; people stand at their jobs without their animations |
| 5:45 | A talk indoors; the mission's update as an iconed message ("Mission updated") | Has |
| 6:15–7:40 | Night in a ship's hold: the torch's round spot, rain outside, the minimap darker | Has the torch; rain not yet |
| 8:05 | A body on a walkway; the use key opens the search window: the body's name, community and portrait (tinted red) top left, its things in a grid under them with "Take all" below, the player's worn things and state in the middle, the player's ruck right, "Back" at the bottom, both weights | Has since 14 Nov: the search window and the engine's search of bodies and boxes (harness: Zaton's eight bodies); the use key on a body is Unreal code, not built |
| 8:40 | A talk where a reward comes as three iconed messages (an item received, money received, mission completed) | Has the messages; money and items changing hands in a talk go through the scripts' inventory functions (has) |
| 9:00 on | Outside at night with binoculars; dawn | Has |

### 10:00 to 30:00 (night on Zaton, a crash site, then Jupiter: Yanov, a trader, the scientists)

The recording jumps from Zaton to Jupiter at about 16:30 (the hours between are cut).

| Time | What the game shows | Noolith |
|---|---|---|
| 10:00 on | Small round icons stacked at the right edge of the screen, green, sometimes two or three (the HUD's state indicators); a hit shows as a red arc on the minimap's rim and a red mark near the screen's centre | Partly: the warning icons are ported; the hit marks aren't |
| 10:40, 21:00, 26:00 | More bodies searched; things dragged from the body's list | Has (the search window) |
| 12:20 | Reaching a crashed helicopter: the camera leaves the player and looks at the wreck (no HUD), then a message bottom left | Not yet: the scripts' camera effectors and cutscene cameras |
| 13:20, 17:10, 23:40 | The PDA's map with the "Mission log" list open over its left side: a title, each task with a round icon and a "show on map" button at its right, the active one bright and the others dim, a close cross; the active task's name in a bar above the map; filter switches (Stashes, Areas, Side missions, Important objects); the clock top right; map buttons bottom right; rings on the map for places | Partly: the map, the active task and the spots; not the task list, the filters or the map buttons |
| 16:40 | Yanov station: a short scene from behind the player (third person) as he walks in | Not yet (cutscene cameras) |
| 17:20 | A trader behind his counter; "Speak (F)" under the crosshair when looking at him | Not yet: the use tip under the crosshair for people (items have theirs) |
| 17:25 | The talk's greeting, then "Trade": the trade window. Left: his name, portrait and money ("--- RU": without end), an empty table list, a "Buy" button with the price and weight of what's on it, his stock below. Right: the same for the player with "Sell". The player's things he won't buy are red, the worn rifle too. Resting on an item shows its card with its price | Has since 14 Nov: the trade window and the engine's trading (harness: ten traders at Skadovsk, a sale and a purchase each). The item card's price line isn't there |
| 20:00–30:00 | Jupiter by day: the scientists' bunker (a door that opens, a talk through to a second room), anomalies' fields, the plant; binoculars; a radiation icon | Doors and anomalies have; the bunker's scripted door not checked |

### 30:00 to the end (Jupiter, Zaton again, the labs, Pripyat, the evacuation)

From here the notes are by stretch of the recording, read from a frame every 30 seconds, not by
the minute.

| Recording | What the game shows | Noolith |
|---|---|---|
| 30–40 min | An emission: the sky and the whole picture turn red, the player shelters indoors until it passes | Not yet: the scripts' surge manager runs in the harness, but its sky, post-process and hits on the level aren't drawn or checked |
| 40–70 min | Artefact hunting: a detector in the left hand with the pistol in the right (first the one with a ring of lamps, later the one with a screen of dots), walking an anomaly field until the artefact shows | Not yet: detectors are items and have their slot; nothing holds one, finds artefacts or makes them visible |
| 40–70 min | Grenades thrown; fights with snorks, dogs and a bloodsucker (its hit is red claw marks over the screen) | Partly: grenades are items and the HUD counts them, not thrown; monsters are server objects without their level behaviour; no hit effectors |
| 40–70 min | The PDA map with a tooltip on a spot under the cursor; in the inventory, resting on an item shows its card | Has the item card; the map spot's hint not checked |
| 70–140 min | A scoped rifle: aiming shows the scope's picture, black around a round view with its reticle | Not yet: the zoom factors are read (`scope_zoom_factor`), the scope texture isn't drawn |
| 70–140 min | Trades with outfits and weapons, an underground lab, sunsets, bright white and blue-tinted moments (psi fields) | Has the trade; post-process effectors are kept by id but not drawn |
| 140–180 min | A technician's window: the item's upgrade tree and repair, a different layout of the actor menu | Not yet (upgrades are read on server items only) |
| 140–180 min | The scientists' bunker, PDA maps of several levels, a burer in torchlight, the squad gathering | Level changes not checked in the harness |
| 180–260 min | The underpass to Pripyat with night vision (a green or blue-violet tint); third-person scenes with the HUD off; the laundromat base; emissions; lab X8 | Not yet: night vision (only its key), cutscene cameras |
| 300–320 min | The last fights and the evacuation, then the ending as old-film stills with text (like the intro) and the credits | Not yet (the same tutorial sequences as the intro) |

Seen in Call of Pripyat that Noolith lacks, in the order met: the intro and ending films, the
autosave line, people walking up to the player, the "no weapon" sign, rain, the hit marks, cutscene
cameras, the PDA's task list, the "Speak (F)" tip, emissions on the level, detectors and artefact
hunting, thrown grenades, monsters' fights, the scope's picture, night vision, the technician's
window. (The search and trade windows and the "weapon jammed" message were written from these
notes.)

## Clear Sky

| Recording | What the game shows | Noolith |
|---|---|---|
| 0–2 min | The intro as a rendered film (not stills) | Not yet: playing the games' films |
| 2–12 min | Waking in the Clear Sky base; long talks with the barman, Lebedev and the others. The talk window is its own layout: both portraits at the top corners, the said lines in the middle, the questions in a box below, Trade and Exit at the bottom | Has: the harness starts the game on the Swamps and talks; the window reads Clear Sky's own XML (not looked at against these frames) |
| 12–16 min | The first walk on the Swamps with a shotgun and a detector, then an emission: black, and back in the base | Not yet: the emission, and the scripted knock-out and move |
| 20–24 min | The PDA: the task with the map; a faction war page (Clear Sky against the Renegades, each side's strength as a row of bars, the aim "Strengthen our presence at the Swamps"); a statistics page | Not yet: Clear Sky's PDA pages (the faction war's scripts load in the harness, its page isn't written) |
| 24–26 min | A talk with the guide moves the player to another part of the level | Not checked |
| 26–30 min | The inventory and the search of a body, in Clear Sky's layout (the body left, the worn things and the four state dials in the middle, the ruck right) | Has: the same window reads each game's XML; the search works on the Swamps (harness) |
| 30–50 min | The fight for the Swamps by day: the PDA's map under the task "Reinforce Clear Sky's presence at the Swamps"; boars in the reeds; renegades around campfires and at a watchtower; Clear Sky squads running to a point alongside the player and holding it; bodies searched, a better rifle taken from one; messages bottom left as each point changes hands | Partly: the squads and smart terrains simulate in the harness and the news arrive; nobody fights on the level, and capturing a point hasn't been checked |
| 50–90 min | Trading with the base's trader; blue stash boxes that open as a search; campfires with people around them; night with the torch; "Search (F)" under the crosshair on bodies | Has trading (17 of 22 on the Swamps) and boxes; the tip under the crosshair for bodies and people isn't drawn |
| 90–130 min | Cordon, the Garbage, the Dark Valley: news stacked bottom left with the sender's icon; many talks; the PDA map with a task's route | Has the news list; other levels than the Swamps not run |
| 130–170 min | "Your weapon has jammed! Reload" across the top of the screen; Agroprom's underground with a countdown top right and a warning text in the middle of the screen; binoculars; Yantar's bunker | Has the jam message since 14 Nov; not the HUD's timer or the scripts' on-screen texts for it |
| 180–200 min | The defence at Yantar's factory: the picture tinted yellow-green (the psi field) with the timer running | Not yet: drawn post-process |
| 200–220 min | The Red Forest and the Army Warehouses: a loading screen between levels with the level's picture; a pseudogiant; a white flash (a teleport anomaly) | Not checked: the load screen with a level's picture |
| 220–290 min | Night fights with a scoped rifle (the scope's picture); a mounted machine gun; an enemy with his hands up; Limansk; the hospital | Not yet: scope, mounted guns, surrender |
| 300–320 min | The power plant: a timer top right, then the chase of Strelok with a red bar at the top right of the screen (his shield), teleport rings, blue-white flashes through the scope; the ending film | Not yet |

## Shadow of Chernobyl

| Recording | What the game shows | Noolith |
|---|---|---|
| 0–2 min | The intro as a rendered film | Not yet |
| 2–4 min | Sidorovich's bunker: the talk in the game's brown window (portraits at the top corners, the lines, the questions below); the PDA as a silver hand-held with the tasks left and the map right; the first tip texts in the middle of the screen | Has: the new game on Cordon and the talk (harness); the PDA and the tips of this game aren't written |
| 4–10 min | The HUD of this game: minimap top left, a small figure bottom left showing the stance (standing, crouching), health and armour bars with the ammo bottom right, round warning icons low on the right | Partly: the HUD reads this game's XML; the stance figure isn't written |
| 4–40 min | The inventory in this game's layout (the ruck left, the slots and belt in the middle, the figure and its protections right); the trade with Sidorovich (his stock and the player's on either side of his picture); bodies searched in a two-list window | Partly: the actor menu is Call of Pripyat's and Clear Sky's class; this game's three windows (inventory, trade, car body) are different classes, not written. Sidorovich (a trader, not a stalker) isn't traded with yet |
| 10–40 min | Cordon: the camp, dogs, the bridge's soldiers; the Garbage; rain | Not run past the start |
| 40–80 min | Agroprom: the underground with a bloodsucker, green glowing anomalies, a stash; "Take the documents to the Barkeep" in the middle of the screen as the task changes; a helicopter overhead; the Bar | Not yet: the task's line on the screen, helicopters |
| 80–120 min | Lab X18: doors with a number pad to type a code on; fire that moves by itself; then a white-out with a blurred picture and a film | Not yet: the code pad's window, the films |
| 120–160 min | The Bar's trader, a scoped rifle, the Wild Territory, Yantar's scientists | As above |
| 160–200 min | Yantar: the picture tinted yellow in the psi field, zombies; lab X16 with a countdown top right and a controller; a film at the switch | Not yet |
| 200–240 min | The Army Warehouses, the Red Forest road; "The weapon has jammed" text; warning lines at the top of the screen | Has the jam message |
| 240–280 min | The Brain Scorcher's lab with a film at the switch; Pripyat with a group of stalkers going ahead of the player | Not yet |
| 280–330 min | The power plant: a countdown top right, helicopters and armoured cars, the sarcophagus | Not yet |
| 330–360 min | The end: a talk with a hologram (only the questions' box over a dark room), teleports across the plant's roofs with white flashes, the last fight, the ending film | Has the talk; the rest not yet |

## What the three have in common, and where each stands

Worked through on 14 November, in the order it helps a playthrough most. "Library" means
`Converter/NoolithData`; "engine" the script engine's core; the Unreal side of all of it is written
blind and not built. The harness options named are in `Converter/ScriptHarness/README.md`.

| # | What | State |
|---|---|---|
| 1 | The tip under the crosshair for people, bodies and boxes | Done in the library, engine and Unreal (`Hud::SetUseTip`, `Engine::UseTipOf`); harness `--tips` |
| 2 | The scope's picture when aiming | Done: scopes read per weapon, the picture from `scopes.xml` or over the whole screen, shown once the weapon is at the eye. Which of several attachable scopes is on isn't kept |
| 3 | Post-process effectors | Done in the library and engine: the `.ppe` files play and sum, night vision switches. Unreal applies colour gain, saturation, offset and grain; X-Ray's blur, double image and colour maps aren't drawn. Emissions' sky and their hits on the level are not done |
| 4 | The HUD's timer and texts on the screen | Done: the scripts' timer and texts already went through the custom statics; added the weapon jam, the active task on its key, "item used", too tired or too loaded to walk |
| 5 | The films and slides | Done in the library and engine: X-Ray's sequencer (`ui::Sequencer`), `game.start_tutorial`, the intro on a new game; harness `--sequence` (Call of Pripyat's intro: 13 slides, 193 s). The films' pictures run from the UI's clock, not from the item's start; `game_over` on death isn't started |
| 6 | Shadow of Chernobyl's windows | Partly: its inventory, body search and trade layouts are built by the actor menu; its people and Sidorovich trade (Cordon 32 of 32); the door code pad opens and returns its code. Not done: its PDA; Sidorovich's own stock and price list (the trader isn't a level object with its binder); none of it looked at on screen |
| 7 | Detectors, artefact hunting, grenades | Library only: `game::Detector` (beep, lamp, arrow, screen, hiding artefacts showing) and `game::Grenade` (throw force, blast, fragments), with tests. Nothing holds a detector or throws yet |
| 8 | Monsters and people fighting; people walking up to the player | Not done. This is the AI port (`ROADMAP.md`, Next, item 1): the movement manager, sight and memory, combat. Clear Sky's first hour (the fight for the Swamps) depends on it most |
| 9 | Clear Sky's faction war page; the technician's window | Partly: the upgrade rules are in the library (`game::UpgradeManager`: the tree, what can be installed, what it adds; harness `--upgrades`). Not done: the technician's window, items carrying their upgrades, repair, the faction war page |
