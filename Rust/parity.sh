#!/bin/sh
# Compares the Rust port with the C++ library on a game's own files.
#
#   Rust/parity.sh <C++ build folder> <game folder> [more game folders...]
#
# The C++ build folder is where CMake built Converter (it has Tests/NoolithParityDump). A game
# folder is a game's install (its archives) or the converter's output for it. Both programs
# print what they make of each file, and the two are compared byte for byte:
#
#   ini       every .ltx file loaded as a config
#   text      every .ltx, .xml and .script file through the encodings and the minimal ltx reader
#   json      every .json file through the JSON reader
#   xml       every .xml file as the UI reads it: its tree, what a reader answers about it
#             (nodes by path and index, text and attributes as text and numbers, a local
#             root), and, under a configs folder, loaded as the game does with what it
#             includes, narrow and widescreen
#   console   every user.ltx as the console's commands
#   save      every saved game (*.scop, *.sav) read and written again
#   lanims    lanims.xr: the light animations
#   gamemtl   gamemtl.xr: the game materials and their pairs
#   senv      senvironment.xr: the sound environments and their reverb settings
#   sndenv    every level.snd_env against its game's senvironment.xr: 4,000 points queried
#   levelspawn, psstatic  a level's level.spawn and level.ps_static
#   allspawn  every other .spawn: the spawn graph's packets and the patrol paths
#   zones     every other .spawn: each object's state read as an A-Life object with its shapes,
#             and as a zone of each of the four server classes
#   ogf       every model (.ogf): what it is, its mesh as .nmesh, its bones' physics
#   motions   every .omf and .ogf: its motions and their .nanim
#   details   a level's level.details: its objects, every slot and the grass put in it
#   levelai   every level.ai: the level's AI graph, and what it answers to made-up questions
#             (the vertex at a position and near it, heights, distances, ways between vertices)
#   walks     every level.ai: ten walks on the level's graph (from a vertex to one some links
#             away or anywhere, the way found and its corners, then step by step at a made-up
#             speed, on the ground's height)
#   gct       every level.gct: a level's cross table
#   gamegraph every game.graph and all.spawn: the game graph's levels, vertices, edges, death
#             points and cross tables, and ways between vertices
#   particles every particles.xr: its effects and groups as read, and each played for 36 frames
#             (moved, stopped, some started again, over a floor to collide with)
#   particlesgpu every particles.xr: the records the graphics card simulates it from (tables, a
#             player for every group and effect, commands, a made-up piece of level and rays)
#   video     every video (.ogm): what it is and its picture through a play, at times out of
#             order, held at its end and with an alpha, whole and damaged in six ways; and the
#             same for the test videos in Rust/test-videos (every pixel format, and streams no
#             game has). Left out when the C++ was built without libtheora
#   ppe       every post-process effector (.ppe): its curves at times before, through and past
#             its length, whether it loads cut short at made-up places, and effectors playing
#             it (added, stopped, taken away, given factors) over 40 frames
#   dds, thm  every texture (.dds) and its parameters (.thm)
#   enhance   every texture (.dds) through the enhancer: upscaled, sharpened, packed again
#   archive   every archive (*.db*, *.xdb*): its table, and each of its files unpacked
#   scheduler the object scheduler over a made-up level, 50 times (needs no files)
#   mesh      made-up meshes through tangents, appending, merging and the .nmesh and .glb
#             writers, 50 times (needs no files)
#   texture   made-up DDS and THM files, 50 times (needs no files)
#   enhancer  made-up images of every format through the enhancer with its settings varied,
#             and their .ntex decoded, 50 times (needs no files)
#   texconv   a made-up install's textures converted (everything, some of it again on top,
#             without the enhancer, onto an index that is already there): the report, every
#             file written and the index each time, 50 times (needs no files)
#   level     a made-up install with a made-up level (vertex buffers of every layout, visuals of
#             every kind, trees, sliding windows, collision, lights, and faults in each) read
#             and written, 50 times (needs no files)
#   aigraph   made-up level graphs of every version, cross tables and a game graph, whole and
#             damaged, 50 times (needs no files)
#   aigraphs  each game folder as a converted game's: the graphs as the game asks for them (each
#             level's graph, cross table and id, the game vertex at made-up positions)
#   weather   times, directions and the sun at made-up moments, and a made-up config folder
#             (Call of Pripyat's style or the older games') as below, 50 times (needs no files)
#   weathers  each game folder's weathers (in its configs or config folder): every weather's
#             hours, the blend through a day and a half of each, the dynamic weather's chances,
#             the ambient sets, the game clock
#   planner   a made-up action planner through thirty steps (updates, the world and the goal
#             changing, actions and evaluators added and removed), 50 times (needs no files)
#   particle  hashes, colours and noise, then a made-up particles.xr (actions and domains of
#             every kind, groups with children, faults) played the same way, 50 times (needs no
#             files)
#   particlegpu ranges taken and given back, pool sizes, then the graphics card's records for a
#             made-up particles.xr, 50 times (needs no files)
#   convert   a made-up install (textures, models, skeletons with their physics, motions, a
#             level, text in both encodings, files to copy, and faults in each) converted:
#             everything, some steps for some files on top, a level by name, into an empty
#             folder, onto manifests of every kind, and after the install changes. Each time
#             the report, every file written, the indexes, the manifest and what the data is
#             taken for, 50 times (needs no files)
#   items     each game folder's system.ltx: every section that is an inventory item, with
#             all it is read as (icon, weight, cost, slot, a weapon's magazine, food's effects
#             and boosts, an outfit's and an artefact's protections)
#   trades    each game folder's trade lists (the files named trade*.ltx): every section as a
#             trader's buying, selling and showing terms, and each item's price at made-up
#             wear, attitudes and discounts
#   upgrades  each game folder's upgradable items: each one's tree of upgrades, then every
#             upgrade tried and installed in turn under Call of Pripyat's and Clear Sky's
#             rules (with scripts that answer by what they are asked), and what the installed
#             ones make of the item's settings
#   detectors each game folder's detectors and artefacts, and each detector carried for 40
#             frames among the artefacts: what it finds, its beeps, lamp, arrow and screen
#   combats   each game folder's immunities, bone damage scales, bone armour, outfits and
#             everything alive: each as read, then put through made-up hits of every type (on
#             made-up bones, through armour that wears) and the game's time going by, with the
#             game's random numbers drawn from a seed
#   combat    the same over made-up configs, 50 times (needs no files)
#   anomalies each game folder's anomalies: every zone section's settings, then the zone set
#             up from a made-up spawn (spheres, boxes, placed and turned, some switching on
#             and off) and run for 90 frames with made-up objects moving in and out of it:
#             its states, hits, pulls, lifts, effects, artefacts thrown out, wind, and what
#             the front end asks of it (the flash, the idle light, the effector, its power,
#             campfires lit and put out), with the game's random numbers drawn from a seed
#   anomaly   the same over made-up zone sections (every class, values of every shape, lines
#             left out, no shapes), 50 times (needs no files)
#   weapons   each game folder's weapons: the ballistics, the actor's accuracy, every cartridge
#             and every section with a rate of fire as a weapon reads it, then each weapon in
#             hand for 50 frames (the trigger, fire modes, aiming, jams cleared, the magazine
#             filled again) with its shots, wear, spread and recoil, and some of its bullets
#             flown and stopped by made-up surfaces (through, off, stuck), with the game's
#             random numbers drawn from a seed
#   weapon    the same over made-up cartridges, scopes and weapons, 50 times (needs no files)
#   grenades  each game folder's grenades: each as read, its throw wound up and let go (the
#             force, the velocity it leaves with), its blast on things around it behind more
#             or less cover, and its fragments
#   grenade   the same over made-up grenades, 50 times (needs no files)
#   huds      each game folder's hands: their model and anchors, every item's hud section (its
#             model, where the hands and the item go on each screen shape, its motions), then
#             the hands through 200 made-up doings (items taken in hand and put away,
#             reloads, shots, the clock, the walk) and 150 more following an actor
#   hud       the same over made-up hud sections and items, 50 times (needs no files)
#   characters  each game folder's specific characters and character profiles as read from the
#             files [profiles] names, who each profile's choice falls on (some taken, the pick
#             made up), and the communities with their relations
#   character the same over made-up character files, 50 times (needs no files)
#   dialogs   each game folder's info portions and dialogs as read from the files [info_portions]
#             and [dialogs] name (a dialog's phrases from its file or its init function), then
#             80 made-up talks with scripts that answer by what they are asked: who opens,
#             what the actor may ask, what is said and given, a talk ended from an action
#   dialog    the same over made-up info portion and dialog files, 50 times (needs no files)
#   tasks     each game folder's task definitions as read from gameplay\game_tasks.xml (Call of
#             Pripyat has none: its scripts build its tasks), then tasks given by id and built
#             as the scripts build them, set, made active, moved on the map and updated among
#             made-up info portions, functions and times, with all the host is asked and told
#   task      the same over a made-up task file, 50 times (needs no files)
#   uicores   each game folder's UI resources at three screen sizes: the fonts of fonts.ltx with
#             their character tables and some texts' widths, every texture description,
#             every string of the language translated (with the keys of actions put in),
#             the colours, and 60 made-up scissors and quads
#   uicore    the same over made-up files (character tables of every form), 50 times (needs
#             no files)
#   bindings  the keys and the actions by every name they go by, each game folder's
#             default_controls.ltx as bound, and 120 made-up bind and unbind console lines
#   binding   the same over a made-up default_controls.ltx, 50 times (needs no files)
#   window    a made-up tree of windows, statics, buttons, three-state buttons and check
#             buttons through 150 made-up doings (the mouse moved and pressed, keys, time,
#             captures, the options' group, windows shown, sized and moved to other
#             parents): every message, each frame's quads and each window's state, 50 times
#             (needs no files)
#   control   one of each control made from a made-up layout (scroll bars and view, frame
#             window and line, progress bar, tabs, list, edit and combo boxes, track bar,
#             check button, statics, buttons) with the options' console behind them, then
#             220 made-up doings: every message, each frame's quads, the tree and each
#             control's state, 50 times (needs no files)
#   layouts   each game folder's UI layouts: every node under each file's root and under
#             those nodes, made into each of fifteen kinds of control, with the tree it came
#             to and what it draws
#   uidialog  two dialog holders, a dialog, a script dialog with named callbacks and its
#             key, frame and dispatch hooks, and two message boxes from made-up templates,
#             through 160 made-up doings (shown, hidden, started and stopped, the holders'
#             mouse, wheel, keys and text), 50 times (needs no files)
#   messageboxes  every template of each game folder's message_box.xml as a dialog: its
#             tree, what it draws, and Enter and Escape pressed on it
#   keybindings  the Controls tab's list of each game folder (its ui_mm_opt.xml,
#             ui_keybinding.xml and default bindings): the tree, every key shown, then 150
#             made-up doings (keys clicked and pressed, saved, undone, the list scrolled)
#   keybinding  the same over made-up files, 50 times (needs no files)
#   dragdrops  the inventory lists of each game folder's layouts (the nodes with cell_width),
#             made with UIHelper, then 80 made-up doings with a pool of items: put in, taken
#             out, grouped, dragged from one list to another, the lists cleared and resized
#   dragdrop  the same over made-up layouts, with UIHelper's other makers, 50 times (needs no
#             files)
#   messageswnds  the HUD's message list of each game folder (messages_window.xml,
#             maingame_pda_msg.xml) taking 120 made-up news and waits
#   messageswnd  the same over made-up files, 50 times (needs no files)
#   mainhuds  the HUD of each game folder (its maingame.xml) over its actor, through 150
#             made-up doings: items taken, put in hands and used, the condition changed, time
#             passing, the weapon worked, things looked at
#   mainhud   the same over a made-up layout and game, 50 times (needs no files)
#   talkwnds  the talk window of each game folder (its talk.xml) over 30 talks of its dialogs:
#             phrases clicked and picked by number, the buttons, Escape, messages with icons
#   talkwnd   the same over a made-up layout and made-up dialogs, 50 times (needs no files)
#   mainmenus  the main menu's sliding list of each game folder (ui_mm_main.xml) under five
#             states of the game, each through 60 made-up doings (keys, the mouse, pages), and
#             the menu activated over a start dialog
#   mainmenu  the same over a made-up layout, 50 times (needs no files)
#   sequences  every sequence of each game folder's game_tutorials.xml (the intro films, the
#             credits, the tips) played over a host that prints what it is asked: time passing,
#             keys pressed, items skipped and stopped; then again on a wide screen
#   sequence  the same over made-up sequences, 50 times (needs no files)
#   pdas      the PDA of each game folder (pda*.xml, the maps of game.ltx and the levels) over a
#             made-up actor, through 200 made-up doings: opened and closed, its tabs, the map
#             moved, zoomed and dragged, tasks, spots, the clock
#   pda       the same over made-up layouts and maps, 50 times (needs no files)
#   actormenus  the inventory of each game folder (actor_menu.xml, or Shadow of Chernobyl's
#             inventory, body search and trade files) over the game's items, with a made-up
#             body, box and trader, through 300 made-up doings: items moved by double clicks
#             and drags, the right click's menu, used, dropped, taken, given, sold and bought
#   actormenu  the same over made-up layouts and a made-up game, 50 times (needs no files)
#   gameuis   the in-game UI of each game folder (the HUD, the inventory, the PDA, the talk
#             window and the messages, with ui_custom_msgs.xml and scopes.xml) over the game's
#             items, through 400 made-up doings: the game's keys through the bindings, the
#             windows shown and hidden, a search, a trade, news, the tasks, the HUD's messages,
#             the scope, time
#   gameui    the same over made-up layouts and a made-up game, 50 times (needs no files)
#   actors    each game folder's actor: a new game (the inventory's limits, the condition's
#             rates, the difficulty's settings, the character and the supplies it starts
#             with), then 150 made-up doings: items taken, put in slots, on the belt and in
#             the ruck, used, dropped and picked up, ammunition, reloading and shooting, hits
#             through the outfit and helmet, time going by, the difficulty changed, and the
#             actor saved and read back
#   actor     the same over a made-up game and character, 50 times (needs no files)
#   world     a world's items through 80 made-up doings (levels entered and left, the level's
#             own items and dropped ones, taken, moved, the one to pick up, saved and read
#             back), 50 times (needs no files)
#   zone      six made-up spawn states, each written as its classes write it for a packet
#             version on one side of a change of the format (or cut short, or noise) and read
#             the same ways, 50 times (needs no files)
#   walk      ten walks on a made-up grid of cells (holes, links missing, the ground at several
#             heights with a step too high here and there), 50 times (needs no files)
#   shape     a made-up restrictor (placed and turned, spheres, boxes scaled, sheared and
#             flat) and which of 384 points with a tolerance are inside it, 50 times (needs no
#             files)
#   news      the actor's news through 40 made-up steps (added, added later, the clock going
#             on, taken by the HUD, cleared), 50 times (needs no files)
#   xmltext   made-up XML (attributes of every form, entities, comments, CDATA, tags left open
#             or closed out of step) through what "xml" does, 50 times (needs no files)
#   envelope  a made-up envelope (keys of every shape, every way of going on before the first
#             and after the last) at 121 times, and a made-up .ppe through what "ppe" does, 50
#             times (needs no files)
#   item, trade, upgrade, detector  the same four over made-up configs (values of every shape,
#             sections missing, lists that lead nowhere or in circles), 50 times each (need
#             no files)
#   vfs       a folder that is a game's install mounted as a virtual file system: mount order,
#             every resolved file and what reading it gives, the source fingerprint
#   textures  an install's textures converted: the report, every file written and the index
#   levels    every level of an install read and written: its cells, trees, collision and
#             lights, and every file written
#   conversion  an install converted but for its textures and levels, then a few textures and
#             one level: the reports, every file written, the indexes and the manifest
#   oggs      the X-Ray parameters of every .ogg of an install
#   sounds    every .ogg of an install decoded to samples
#   converter the two converter programs (NoolithConverter, built by CMake and by cargo) given
#             the same command lines: wrong ones, and for each game folder identify, archives,
#             list, levels, verify, index, extract, textures and convert. What each prints to
#             both outputs (but for the seconds a run took and the progress lines, which the
#             threads tell in any order), how it ends, and every file it writes
set -u
if [ $# -lt 2 ]; then
    echo "usage: $0 <C++ build folder> <game folder>..." >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
cpp="$1/Tests/NoolithParityDump"
cppconverter="$1/NoolithConverter/NoolithConverter"
shift
[ -x "$cpp" ] || { echo "no $cpp: build Converter with CMake first" >&2; exit 2; }
(cd "$here" && cargo build --release -q -p noolith-parity -p noolith-converter) || exit 2
rust="$here/target/release/noolith-parity"
rustconverter="$here/target/release/NoolithConverter"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bad=0
for game in "$@"; do
    printf '%s\n' "$game"
done > "$tmp/games"

# compare <dump> <label>: runs both programs' <dump> over every file listed in $tmp/list.
compare() {
    files=0
    differ=0
    while IFS= read -r file; do
        files=$((files + 1))
        "$cpp" "$1" "$file" > "$tmp/cpp" 2>/dev/null
        "$rust" "$1" "$file" > "$tmp/rust" 2>/dev/null
        if ! cmp -s "$tmp/cpp" "$tmp/rust"; then
            differ=$((differ + 1))
            [ "$differ" -le 5 ] && echo "  differs: $file"
        fi
    done < "$tmp/list"
    [ "$files" -gt 0 ] && echo "$1  $2: $files files, $differ differ"
    total=$((total + files))
    bad=$((bad + differ))
}

# run <dump> <find tests...>: both programs' <dump> over every matching file of every game folder.
run() {
    dump=$1
    shift
    total=0
    while IFS= read -r game; do
        find -L "$game" -type f \( "$@" \) | sort > "$tmp/list"
        compare "$dump" "$game"
    done < "$tmp/games"
    echo "$dump: $total files"
}

run ini -iname '*.ltx'
run text -iname '*.ltx' -o -iname '*.xml' -o -iname '*.script'
run json -iname '*.json'
run xml -iname '*.xml'
run console -iname 'user.ltx'
run save -iname '*.scop' -o -iname '*.sav'
run lanims -iname 'lanims.xr'
run gamemtl -iname 'gamemtl.xr'
run senv -iname 'senvironment.xr'
total=0
while IFS= read -r game; do
    senv_file=$(find -L "$game" -type f -iname 'senvironment.xr' | sort | head -n 1)
    [ -n "$senv_file" ] || continue
    files=0
    differ=0
    find -L "$game" -type f -iname 'level.snd_env' | sort > "$tmp/list"
    while IFS= read -r file; do
        files=$((files + 1))
        "$cpp" sndenv "$file" "$senv_file" > "$tmp/cpp" 2>/dev/null
        "$rust" sndenv "$file" "$senv_file" > "$tmp/rust" 2>/dev/null
        if ! cmp -s "$tmp/cpp" "$tmp/rust"; then
            differ=$((differ + 1))
            [ "$differ" -le 5 ] && echo "  differs: $file"
        fi
    done < "$tmp/list"
    [ "$files" -gt 0 ] && echo "sndenv  $game: $files files, $differ differ"
    total=$((total + files))
    bad=$((bad + differ))
done < "$tmp/games"
echo "sndenv: $total files"
run levelspawn -iname 'level*.spawn'
run psstatic -iname 'level.ps_static'
run ogf -iname '*.ogf'
run motions -iname '*.omf' -o -iname '*.ogf'
run details -iname 'level.details'
run levelai -iname 'level.ai'
run walks -iname 'level.ai'
run gct -iname 'level.gct'
run gamegraph -iname 'game.graph' -o -iname 'all.spawn'
run particles -iname 'particles.xr'
run particlesgpu -iname 'particles.xr'
if "$cpp" video "$here/test-videos/tiny.ogv" 2>/dev/null | grep -q 'no Theora decoder'; then
    echo "video: left out (the C++ was built without libtheora)"
else
    run video -iname '*.ogm'
    # The decoder's own test videos (theora_nrp's), which are in the repository.
    find "$here/test-videos" -type f -iname '*.ogv' | sort > "$tmp/list"
    total=0
    compare video "$here/test-videos"
fi
run ppe -iname '*.ppe'
run dds -iname '*.dds'
run thm -iname '*.thm'
run enhance -iname '*.dds'
run allspawn -iname '*.spawn' ! -iname 'level*.spawn'
run zones -iname '*.spawn' ! -iname 'level*.spawn'
run archive \( -iname '*.db' -o -iname '*.db?' -o -iname '*.db??' -o -iname '*.xdb' -o -iname '*.xdb?' -o -iname '*.xdb??' \) ! -iname 'thumbs.db'
# seeded <dump> <runs>: both programs' <dump> for the seeds 1..runs (dumps that need no files).
seeded() {
    differ=0
    failed=0
    seed=1
    while [ "$seed" -le "$2" ]; do
        # A run that fails or prints nothing is no match, even when both programs do it: two
        # crashes would otherwise compare as two equal, empty outputs.
        if "$cpp" "$1" "$seed" > "$tmp/cpp" 2>/dev/null && "$rust" "$1" "$seed" > "$tmp/rust" 2>/dev/null && [ -s "$tmp/cpp" ]; then
            cmp -s "$tmp/cpp" "$tmp/rust" || differ=$((differ + 1))
        else
            failed=$((failed + 1))
        fi
        seed=$((seed + 1))
    done
    if [ "$failed" -gt 0 ]; then
        echo "$1: $2 runs, $differ differ, $failed FAILED (a program crashed or printed nothing)"
    else
        echo "$1: $2 runs, $differ differ"
    fi
    bad=$((bad + differ + failed))
}

seeded scheduler 50
seeded mesh 50
seeded texture 50
seeded enhancer 50
seeded texconv 50
seeded level 50
seeded aigraph 50
seeded weather 50
seeded planner 50
seeded particle 50
seeded particlegpu 50
seeded convert 50
seeded item 50
seeded trade 50
seeded upgrade 50
seeded detector 50
seeded combat 50
seeded anomaly 50
seeded weapon 50
seeded grenade 50
seeded hud 50
seeded character 50
seeded dialog 50
seeded task 50
seeded uicore 50
seeded binding 50
seeded window 50
seeded control 50
seeded uidialog 50
seeded keybinding 50
seeded dragdrop 50
seeded messageswnd 50
seeded mainhud 50
seeded talkwnd 50
seeded mainmenu 50
seeded sequence 50
seeded pda 50
seeded actormenu 50
seeded gameui 50
seeded actor 50
seeded world 50
seeded envelope 50
seeded zone 50
seeded walk 50
seeded shape 50
seeded news 50
seeded xmltext 50

# folder <dump>: both programs' <dump> over each game folder, whatever it holds.
folder() {
    while IFS= read -r game; do
        if ! "$cpp" "$1" "$game" > "$tmp/cpp" 2>/dev/null || ! "$rust" "$1" "$game" > "$tmp/rust" 2>/dev/null; then
            echo "$1  $game: FAILED (a program crashed)"
            bad=$((bad + 1))
        elif cmp -s "$tmp/cpp" "$tmp/rust"; then
            echo "$1  $game: $(grep -c "" "$tmp/rust") lines, the same"
        else
            echo "$1  $game: differs"
            bad=$((bad + 1))
        fi
    done < "$tmp/games"
}

folder aigraphs
folder weathers
folder items
folder trades
folder upgrades
folder detectors
folder combats
folder anomalies
folder weapons
folder grenades
folder huds
folder characters
folder dialogs
folder tasks
folder uicores
folder bindings
folder layouts
folder messageboxes
folder keybindings
folder dragdrops
folder messageswnds
folder mainhuds
folder talkwnds
folder mainmenus
folder sequences
folder pdas
folder actormenus
folder gameuis
folder actors

# whole <dump>: both programs' <dump> over each game folder that is an install.
whole() {
    installs=0
    while IFS= read -r game; do
        "$cpp" "$1" "$game" > "$tmp/cpp" 2>/dev/null
        "$rust" "$1" "$game" > "$tmp/rust" 2>/dev/null
        [ "$(head -1 "$tmp/cpp")" = "not an install" ] && [ "$(head -1 "$tmp/rust")" = "not an install" ] && continue
        installs=$((installs + 1))
        if cmp -s "$tmp/cpp" "$tmp/rust"; then
            echo "$1  $game: $(grep -c "" "$tmp/rust") lines, the same"
        else
            echo "$1  $game: differs"
            bad=$((bad + 1))
        fi
    done < "$tmp/games"
    echo "$1: $installs installs"
}

whole vfs
whole textures
whole levels
whole conversion
whole oggs
whole sounds

# program <arguments...>: both converter programs with these arguments, each in a folder of its
# own (so "out" in the arguments is each one's own folder). Compared: what they print, with the
# seconds a run took and the progress lines taken out; how they end; the files in "out".
tidy() {
    sed -e 's/.*\r//' -e '/^  [a-z ]*: [0-9]*% ([0-9]*\/[0-9]*)$/d' -e 's/ in [0-9.]* s$/ in S s/' -e 's/"seconds": [^,]*,/"seconds": S,/' "$1"
}
program() {
    rm -rf "$tmp/c" "$tmp/r"
    mkdir -p "$tmp/c" "$tmp/r"
    (cd "$tmp/c" && "$cppconverter" "$@" > ../c.out 2> ../c.err; echo "$?" >> ../c.err)
    (cd "$tmp/r" && "$rustconverter" "$@" > ../r.out 2> ../r.err; echo "$?" >> ../r.err)
    commands=$((commands + 1))
    tidy "$tmp/c.out" > "$tmp/c.tidy"
    tidy "$tmp/r.out" > "$tmp/r.tidy"
    for manifest in "$tmp/c/out/manifest.json" "$tmp/r/out/manifest.json"; do
        [ -f "$manifest" ] && tidy "$manifest" > "$manifest.tidy" && rm "$manifest"
    done
    if cmp -s "$tmp/c.tidy" "$tmp/r.tidy" && cmp -s "$tmp/c.err" "$tmp/r.err" && diff -r -q "$tmp/c" "$tmp/r" > /dev/null; then
        return
    fi
    differ=$((differ + 1))
    [ "$differ" -le 5 ] && echo "  differs: NoolithConverter $*"
}

if [ -x "$cppconverter" ]; then
    commands=0
    differ=0
    program
    program nothing
    program identify
    program identify "$tmp/nowhere"
    program list "$tmp/nowhere" '*' more
    program convert "$tmp/nowhere"
    program convert "$tmp/nowhere" out --glb --no-enhance
    program convert "$tmp/nowhere" out --threads
    program convert "$tmp/nowhere" out --threads x
    program convert "$tmp/nowhere" out --steps text,,bogus
    program convert "$tmp/nowhere" out --pattern
    program convert "$tmp/nowhere" out --what
    program index out "$tmp/nowhere"
    echo "converter  wrong command lines: $commands commands, $differ differ"
    bad=$((bad + differ))
    while IFS= read -r game; do
        case "$game" in
            /*) ;;
            *) game="$PWD/$game" ;;
        esac
        commands=0
        differ=0
        program identify "$game"
        program archives "$game"
        program list "$game"
        program list "$game" '*.ltx'
        program levels "$game"
        program verify "$game"
        program verify "$game" 'configs\*.xml'
        program index out "$game"
        program extract "$game" '*.script' out
        program extract "$game" 'no\such\*' out
        program textures "$game" out 'textures\ui\ui_c*'
        program convert "$game" out --steps models,animations,physics,text,copy --threads 1
        program convert "$game" out --steps text,,copy --pattern 'configs\ui\*' --glb --no-enhance --threads 2
        echo "converter  $game: $commands commands, $differ differ"
        bad=$((bad + differ))
    done < "$tmp/games"
else
    echo "converter: left out (no $cppconverter)"
fi
[ "$bad" -eq 0 ]
