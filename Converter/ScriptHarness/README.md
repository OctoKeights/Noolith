# NoolithScriptHarness

The games' own scripts run outside Unreal: the script engine (`Source/NoolithScript/Private/Core`)
with luabind, LuaJIT and NoolithData, driven the way `UNoolithScriptSubsystem` drives it. The
engine starts, a new game is made, the actor's object is spawned where the game puts it, and then
the actor and the A-Life simulation get frames (33 ms each). At the end it reports:

- whether the engine's start and the new game worked;
- the people and monsters that came onto the level, and the simulation's state;
- the tasks the actor has and the news it got;
- with `--talk`, every living person on the level the actor can talk to, and their questions;
- with `--search`, every body on the level: what it holds and whether its things can be taken;
- with `--trade`, everyone who trades: their stock, money and prices, and a deal each way;
- the script errors (each different one printed once) and warnings;
- the engine functions the scripts asked for that aren't ported (as `noolith.ScriptReport` does).

It's for checking script engine work on the real data without building Unreal. Nothing it reads
is committed: it runs on a converted game folder on your own machine.

## Build

Off by default; turn on `NOOLITH_BUILD_SCRIPT_HARNESS` in the converter's CMake project.

**Windows (Visual Studio 2022):** LuaJIT comes from `Source/ThirdParty/LuaJIT` (its sources and
`lib/Win64/lj_vm.lib`), nothing else is needed. From a Developer Command Prompt in `Converter`:

```
cmake -S . -B build -G "Visual Studio 17 2022" -DNOOLITH_BUILD_SCRIPT_HARNESS=ON
cmake --build build --config Release --target NoolithScriptHarness
```

Not yet tried with MSVC: it was written and checked with g++ on Linux.

**Linux:** the repository's LuaJIT interpreter is Windows-only, so build OpenXRay's LuaJIT at the
commit `Source/ThirdParty/LuaJIT/README.md` names (outside the repository) and give its static
library. From the repository's root:

```
git init ~/luajit && cd ~/luajit
git fetch --depth 1 https://github.com/OpenXRay/LuaJIT 5a5cd82e435a7b08d61b4e0af887493d24d9eca1
git checkout FETCH_HEAD
make BUILDMODE=static XCFLAGS=-DLUAJIT_ENABLE_GC64
cd -
cmake -S Converter -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DNOOLITH_BUILD_SCRIPT_HARNESS=ON -DNOOLITH_LUAJIT_LIBRARY=$HOME/luajit/src/libluajit.a
cmake --build build --target NoolithScriptHarness
```

## Data

A converted game folder, as `NoolithConverter convert` or the editor makes it (`ConvertedData/<game>`).
The scripts need at least `scripts`, `configs` (Shadow of Chernobyl: `config`) and `spawns`, so the
converter's `text` and `copy` steps are enough:

```
NoolithConverter convert <game folder> <out folder> --steps text,copy
```

The people walk and some logic schemes (camps) need the level's AI map, `levels/<level>/level.ai`
(the `copy` step brings it when the level archives are there). The scripts check that sound files
exist (Clear Sky's sound themes stop the new game if a set has none): with the sound archives
missing, `--assume-sounds` takes the first file of each set the data hasn't got as present.

## Run

```
NoolithScriptHarness <converted game folder> <level> [seconds] [options]
```

| Option | |
|---|---|
| `--at <object>` | Start the actor where a server object is, by name (`alife():object`), not where the game starts it |
| `--talk` | Try a talk with every living person on the level |
| `--search` | Search every body on the level: what it holds, one thing taken and given back, the search window opened |
| `--tips` | The tip the HUD would show under the crosshair for every person, body and box on the level ("Speak (F)", "Search body (F)") |
| `--trade` | Trade with every living person on the level who will: their money, stock and prices, what they buy of the actor's, one sale and one purchase |
| `--sequence <name>` | Play a sequence of `game_tutorials.xml` (`intro_game`, `outro_game`, `credits_seq`) to its end: its items, the time it takes, the films it asks for |
| `--upgrades <item>` | The upgrade tree of an item section (`wpn_ak74`): its scheme, how many upgrades, and what installing all that can go together does to its numbers |
| `--assume-sounds` | A sound set the data hasn't got counts as having its first file |
| `--stub-marshal` | A stand-in for Anomaly's built-in `marshal` library, which fails only when used |
| `--quiet` | Only the errors and the summary |
| `--seed <number>` | Seed the scripts' `math.random` with it once the engine has started (the engine seeds it from the clock): two runs then make the same new game |
| `--new-game-lua <code>` | Run Lua as soon as the new game is made, before the actor's object and any frame, and print what it returns; repeatable |
| `--lua <code>` | Run Lua at the end and print what it returns; repeatable |

The runs of 14 November (`docs/PLAYTHROUGH_GAPS.md`):

```
NoolithScriptHarness ConvertedData/soc_original l01_escape 30 --talk --assume-sounds --quiet
NoolithScriptHarness ConvertedData/cs_original marsh 10 --talk --assume-sounds --quiet
NoolithScriptHarness ConvertedData/cop_original zaton 10 --at zat_stalker_base_smart --talk --assume-sounds --quiet
NoolithScriptHarness ConvertedData/anomaly l01_escape 5 --assume-sounds --stub-marshal
```

What the harness doesn't do: the host answers files, time and logging, and nothing else that
Unreal does. No weather changes (`level.set_weather` warns), no sounds or particles played, no UI
drawn, the actor stands still, and the people's models don't exist, so the simulation's walking is
all there is of them.
