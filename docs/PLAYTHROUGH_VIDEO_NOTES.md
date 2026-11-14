# Notes from the playthrough videos

What the games do on screen, taken from no-commentary playthrough recordings (still frames; the
sound wasn't heard), against what Noolith has. The recordings are cut in places, so times are the
recording's, not the game's. `docs/PLAYTHROUGH_GAPS.md` is the list by system; this one is what was
seen, in the order it was seen. Nothing from the recordings is in the repository.

Status words: **has** (written, by the library's tests or the script harness), **partly**, **not yet**.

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

Seen so far that Noolith lacks, in the order met: the intro film, the autosave line, people walking
up to the player, the "no weapon" sign, rain. (The body search window was written from these notes.)
