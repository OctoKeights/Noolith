// The C++ half of the Rust rewrite's parity check: prints what this library makes of a game
// file in a plain form. Rust/noolith-parity prints the same from the Rust port, and
// Rust/parity.sh compares the two over a converted game. See docs/RUST_REWRITE.md.
//
//   NoolithParityDump ini <file.ltx>      every section and line of an ini loaded from that file
//   NoolithParityDump archive <file.db>   an archive's header and file table, and every file read:
//                                         the CRC of what came out and whether it's the table's
//   NoolithParityDump text <file>         a text file through the encodings (to UTF-8, to
//                                         Windows-1251 and back) and the converter's minimal
//                                         ltx reader
//   NoolithParityDump json <file.json>    the JSON reader's tree for the file
//   NoolithParityDump console <file>      the console after a file of commands (a user.ltx):
//                                         the variables that changed, in order, and every
//                                         variable as each of its readers gives it
//   NoolithParityDump scheduler <seed>    the object scheduler's updates over 400 frames of a
//                                         made-up level (objects registering, leaving, removing
//                                         each other, updates taking time)
//   NoolithParityDump save <file>         a saved game read and written again
//   NoolithParityDump lanims <lanims.xr>  the light animations: their keys, and colours at times
//   NoolithParityDump gamemtl <gamemtl.xr> the game materials, their pairs and the pair table
//   NoolithParityDump senv <senvironment.xr>  the sound environments and their reverb settings
//   NoolithParityDump sndenv <level.snd_env> <senvironment.xr>  a level's sound environment
//                                         geometry: the preset under 4000 points
//   NoolithParityDump oggs <install>      the X-Ray parameters of every .ogg of an install
//   NoolithParityDump sounds <install>    every .ogg of an install decoded: channels, sample rate,
//                                         how many samples and their CRC
//   NoolithParityDump levelspawn <level.spawn>  a level's spawn objects
//   NoolithParityDump psstatic <level.ps_static>  a level's static particles
//   NoolithParityDump allspawn <all.spawn>  the spawn graph's packets and the patrol paths
//   NoolithParityDump mesh <seed>         a made-up mesh through tangents, appending, merging
//                                         and the .nmesh and .glb writers
//   NoolithParityDump shaders <file>      how each shader named in a file (one a line) blends
//   NoolithParityDump ogf <file.ogf>      a model: what it is, its mesh as .nmesh, its bones'
//                                         physics
//   NoolithParityDump motions <file>      the motions of an .omf or .ogf, and their .nanim
//   NoolithParityDump details <level.details>  the detail objects, every slot and the grass
//                                         the game would put in it
//   NoolithParityDump dds <file.dds>      a texture: what it is, its mips, the CRC of its pixels
//                                         and of its .ntex, the role its path gives it
//   NoolithParityDump thm <file.thm>      a texture's parameters
//   NoolithParityDump texture <seed>      made-up DDS and THM files (every layout, cube maps,
//                                         volumes, cut-off and broken ones) through the same
//   NoolithParityDump enhance <file.dds>  a texture through the enhancer with the usual settings:
//                                         what comes out, and what its .ntex decodes to
//   NoolithParityDump enhancer <seed>     made-up images of every format through the enhancer
//                                         with the settings varied (and a made-up graphics
//                                         card), and their .ntex, whole and damaged, decoded
//   NoolithParityDump vfs <install>       what the install is, its archives in mount order, and
//                                         every file of its virtual file system: where it comes
//                                         from and the CRC of what reading it gives
//   NoolithParityDump texconv <seed>      a made-up install (loose .dds, .thm and textures.ltx
//                                         files) through the texture conversion: everything,
//                                         some of it again on top, without the enhancer, and
//                                         onto an index that is already there. The report,
//                                         every file written and the index each time
//   NoolithParityDump textures <install>  an install's textures converted: the same
//   NoolithParityDump level <seed>        a made-up install with a made-up level (vertex buffers of
//                                         every layout, visuals of every kind, trees, sliding
//                                         windows, collision, lights, and faults in each) read
//                                         and written: what was read, every file written, and
//                                         level.json
//   NoolithParityDump levels <install>    every level of an install read and written: the same,
//                                         without the text of level.json
//   NoolithParityDump levelai <level.ai>  a level's AI graph: its vertices, and what it answers
//                                         to made-up questions (the vertex at a position and
//                                         near it, heights, distances, ways between vertices)
//   NoolithParityDump gct <level.gct>     a level's cross table
//   NoolithParityDump gamegraph <file>    the game graph (game.graph, or chunk 4 of an
//                                         all.spawn): levels, vertices, edges, death points,
//                                         cross tables, and ways between vertices
//   NoolithParityDump aigraphs <folder>   the graphs of a converted game's folder as the game
//                                         asks for them: each level's graph, cross table and
//                                         id, and the game vertex at made-up positions
//   NoolithParityDump aigraph <seed>      made-up level graphs of every version, cross tables
//                                         and a game graph, whole and damaged, through all of
//                                         the above
//   NoolithParityDump weathers <folder>   a game folder's weathers: every weather's hours, the
//                                         blend through a day and a half of each, the dynamic
//                                         weather's chances, the ambient sets, the game clock
//   NoolithParityDump weather <seed>      times, directions and the sun at made-up moments, and
//                                         a made-up config folder (Call of Pripyat's style or
//                                         the older games') through the above
//   NoolithParityDump planner <seed>      a made-up action planner (properties, some of them
//                                         changing or failing, actions with their costs) through
//                                         thirty steps: updates, the world and the goal changing,
//                                         actions and evaluators added and removed. The plan,
//                                         what runs, and everything asked on the way
//   NoolithParityDump particles <particles.xr>  a particle library: every effect and group as
//                                         read, and each played for 36 frames of uneven length
//                                         (moved, stopped, some started again) over a floor to
//                                         collide with: a CRC over every particle of every frame
//   NoolithParityDump particle <seed>     hashes, colours and noise, then a made-up particles.xr
//                                         (actions of every kind over domains of every kind,
//                                         groups with children, faults) through the same
//   NoolithParityDump particlesgpu <particles.xr>  the records the graphics card simulates a
//                                         library from: its tables, a player built for every
//                                         group and effect (some freed on the way), commands,
//                                         and a made-up piece of level with rays into it
//   NoolithParityDump particlegpu <seed>  ranges taken and given back, pool sizes, then the
//                                         same for a made-up particles.xr
//   NoolithParityDump convert <seed>      a made-up install (textures, models, skeletons with
//                                         their physics, motions, a level, text in both
//                                         encodings, files to copy, and faults in each)
//                                         converted: everything, some steps for some files on
//                                         top, a level by name, into an empty folder, onto
//                                         manifests of every kind, and after the install
//                                         changes. Each time the report, every file written,
//                                         the indexes, the manifest and what it is taken for
//   NoolithParityDump conversion <install>  an install converted but for its textures and
//                                         levels, then a few textures and one level: the same
//   NoolithParityDump items <folder>      a game folder's system.ltx: every section that is an
//                                         item, with all it is read as
//   NoolithParityDump trades <folder>     a game folder's trade lists (trade*.ltx): every
//                                         section as a trader's buying, selling and showing
//                                         terms, and prices at made-up attitudes and wear
//   NoolithParityDump upgrades <folder>   a game folder's upgradable items: each one's tree,
//                                         then upgrades installed one after another under both
//                                         games' rules, with what they add to its settings
//   NoolithParityDump detectors <folder>  a game folder's detectors and artefacts, and each
//                                         detector carried for 40 frames among the artefacts
//   NoolithParityDump item|trade|upgrade|detector <seed>  the same over made-up configs
//   NoolithParityDump combats <folder>    a game folder's immunities, bone damage scales, bone
//                                         armour, outfits and everything alive: each as read,
//                                         then put through made-up hits and the game's time
//                                         (with the game's random numbers from a seed)
//   NoolithParityDump combat <seed>       the same over a made-up config
//   NoolithParityDump zones <spawn file>  every object of a spawn file: its state as an A-Life
//                                         object with its shapes, and as a zone of each of the
//                                         four server classes
//   NoolithParityDump zone <seed>         six made-up states, each written as its classes write
//                                         it for a packet version on one side of a change of
//                                         the format (or cut short, or noise), read the same way
//   NoolithParityDump walks <level.ai>    ten walks on a level's graph: from a vertex to one
//                                         some links away (or anywhere), the way found and its
//                                         corners, then step by step at a made-up speed
//   NoolithParityDump walk <seed>         the same on a made-up grid of cells (holes, links
//                                         missing, the ground at several heights)
//   NoolithParityDump shape <seed>        a made-up restrictor (placed and turned, spheres,
//                                         boxes scaled, sheared and flat) and 384 points with
//                                         a tolerance: which are inside
//   NoolithParityDump news <seed>         the actor's news through 40 made-up steps: added,
//                                         added later, the clock going on, taken by the HUD,
//                                         cleared
//   NoolithParityDump xml <file.xml>      an XML file as the UI reads it: its tree, what a
//                                         reader answers about it, and (under a configs folder)
//                                         loaded as the game does, with its includes, narrow
//                                         and wide
//   NoolithParityDump xmltext <seed>      made-up XML (attributes of every form, entities,
//                                         comments, CDATA, things left open) through the same
//   NoolithParityDump anomalies <folder>  a game folder's anomalies: each zone section's settings,
//                                         then the zone set up from a made-up spawn and run for
//                                         90 frames with made-up objects moving in and out of
//                                         it (hits, pulls, lifts, effects, artefacts), and what
//                                         the front end asks of it (lights, effector, power)
//   NoolithParityDump anomaly <seed>      the same over made-up zone sections (every class,
//                                         values of every shape, lines left out, no shapes)
//   NoolithParityDump weapons <folder>    a game folder's weapons: the ballistics, the actor's
//                                         accuracy, every cartridge and every weapon as read,
//                                         then each weapon in hand for 50 frames (the trigger,
//                                         fire modes, aiming, jams, the magazine) with its
//                                         shots, wear, spread and recoil, and some of its
//                                         bullets flown and stopped by made-up surfaces
//   NoolithParityDump weapon <seed>       the same over made-up cartridges, scopes and weapons
//   NoolithParityDump actors <folder>     a game folder's actor: a new game (the settings, the
//                                         character and its supplies), then 150 made-up doings
//                                         (items taken, moved, used, dropped, reloading,
//                                         shooting, hits, time going by, saved and read back)
//   NoolithParityDump actor <seed>        the same over a made-up game and character
//   NoolithParityDump world <seed>        a world's items through 80 made-up doings (levels,
//                                         items placed, dropped, taken, moved, the one to pick
//                                         up, saved and read back)
//   NoolithParityDump grenades <folder>   a game folder's grenades: each as read, its throw wound
//                                         up and let go, its blast on things around it and its
//                                         fragments
//   NoolithParityDump grenade <seed>      the same over made-up grenades
//   NoolithParityDump huds <folder>       a game folder's hands: their model and anchors, every
//                                         item's hud section, then the hands through 200
//                                         made-up doings and 150 more following an actor
//   NoolithParityDump hud <seed>          the same over made-up hud sections and items
//   NoolithParityDump characters <folder> a game folder's characters and profiles as read, who each
//                                         profile's choice falls on, the communities and their
//                                         relations
//   NoolithParityDump character <seed>    the same over made-up character files
//   NoolithParityDump dialogs <folder>    a game folder's info portions and dialogs as read (the
//                                         phrases from the file or the init function), then
//                                         made-up talks with scripts that answer by what they
//                                         are asked: who opens, what can be asked, what is said
//   NoolithParityDump dialog <seed>       the same over made-up info portion and dialog files
//   NoolithParityDump tasks <folder>      a game folder's task definitions as read (none in Call
//                                         of Pripyat), then tasks given, set, moved on the map
//                                         and updated among made-up info portions, functions
//                                         and times, with everything the host is asked and told
//   NoolithParityDump task <seed>         the same over a made-up task file
//   NoolithParityDump uicores <folder>    a game folder's UI resources at three screen sizes: the
//                                         fonts with their glyph tables and some texts' widths,
//                                         every texture description, every string of the
//                                         language translated, the colours, and made-up
//                                         scissors and quads
//   NoolithParityDump uicore <seed>       the same over made-up files
//   NoolithParityDump bindings <folder>   the keys and actions by every name, a game folder's
//                                         default_controls.ltx as bound, and 120 made-up bind
//                                         and unbind console lines
//   NoolithParityDump binding <seed>      the same over a made-up default_controls.ltx
//   NoolithParityDump window <seed>       a made-up tree of windows, statics, buttons and check
//                                         buttons through 150 made-up doings (the mouse, keys,
//                                         time, captures, options, windows moved): every
//                                         message, each frame's quads and each window's state
//   NoolithParityDump control <seed>      one of each control made from a made-up layout (scroll
//                                         bars and view, frames, progress bar, tabs, list, edit
//                                         and combo boxes, track bar, check, statics, buttons),
//                                         then 220 made-up doings: every message, each frame's
//                                         quads, the tree and each control's state
//   NoolithParityDump layouts <folder>    a game folder's UI layouts: every node under each
//                                         file's root and under those nodes, made into each of
//                                         fifteen kinds of control, with the tree it came to and
//                                         what it draws
//   NoolithParityDump uidialog <seed>     two holders, a dialog, a script dialog with callbacks
//                                         and hooks and two message boxes from made-up
//                                         templates, through 160 made-up doings
//   NoolithParityDump messageboxes <folder>  every template of a game folder's message_box.xml
//                                         as a dialog: its tree, what it draws, and Enter and
//                                         Escape pressed on it
//   NoolithParityDump keybindings <folder>  the Controls tab's list of a game folder (its
//                                         ui_mm_opt.xml, ui_keybinding.xml and default
//                                         bindings), then 150 made-up doings: keys clicked and
//                                         pressed, saved, undone
//   NoolithParityDump keybinding <seed>   the same over made-up files
//   NoolithParityDump dragdrops <folder>  the inventory lists of a game folder's layouts (the nodes
//                                         with cell_width): made, then 80 made-up doings with a
//                                         pool of items (put in, taken out, dragged, grouped)
//   NoolithParityDump dragdrop <seed>     the same over made-up layouts
//   NoolithParityDump messageswnds <folder>  the HUD's message list of a game folder
//                                         (messages_window.xml, maingame_pda_msg.xml) taking
//                                         made-up news, with time passing
//   NoolithParityDump messageswnd <seed>  the same over made-up files
//   NoolithParityDump mainhuds <folder>   the HUD of a game folder (its maingame.xml) over its
//                                         actor, through 150 made-up doings: items taken and
//                                         used, the condition changed, the weapon worked
//   NoolithParityDump mainhud <seed>      the same over a made-up layout and game
//   NoolithParityDump talkwnds <folder>   the talk window of a game folder (its talk.xml) over 30
//                                         talks of its dialogs: phrases clicked and picked by
//                                         number, the buttons, Escape, messages with icons
//   NoolithParityDump talkwnd <seed>      the same over a made-up layout and made-up dialogs
//   NoolithParityDump mainmenus <folder>  the main menu's sliding list of a game folder
//                                         (ui_mm_main.xml) under five states of the game, each
//                                         through 60 made-up doings, and the menu activated
//   NoolithParityDump mainmenu <seed>     the same over a made-up layout
//   NoolithParityDump sequences <folder>  every sequence of a game folder's game_tutorials.xml
//                                         played over a host that prints what it is asked (time
//                                         passing, keys, items skipped), then on a wide screen
//   NoolithParityDump sequence <seed>     the same over made-up sequences
//   NoolithParityDump pdas <folder>       the PDA of a game folder (pda*.xml, the maps of game.ltx
//                                         and the levels) over a made-up actor, through 200
//                                         made-up doings: tabs, the map moved and zoomed, tasks
//   NoolithParityDump pda <seed>          the same over made-up layouts and maps
//   NoolithParityDump actormenus <folder> the inventory of a game folder (actor_menu.xml, or Shadow of
//                                         Chernobyl's three files) over its items, with a body, a box and
//                                         a trader made up: items moved, used, dropped, sold and bought
//   NoolithParityDump actormenu <seed>    the same over made-up layouts and a made-up game
//   NoolithParityDump gameuis <folder>    the in-game UI of a game folder (the HUD, the inventory, the PDA,
//                                         the talk window, the messages) over its items: the game's keys,
//                                         the windows shown and hidden, a search, a trade, news, tasks,
//                                         the HUD's messages, the scope, time
//   NoolithParityDump gameui <seed>       the same over made-up layouts and a made-up game
//   NoolithParityDump ppe <file.ppe>      a post-process effector: its curves at times before,
//                                         through and past its length, whether it loads cut
//                                         short, and effectors playing it for 40 frames
//   NoolithParityDump envelope <seed>     a made-up envelope (keys of every shape, every way of
//                                         going on before and after them) at 121 times, and a
//                                         made-up .ppe through the same

#include "NoolithData/ActionPlanner.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Animation.h"
#include "NoolithData/Archive.h"
#include "NoolithData/Compression.h"
#include "NoolithData/Console.h"
#include "NoolithData/Conversion.h"
#include "NoolithData/Details.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/AllSpawn.h"
#include "NoolithData/Game/Characters.h"
#include "NoolithData/Game/Anomaly.h"
#include "NoolithData/Game/Combat.h"
#include "NoolithData/Game/Detector.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Game/Grenade.h"
#include "NoolithData/Game/Items.h"
#include "NoolithData/Game/LevelWalker.h"
#include "NoolithData/Game/News.h"
#include "NoolithData/Game/PlayerHud.h"
#include "NoolithData/Game/PostProcess.h"
#include "NoolithData/Game/ServerEntities.h"
#include "NoolithData/Game/Shapes.h"
#include "NoolithData/Game/Tasks.h"
#include "NoolithData/Game/Trade.h"
#include "NoolithData/Game/Upgrades.h"
#include "NoolithData/Game/Weapon.h"
#include "NoolithData/Game/World.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/GameMaterials.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Json.h"
#include "NoolithData/Level.h"
#include "NoolithData/LevelSpawn.h"
#include "NoolithData/LightAnimations.h"
#include "NoolithData/Mesh.h"
#include "NoolithData/Ogf.h"
#include "NoolithData/Particles.h"
#include "NoolithData/ParticlesGpu.h"
#include "NoolithData/Paths.h"
#include "NoolithData/SavedGame.h"
#include "NoolithData/Scheduler.h"
#include "NoolithData/Sound.h"
#include "NoolithData/SoundEnvironment.h"
#include "NoolithData/Text.h"
#include "NoolithData/Texture.h"
#include "NoolithData/TextureConversion.h"
#include "NoolithData/TextureEnhance.h"
#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiWindow.h"
#include "NoolithData/Ui/UiControls.h"
#include "NoolithData/Ui/UiXmlInit.h"
#include "NoolithData/Ui/UiDialog.h"
#include "NoolithData/Ui/UiKeyBinding.h"
#include "NoolithData/Ui/UiDragDrop.h"
#include "NoolithData/Ui/UiMessages.h"
#include "NoolithData/Ui/UiHud.h"
#include "NoolithData/Ui/UiTalk.h"
#include "NoolithData/Ui/UiMainMenu.h"
#include "NoolithData/Ui/UiSequencer.h"
#include "NoolithData/Ui/UiPda.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiXml.h"
#include "NoolithData/VirtualFileSystem.h"
#include "NoolithData/Weather.h"
#include "NoolithData/Video.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <cstdlib>
#include <exception>
#include <stdexcept>
#include <filesystem>
#include <fstream>
#include <functional>
#include <map>
#include <mutex>
#include <limits>
#include <set>
#include <utility>
#include <vector>
#include <string>

namespace
{
void Escape(const std::string& text, std::string& out)
{
    for (const char c : text)
    {
        if (c == '\r')
            out += "\\r";
        else if (c == '\n')
            out += "\\n";
        else if (c == '\\')
            out += "\\\\";
        else
            out += c;
    }
}

std::string DumpIni(const std::string& path)
{
    const noolith::Ini ini = noolith::LoadIniFile(path);
    std::string out = "sections " + std::to_string(ini.SectionCount()) + "\n";
    for (const auto& section : ini.Sections())
    {
        out += '[';
        Escape(section->name, out);
        out += "] " + std::to_string(section->data.size()) + "\n";
        for (const noolith::Ini::Item& item : section->data)
        {
            Escape(item.name, out);
            if (item.hasValue)
            {
                out += '=';
                Escape(item.value, out);
            }
            out += '\n';
        }
    }
    return out;
}
std::string DumpArchive(const std::string& path)
{
    std::string out;
    try
    {
        const noolith::Archive archive(path);
        out += std::string("encoding ") + noolith::ToString(archive.Encoding()) + "\n";
        out += "header ";
        Escape(archive.HeaderText(), out);
        out += "\nentry_point ";
        Escape(archive.EntryPoint(), out);
        out += std::string("\nauto_load ") + (archive.AutoLoad() ? "1" : "0") + "\n";
        out += "entries " + std::to_string(archive.Entries().size()) + "\n";
        char line[96];
        for (const noolith::ArchiveEntry& entry : archive.Entries())
        {
            Escape(entry.name, out);
            std::snprintf(line, sizeof(line), "\t%u\t%u\t%08x\t%u\t", entry.sizeReal, entry.sizeCompressed, entry.crc, entry.offset);
            out += line;
            try
            {
                bool matches = false;
                const noolith::Bytes data = archive.Read(entry, &matches);
                std::snprintf(line, sizeof(line), "%08x %d\n", noolith::Crc32(data.data(), data.size()), matches ? 1 : 0);
                out += line;
            }
            catch (const std::exception&)
            {
                out += "unreadable\n";
            }
        }
    }
    catch (const std::exception&)
    {
        out += "cannot be opened\n";
    }
    return out;
}
std::string Crc(const std::string& text)
{
    char line[16];
    std::snprintf(line, sizeof(line), "%08x", noolith::Crc32(reinterpret_cast<const std::uint8_t*>(text.data()), text.size()));
    return line;
}

std::string DumpText(const std::string& path)
{
    using namespace noolith;
    const std::string raw = ReadTextFile(PathFromUtf8(path));
    const std::string utf8 = ToUtf8(raw);
    const std::string cp1251 = Utf8ToCp1251(utf8);
    std::string out = std::string("valid ") + (IsValidUtf8(raw) ? "1" : "0") + "\n";
    out += "utf8 " + std::to_string(utf8.size()) + " " + Crc(utf8) + "\n";
    out += "cp1251 " + std::to_string(cp1251.size()) + " " + Crc(cp1251) + "\n";
    out += "back " + Crc(Cp1251ToUtf8(cp1251)) + "\n";
    out += "escaped " + Crc(JsonEscape(utf8)) + "\n";
    const Ltx ltx(utf8);
    out += "sections " + std::to_string(ltx.Sections().size()) + "\n";
    for (const auto& [name, section] : ltx.Sections())
    {
        out += '[';
        Escape(name, out);
        out += "] " + std::to_string(section.size()) + "\n";
        for (const auto& [key, value] : section)
        {
            Escape(key, out);
            out += '=';
            Escape(value, out);
            out += '\n';
        }
    }
    return out;
}

void DumpJsonValue(const noolith::JsonValue& value, int depth, std::string& out)
{
    using Type = noolith::JsonValue::Type;
    out.append(static_cast<std::size_t>(depth), ' ');
    out += std::to_string(value.begin) + "-" + std::to_string(value.end) + " ";
    switch (value.type)
    {
    case Type::Null: out += "null\n"; break;
    case Type::Bool: out += value.boolean ? "true\n" : "false\n"; break;
    case Type::Number:
    {
        std::uint64_t bits;
        std::memcpy(&bits, &value.number, sizeof bits);
        char line[32];
        std::snprintf(line, sizeof(line), "number %016llx\n", static_cast<unsigned long long>(bits));
        out += line;
        break;
    }
    case Type::String:
        out += "string ";
        Escape(value.string, out);
        out += '\n';
        break;
    case Type::Array:
        out += "array " + std::to_string(value.array.size()) + "\n";
        for (const noolith::JsonValue& item : value.array)
            DumpJsonValue(item, depth + 1, out);
        break;
    case Type::Object:
        out += "object " + std::to_string(value.object.size()) + "\n";
        for (const noolith::JsonMember& member : value.object)
        {
            out.append(static_cast<std::size_t>(depth + 1), ' ');
            Escape(member.name, out);
            out += ":\n";
            DumpJsonValue(member.value, depth + 2, out);
        }
        break;
    }
}

std::string DumpJson(const std::string& path)
{
    const auto root = noolith::ParseJson(noolith::ReadTextFile(noolith::PathFromUtf8(path)));
    if (!root)
        return "not JSON\n";
    std::string out;
    DumpJsonValue(*root, 0, out);
    return out;
}

std::string DumpConsole(const std::string& path)
{
    noolith::Console console;
    std::string out;
    console.onChanged = [&out](const std::string& name) { out += "changed " + name + "\n"; };
    console.LoadText(noolith::ReadTextFile(noolith::PathFromUtf8(path)));
    out += console.SaveText();
    char line[256];
    for (const auto& [name, variable] : console.Variables())
    {
        float fmin = 0, fmax = 0;
        int imin = 0, imax = 0;
        const float f = console.GetFloat(name, &fmin, &fmax);
        const int i = console.GetInt(name, &imin, &imax);
        std::snprintf(line, sizeof(line), " %d %g %g %g %d %d %d %d %d\n", static_cast<int>(variable.type), static_cast<double>(f),
            static_cast<double>(fmin), static_cast<double>(fmax), i, imin, imax, console.GetBool(name) ? 1 : 0, console.GetTokenId(name));
        out += name + line;
    }
    return out;
}

std::string DumpScheduler(const std::string& seedText)
{
    using noolith::ObjectScheduler;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    struct Object
    {
        std::uint32_t tMin, tMax;
        float scale;
    };
    std::vector<Object> kinds;
    for (int i = 0; i < 40; ++i)
    {
        Object o;
        o.tMin = 20 + next() % 200;
        o.tMax = 100 + next() % 2000;
        o.scale = static_cast<float>(next() % 1000) / 400.0f;
        kinds.push_back(o);
    }
    std::vector<bool> alive(40, true);
    ObjectScheduler scheduler;
    double fakeClock = 0.0;
    scheduler.clock = [&fakeClock] { return fakeClock; };
    for (std::uint32_t id = 0; id < 40; ++id)
        scheduler.Register(id, 0);
    std::string out;
    char line[96];
    std::uint32_t time = 0;
    auto query = [&](std::uint32_t id, ObjectScheduler::Scheduled& scheduled) {
        if (!alive[id])
            return false;
        const Object& o = kinds[id % 40];
        scheduled.tMin = o.tMin;
        scheduled.tMax = o.tMax;
        scheduled.scale = o.scale;
        return true;
    };
    auto update = [&](std::uint32_t id, std::uint32_t dt) {
        std::snprintf(line, sizeof(line), "%u %u %u\n", time, id, dt);
        out += line;
        fakeClock += static_cast<double>(next() % 5) * 0.75;
        switch (next() % 16)
        {
        case 0: scheduler.Unregister(id); break;
        case 1: scheduler.Unregister((id + 1) % static_cast<std::uint32_t>(alive.size())); break;
        case 2:
            alive.push_back(true);
            scheduler.Register(static_cast<std::uint32_t>(alive.size() - 1), time);
            break;
        case 3: alive[(id + 7) % alive.size()] = false; break;
        default: break;
        }
    };
    for (int frame = 1; frame <= 400; ++frame)
    {
        time = static_cast<std::uint32_t>(frame) * 16;
        const std::uint32_t updated = scheduler.Update(time, query, update);
        const float load = scheduler.Load();
        std::uint32_t bits;
        std::memcpy(&bits, &load, sizeof bits);
        std::snprintf(line, sizeof(line), "frame %u: %u updated, %u queued, load %08x\n", time, updated, static_cast<unsigned>(scheduler.Count()), bits);
        out += line;
    }
    return out;
}

std::string DumpSave(const std::string& path)
{
    noolith::SavedGame save;
    if (!save.Read(noolith::PathFromUtf8(path)))
        return "not a saved game\n";
    return save.ToJson();
}

// A file's bytes (empty if it can't be read).
noolith::Bytes ReadBytes(const std::string& path)
{
    const std::string text = noolith::ReadTextFile(noolith::PathFromUtf8(path));
    return noolith::Bytes(text.begin(), text.end());
}

// A float as its bits, so the two programs agree to the last one.
std::string Bits(float value)
{
    std::uint32_t bits;
    std::memcpy(&bits, &value, sizeof bits);
    char text[16];
    std::snprintf(text, sizeof(text), "%08x", bits);
    return text;
}

std::string DumpLanims(const std::string& path)
{
    noolith::LightAnimationLibrary library;
    if (!library.Load(ReadBytes(path)))
        return "not light animations\n";
    std::string out = "items " + std::to_string(library.Items().size()) + "\n";
    char line[64];
    for (const noolith::LightAnimation& item : library.Items())
    {
        Escape(item.name, out);
        out += " " + Bits(item.fps) + " " + std::to_string(item.frameCount) + " " + std::to_string(item.keys.size()) + "\n";
        for (const auto& [frame, color] : item.keys)
        {
            std::snprintf(line, sizeof(line), " %d %08x\n", frame, color);
            out += line;
        }
        out += " at";
        for (int step = -2; step < 40; ++step)
        {
            std::snprintf(line, sizeof(line), " %08x", item.Calculate(static_cast<float>(step) * 0.37f));
            out += line;
        }
        float rgba[4];
        item.Color(1.5f, rgba);
        out += "\n color " + Bits(rgba[0]) + " " + Bits(rgba[1]) + " " + Bits(rgba[2]) + " " + Bits(rgba[3]) + "\n";
    }
    return out;
}

std::string DumpGameMaterials(const std::string& path)
{
    noolith::GameMaterialLibrary library;
    std::string out;
    try
    {
        library.Load(ReadBytes(path));
    }
    catch (const std::exception& e)
    {
        out += std::string("error ") + e.what() + "\n";
    }
    out += "materials " + std::to_string(library.Materials().size()) + "\n";
    for (const noolith::GameMaterial& m : library.Materials())
    {
        out += std::to_string(m.id) + " ";
        Escape(m.name, out);
        char flags[16];
        std::snprintf(flags, sizeof(flags), " %08x", m.flags);
        out += flags;
        for (const float f : {m.friction, m.damping, m.flotation, m.soundOcclusion, m.shootFactor, m.bounceDamageFactor, m.visTransparency, m.injuriousSpeed, m.densityFactor})
            out += " " + Bits(f);
        out += " " + std::to_string(library.IndexOf(m.name)) + " " + std::to_string(library.IndexOfId(m.id)) + "\n";
    }
    out += "pairs " + std::to_string(library.Pairs().size()) + "\n";
    for (const noolith::GameMaterialPair& p : library.Pairs())
    {
        out += std::to_string(p.mtl0) + " " + std::to_string(p.mtl1) + "\n";
        for (const auto* list : {&p.stepSounds, &p.breakingSounds, &p.collideSounds, &p.collideParticles, &p.collideMarks})
        {
            out += " " + std::to_string(list->size()) + ":";
            for (const std::string& item : *list)
            {
                out += " ";
                Escape(item, out);
            }
            out += "\n";
        }
    }
    const int count = static_cast<int>(library.Materials().size());
    for (int a = 0; a < count; ++a)
    {
        out += "table";
        for (int b = 0; b < count; ++b)
        {
            const noolith::GameMaterialPair* pair = library.Pair(a, b);
            out += " " + (pair ? std::to_string(pair - library.Pairs().data()) : std::string("-"));
        }
        out += "\n";
    }
    return out;
}

std::string DumpSoundEnvironments(const std::string& path)
{
    noolith::SoundEnvironmentLibrary library;
    std::string out;
    try
    {
        library.Load(ReadBytes(path));
    }
    catch (const std::exception& e)
    {
        out += std::string("error ") + e.what() + "\n";
    }
    out += "environments " + std::to_string(library.Environments().size()) + "\n";
    for (const noolith::SoundEnvironment& e : library.Environments())
    {
        Escape(e.name, out);
        out += " " + std::to_string(library.IndexOf(e.name));
        for (const float f : {e.room, e.roomHF, e.roomRolloffFactor, e.decayTime, e.decayHFRatio, e.reflections, e.reflectionsDelay, e.reverb,
                 e.reverbDelay, e.environmentSize, e.environmentDiffusion, e.airAbsorptionHF})
            out += " " + Bits(f);
        const noolith::ReverbSettings r = noolith::ToReverb(e);
        out += std::string("\n reverb ") + (r.silent ? "1" : "0");
        for (const float f : {r.density, r.diffusion, r.gain, r.gainHF, r.decayTime, r.decayHFRatio, r.reflectionsGain, r.reflectionsDelay, r.lateGain,
                 r.lateDelay, r.airAbsorptionGainHF, r.roomRolloffFactor})
            out += " " + Bits(f);
        out += "\n";
    }
    return out;
}

std::string DumpSoundEnvironmentGeometry(const std::string& path, const std::string& libraryPath)
{
    noolith::SoundEnvironmentLibrary library;
    noolith::SoundEnvironmentGeometry geometry;
    std::string out;
    try
    {
        library.Load(ReadBytes(libraryPath));
        geometry.Load(ReadBytes(path), library);
    }
    catch (const std::exception& e)
    {
        out += std::string("error ") + e.what() + "\n";
    }
    out += "triangles " + std::to_string(geometry.TriangleCount()) + (geometry.Empty() ? " empty\n" : "\n");
    // Points over a box of -50..250 m around the origin, from a fixed sequence.
    std::uint32_t state = 12345;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return static_cast<float>(state >> 8) / 16777216.0f;
    };
    for (int i = 0; i < 4000; ++i)
    {
        const float p[3] = {next() * 30000.0f - 5000.0f, next() * 30000.0f - 5000.0f, next() * 6000.0f - 1000.0f};
        out += std::to_string(geometry.Query(p)) + ((i % 40 == 39) ? "\n" : " ");
    }
    return out;
}

std::string DumpOggParams(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    std::string out;
    try
    {
        const VirtualFileSystem vfs(*install);
        for (const auto& [path, file] : vfs.Files())
        {
            if (path.size() < 4 || path.compare(path.size() - 4, 4, ".ogg") != 0)
                continue;
            const SoundParams params = ReadOggParams(vfs.Read(file));
            Escape(path, out);
            out += std::string(" ") + (params.fromFile ? "1 " : "0 ") + Bits(params.minDist) + " " + Bits(params.maxDist) + " " + Bits(params.baseVolume) +
                   " " + std::to_string(params.gameType) + " " + Bits(params.maxAIDist) + "\n";
        }
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    return out;
}

// Every .ogg of an install decoded: channels, sample rate, how many samples and their CRC, or
// why it can't be decoded.
std::string DumpSounds(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    std::string out;
    try
    {
        const VirtualFileSystem vfs(*install);
        for (const auto& [path, file] : vfs.Files())
        {
            if (path.size() < 4 || path.compare(path.size() - 4, 4, ".ogg") != 0)
                continue;
            DecodedSound sound;
            std::string error;
            Escape(path, out);
            if (!DecodeOgg(vfs.Read(file), sound, &error))
            {
                out += " error " + error + "\n";
                continue;
            }
            // (The samples as the bytes of a little-endian file.)
            Bytes bytes;
            bytes.reserve(sound.samples.size() * 2);
            for (const std::int16_t sample : sound.samples)
            {
                bytes.push_back(static_cast<std::uint8_t>(static_cast<std::uint16_t>(sample) & 0xFF));
                bytes.push_back(static_cast<std::uint8_t>(static_cast<std::uint16_t>(sample) >> 8));
            }
            char text[96];
            std::snprintf(text, sizeof(text), " %d %d %u:%08x\n", sound.channels, sound.sampleRate, static_cast<unsigned>(sound.samples.size()),
                          Crc32(bytes.data(), bytes.size()));
            out += text;
        }
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    return out;
}

std::string CrcOf(const noolith::Bytes& data)
{
    char text[32];
    std::snprintf(text, sizeof(text), "%u:%08x", static_cast<unsigned>(data.size()), noolith::Crc32(data.data(), data.size()));
    return text;
}

// A video (.ogm, or any Ogg file with a Theora stream): what it is, the picture at each step of
// a play through and a little into the second, at times out of order and held at the end, then
// with the video as its own alpha; and the same file damaged in six ways (bits flipped, cut
// short, a stretch zeroed or taken out), opened and played at made-up times.
std::string DumpVideo(const std::string& path)
{
    using namespace noolith;
    std::string out;
    const Bytes original = ReadBytes(path);
    char text[160];
    const auto describe = [&](const TheoraVideo& video) {
        const double fps = video.Fps();
        std::uint64_t fpsBits;
        std::memcpy(&fpsBits, &fps, sizeof fpsBits);
        std::snprintf(text, sizeof(text), "size %d %d surface %d %d fps %016llx duration %u\n", video.Width(), video.Height(), video.SurfaceWidth(),
                      video.SurfaceHeight(), static_cast<unsigned long long>(fpsBits), video.DurationMs());
        out += text;
    };
    const auto step = [&](TheoraVideo& video, std::uint32_t time, bool loop) {
        const bool changed = video.Update(time, loop);
        std::snprintf(text, sizeof(text), "at %u %d %d", time, loop ? 1 : 0, changed ? 1 : 0);
        out += text;
        if (changed)
            out += " " + CrcOf(video.Bgra());
        out += "\n";
    };
    {
        TheoraVideo video;
        std::string error;
        if (!video.Open(original, &error))
        {
            out += "error " + error + "\n";
        }
        else
        {
            out += "opened " + CrcOf(video.Bgra()) + "\n";
            describe(video);
            const std::uint32_t duration = video.DurationMs();
            // A play through and a little into the second: every 40 ms, or as many times that
            // as keeps it to 600 steps.
            std::uint32_t stepMs = 40;
            while ((duration + 400) / stepMs > 600)
                stepMs *= 2;
            for (std::uint32_t t = 0; t <= duration + 400; t += stepMs)
                step(video, t, true);
            // Out of order, and held at the end.
            step(video, duration / 2, true);
            step(video, duration / 4, false);
            step(video, duration * 3, false);
            step(video, 0, false);
            step(video, duration, true);
            // Its own alpha.
            out += std::string("alpha ") + (video.OpenAlpha(original) ? "1" : "0");
            out += " " + CrcOf(video.Bgra()) + "\n";
            step(video, duration / 3, true);
            step(video, duration / 5, true);
        }
    }
    std::uint32_t state = static_cast<std::uint32_t>(original.size()) * 2654435761u + 1u;
    const auto next = [&state]() {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    for (int variant = 0; variant < 6 && !original.empty(); ++variant)
    {
        Bytes bytes = original;
        const std::uint32_t size = static_cast<std::uint32_t>(bytes.size());
        const std::uint32_t kind = next() % 4;
        if (kind == 0)
        {
            std::uint32_t count = next() % 8;
            count += 1;
            for (std::uint32_t i = 0; i < count; ++i)
            {
                const std::uint32_t at = next() % size;
                const std::uint32_t bit = next() % 8;
                bytes[at] = static_cast<std::uint8_t>(bytes[at] ^ (1u << bit));
            }
        }
        else if (kind == 1)
        {
            const std::uint32_t to = next() % size;
            bytes.resize(to);
        }
        else
        {
            const std::uint32_t at = next() % size;
            std::uint32_t length = next() % 20000;
            if (length > size - at)
                length = size - at;
            if (kind == 2)
                std::fill(bytes.begin() + at, bytes.begin() + at + length, std::uint8_t{0});
            else
                bytes.erase(bytes.begin() + at, bytes.begin() + at + length);
        }
        TheoraVideo video;
        std::string error;
        std::snprintf(text, sizeof(text), "damaged %d %u", variant, kind);
        out += text;
        if (!video.Open(bytes, &error))
        {
            out += " error " + error + "\n";
            continue;
        }
        out += " " + CrcOf(video.Bgra()) + "\n";
        describe(video);
        for (int i = 0; i < 10; ++i)
        {
            const std::uint32_t time = next() % (video.DurationMs() + 500);
            const bool loop = (next() & 1) != 0;
            step(video, time, loop);
        }
        // The whole video as the damaged one's alpha.
        out += std::string("alpha ") + (video.OpenAlpha(original) ? "1" : "0");
        out += " " + CrcOf(video.Bgra()) + "\n";
        const std::uint32_t time = next() % (video.DurationMs() + 500);
        step(video, time, true);
    }
    return out;
}

std::string DumpLevelSpawn(const std::string& path)
{
    const std::vector<noolith::SpawnObject> objects = noolith::ReadLevelSpawn(ReadBytes(path));
    std::string out = "objects " + std::to_string(objects.size()) + "\n";
    for (const noolith::SpawnObject& o : objects)
    {
        Escape(o.section, out);
        out += " ";
        Escape(o.name, out);
        out += " " + std::to_string(o.version) + " " + std::to_string(o.id) + " " + std::to_string(o.parent);
        for (const float f : o.position)
            out += " " + Bits(f);
        for (const float f : o.angles)
            out += " " + Bits(f);
        out += "\n ";
        for (const float f : o.transform)
            out += " " + Bits(f);
        out += "\n  state " + CrcOf(o.state) + " strings " + std::to_string(o.strings.size());
        for (const std::string& text : o.strings)
        {
            out += " |";
            Escape(text, out);
        }
        out += "\n";
    }
    return out;
}

std::string DumpStaticParticles(const std::string& path)
{
    const std::vector<noolith::StaticParticle> particles = noolith::ReadStaticParticles(ReadBytes(path));
    std::string out = "particles " + std::to_string(particles.size()) + "\n";
    for (const noolith::StaticParticle& p : particles)
    {
        Escape(p.effect, out);
        for (const float f : p.transform)
            out += " " + Bits(f);
        out += "\n";
    }
    return out;
}

std::string DumpAllSpawn(const std::string& path)
{
    using namespace noolith::game;
    AllSpawn spawn;
    if (!spawn.Read(ReadBytes(path)))
        return "not a spawn file\n";
    const AllSpawn::Header& h = spawn.GetHeader();
    std::string out = "version " + std::to_string(h.version) + " spawns " + std::to_string(h.spawnCount) + " levels " + std::to_string(h.levelCount) + " guids " +
                      CrcOf(noolith::Bytes(h.guid, h.guid + 16)) + " " + CrcOf(noolith::Bytes(h.graphGuid, h.graphGuid + 16)) + "\n";
    out += "graph " + CrcOf(spawn.GameGraph()) + " artefacts " + CrcOf(spawn.ArtefactSpawns()) + "\nspawns " + std::to_string(spawn.Spawns().size()) + "\n";
    for (const AllSpawn::Spawn& s : spawn.Spawns())
    {
        const SpawnEntity& e = s.entity;
        out += std::to_string(s.id) + " ";
        Escape(e.section, out);
        out += " ";
        Escape(e.name, out);
        for (const unsigned v : {unsigned(e.gameId), unsigned(e.rp), unsigned(e.respawnTime), unsigned(e.id), unsigned(e.parent), unsigned(e.phantom), unsigned(e.flags),
                 unsigned(e.version), unsigned(e.gameType), unsigned(e.scriptVersion), unsigned(e.spawnId)})
            out += " " + std::to_string(v);
        for (const float f : e.position)
            out += " " + Bits(f);
        for (const float f : e.angles)
            out += " " + Bits(f);
        out += " " + CrcOf(e.clientData) + " " + CrcOf(e.state) + " " + CrcOf(e.update) + " " + std::to_string(spawn.Find(s.id) == &s ? 1 : 0);
        for (const auto& child : s.children)
            out += " " + std::to_string(child.first) + "*" + Bits(child.second);
        out += "\n";
    }
    out += "roots";
    for (const std::uint16_t id : spawn.Roots())
        out += " " + std::to_string(id);
    std::uint32_t state = 4242;
    auto random = [&state](float sum) {
        state = state * 1664525u + 1013904223u;
        return sum * (static_cast<float>(state >> 8) / 16777216.0f);
    };
    out += "\nnew game";
    for (const std::uint16_t id : spawn.NewGameSpawns(random))
        out += " " + std::to_string(id);
    out += "\npatrols " + std::to_string(spawn.Patrols().size()) + "\n";
    for (const auto& [name, p] : spawn.Patrols())
    {
        Escape(name, out);
        out += " " + std::to_string(p.points.size()) + " " + std::to_string(p.links.size()) + "\n";
        for (const PatrolPoint& point : p.points)
        {
            out += " ";
            Escape(point.name, out);
            out += " " + Bits(point.position[0]) + " " + Bits(point.position[1]) + " " + Bits(point.position[2]) + " " + std::to_string(point.flags) + " " +
                   std::to_string(point.levelVertex) + " " + std::to_string(point.gameVertex) + "\n";
        }
        for (const PatrolPath::Link& link : p.links)
            out += "  " + std::to_string(link.from) + ">" + std::to_string(link.to) + " " + Bits(link.weight) + "\n";
    }
    return out;
}

std::string DumpMesh(const std::string& seedText)
{
    using namespace noolith;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto unit = [&next] { return static_cast<float>(next() % 2001) / 1000.0f - 1.0f; };
    static const char* const shaders[] = {"models\\model", "def_shaders\\def_aref", "glass", "effects\\glow", "mod\\thing"};
    auto make = [&](bool skinned) {
        Mesh mesh;
        const std::uint32_t vertices = 3 + next() % 40;
        for (std::uint32_t i = 0; i < vertices; ++i)
        {
            NmeshVertex v{};
            for (int k = 0; k < 3; ++k)
                v.position[k] = unit() * 500.0f;
            float n[3] = {unit(), unit(), unit()};
            const float length = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
            for (int k = 0; k < 3; ++k)
                v.normal[k] = length > 0.001f ? n[k] / length : (k == 2 ? 1.0f : 0.0f);
            v.uv0[0] = unit() * 4.0f;
            v.uv0[1] = unit() * 4.0f;
            v.uv1[0] = v.uv0[0];
            v.uv1[1] = v.uv0[1];
            for (int k = 0; k < 4; ++k)
                v.color[k] = static_cast<std::uint8_t>(next());
            mesh.vertices.push_back(v);
            if (skinned)
                mesh.skin.push_back(NmeshSkin{{static_cast<std::uint16_t>(next() % 8), 1, 0, 0}, {200, 55, 0, 0}});
        }
        const std::uint32_t sections = 1 + next() % 3;
        for (std::uint32_t s = 0; s < sections; ++s)
        {
            const std::uint32_t first = static_cast<std::uint32_t>(mesh.indices.size());
            const std::uint32_t triangles = 1 + next() % 12;
            for (std::uint32_t t = 0; t < triangles * 3; ++t)
                mesh.indices.push_back(next() % vertices);
            MeshMaterial m;
            m.shader = shaders[next() % 5];
            m.textures = std::string("textures/t") + std::to_string(next() % 3) + ",levels/x/lmap#1";
            m.blend = BlendModeFromShader(m.shader);
            m.flags = next() % 2;
            mesh.sections.push_back({first, triangles * 3, mesh.AddMaterial(m)});
        }
        if (skinned)
        {
            MeshBone bone;
            bone.name = "root";
            bone.position[1] = 5.0f;
            mesh.bones.push_back(bone);
        }
        mesh.flags = next() % 2 ? static_cast<std::uint32_t>(NmeshFlagVertexColor) : 0u;
        return mesh;
    };
    Mesh mesh = make(false);
    std::string out;
    auto report = [&out](const char* what, const Mesh& m) {
        float mn[3], mx[3];
        ComputeBounds(m, mn, mx);
        out += std::string(what) + " " + std::to_string(m.vertices.size()) + " " + std::to_string(m.TriangleCount()) + " " + std::to_string(m.sections.size()) + " " +
               std::to_string(m.materials.size()) + " nmesh " + CrcOf(WriteNmesh(m)) + " glb " + CrcOf(WriteGlb(m)) + " bounds " + Bits(mn[0]) + " " + Bits(mx[2]) + "\n";
    };
    report("made", mesh);
    ComputeTangents(mesh);
    report("tangents", mesh);
    mesh.Append(make(false));
    mesh.Append(make(true));
    mesh.Append(make(false));
    report("appended", mesh);
    mesh.MergeSections();
    ComputeTangents(mesh);
    report("merged", mesh);
    report("empty", Mesh());
    return out;
}

std::string DumpShaders(const std::string& path)
{
    const std::string text = noolith::ReadTextFile(noolith::PathFromUtf8(path));
    std::string out;
    std::size_t start = 0;
    while (start < text.size())
    {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos)
            end = text.size();
        const std::string name = text.substr(start, end - start);
        start = end + 1;
        const noolith::ShaderBlend blend = noolith::ShaderBlendFromShader(name);
        Escape(name, out);
        out += " " + std::to_string(static_cast<unsigned>(blend.blend)) + " " + std::to_string(blend.flags) + "\n";
    }
    return out;
}

std::string DumpOgf(const std::string& path)
{
    using namespace noolith;
    const Bytes file = ReadBytes(path);
    std::string out;
    try
    {
        OgfModelInfo info;
        const Mesh mesh = ReadOgf(file, &info);
        out += "type " + std::to_string(static_cast<unsigned>(info.type)) + " parts " + std::to_string(info.parts) + (info.skeleton ? " skeleton" : "") + " refs ";
        Escape(info.motionRefs, out);
        out += " userdata " + Crc(info.userData) + "\n";
        out += "mesh " + std::to_string(mesh.vertices.size()) + " " + std::to_string(mesh.TriangleCount()) + " " + std::to_string(mesh.sections.size()) + " " +
               std::to_string(mesh.bones.size()) + " " + std::to_string(mesh.skin.size()) + " nmesh " + CrcOf(WriteNmesh(mesh)) + "\n";
        for (const MeshMaterial& m : mesh.materials)
        {
            out += " ";
            Escape(m.shader, out);
            out += " ";
            Escape(m.textures, out);
            out += " " + std::to_string(static_cast<unsigned>(m.blend)) + " " + std::to_string(m.flags) + "\n";
        }
    }
    catch (const std::exception& e)
    {
        out += std::string("error ") + e.what() + "\n";
    }
    try
    {
        const std::vector<BonePhysics> physics = ReadOgfPhysics(file);
        out += "physics " + std::to_string(physics.size()) + "\n";
        for (const BonePhysics& b : physics)
        {
            Escape(b.name, out);
            out += " <";
            Escape(b.parent, out);
            out += " ";
            Escape(b.material, out);
            out += " " + std::to_string(b.shapeType) + " " + std::to_string(b.shapeFlags) + " " + std::to_string(b.jointType) + " " + std::to_string(b.ikFlags);
            std::vector<float> values(b.boxRotation, b.boxRotation + 4);
            for (const float* list : {b.boxCenter, b.boxHalf, b.sphereCenter, b.cylinderCenter, b.cylinderDirection, b.centerOfMass})
                values.insert(values.end(), list, list + 3);
            for (const auto& limit : b.limits)
                values.insert(values.end(), limit, limit + 4);
            for (const float f : {b.sphereRadius, b.cylinderHeight, b.cylinderRadius, b.spring, b.damping, b.breakForce, b.breakTorque, b.friction, b.mass})
                values.push_back(f);
            for (const float f : values)
                out += " " + Bits(f);
            out += "\n";
        }
    }
    catch (const std::exception& e)
    {
        out += std::string("physics error ") + e.what() + "\n";
    }
    return out;
}

std::string DumpMotions(const std::string& path)
{
    using namespace noolith;
    std::string out;
    try
    {
        const AnimationSet set = ReadMotions(ReadBytes(path));
        out += "tracks " + std::to_string(set.tracks.size()) + " parts " + std::to_string(set.parts.size()) + " motions " + std::to_string(set.motions.size()) +
               " nanim " + CrcOf(WriteNanim(set)) + "\n";
        for (const std::string& track : set.tracks)
        {
            out += " ";
            Escape(track, out);
        }
        out += "\n";
        for (const AnimationPart& part : set.parts)
        {
            Escape(part.name, out);
            out += ":";
            for (const std::string& bone : part.bones)
            {
                out += " ";
                Escape(bone, out);
            }
            out += "\n";
        }
        for (const AnimationMotion& m : set.motions)
        {
            Escape(m.name, out);
            std::size_t rotations = 0, translations = 0;
            for (const AnimationTrack& t : m.tracks)
            {
                rotations += t.rotations.size();
                translations += t.translations.size();
            }
            out += " " + std::to_string(m.frames) + " " + std::to_string(m.flags) + " " + std::to_string(m.partOrBone) + " " + Bits(m.speed) + " " + Bits(m.power) + " " +
                   Bits(m.accrue) + " " + Bits(m.falloff) + " " + std::to_string(rotations) + " " + std::to_string(translations) + "\n";
        }
    }
    catch (const std::exception& e)
    {
        out += std::string("error ") + e.what() + "\n";
    }
    return out;
}

std::string DumpDetails(const std::string& path)
{
    using namespace noolith;
    DetailData details;
    std::string out;
    try
    {
        details.Load(ReadBytes(path));
    }
    catch (const std::exception& e)
    {
        return std::string("error ") + e.what() + "\n";
    }
    out += "objects " + std::to_string(details.Objects().size()) + "\n";
    for (std::size_t i = 0; i < details.Objects().size(); ++i)
    {
        const DetailObject& o = details.Objects()[i];
        Escape(o.shader, out);
        out += " ";
        Escape(o.texture, out);
        out += " " + std::to_string(o.flags) + " " + Bits(o.minScale) + " " + Bits(o.maxScale) + " " + std::to_string(o.vertices.size()) + " " +
               std::to_string(o.indices.size()) + " nmesh " + CrcOf(details.ObjectNmesh(i, "levels/x/" + o.texture)) + "\n";
    }
    Bytes dither(16 * 16 * 4);
    std::memcpy(dither.data(), details.DitherMatrix(), dither.size());
    out += "dither " + CrcOf(dither) + " past " + CrcOf(details.ObjectNmesh(999, "x")) + "\n";
    int minX = 0, minY = 0, maxX = 0, maxY = 0;
    if (!details.SlotRange(minX, minY, maxX, maxY))
        return out + "no slots\n";
    out += "slots " + std::to_string(minX) + " " + std::to_string(minY) + " " + std::to_string(maxX) + " " + std::to_string(maxY) + "\n";
    // The ground: halfway up the slot with a ripple, and none on some squares.
    const DetailData::GroundFn ground = [](float x, float y, float top, float bottom, float& groundZ) {
        if ((static_cast<int>(std::floor(x / 100.0f)) + static_cast<int>(std::floor(y / 100.0f))) % 7 == 0)
            return false;
        groundZ = (top + bottom) * 0.5f + std::fmod(std::fabs(x * 0.37f + y * 0.11f), 50.0f) - 10.0f;
        return true;
    };
    for (int sy = minY - 1; sy <= maxY + 1; ++sy)
        for (int sx = minX - 1; sx <= maxX + 1; ++sx)
        {
            float bottom = 0, top = 0;
            details.SlotHeight(sx, sy, bottom, top);
            out += std::to_string(sx) + "," + std::to_string(sy) + (details.SlotEmpty(sx, sy) ? " empty " : " ") + Bits(bottom) + " " + Bits(top);
            DetailData::SlotData data;
            if (details.GetSlot(sx, sy, data))
            {
                Bytes raw;
                auto add = [&raw](const void* p, std::size_t n) { raw.insert(raw.end(), static_cast<const std::uint8_t*>(p), static_cast<const std::uint8_t*>(p) + n); };
                add(&data.xrX, 4);
                add(&data.xrZ, 4);
                add(&data.yBase, 4);
                add(&data.yHeight, 4);
                add(data.id, 4);
                add(data.alpha, 64);
                add(&data.sun, 4);
                add(&data.hemi, 4);
                out += " slot " + CrcOf(raw);
            }
            for (const float density : {0.3f, 0.55f})
            {
                std::vector<DetailInstance> instances;
                details.GenerateSlot(sx, sy, density, 1.25f, ground, instances);
                Bytes raw;
                for (const DetailInstance& inst : instances)
                {
                    raw.push_back(inst.object);
                    for (const float f : {inst.position[0], inst.position[1], inst.position[2], inst.yaw, inst.scale, inst.sun, inst.hemi})
                    {
                        const std::uint8_t* b = reinterpret_cast<const std::uint8_t*>(&f);
                        raw.insert(raw.end(), b, b + 4);
                    }
                }
                out += " grass " + std::to_string(instances.size()) + " " + CrcOf(raw);
            }
            out += "\n";
        }
    return out;
}

// The part of a path the game would know a texture by: from its "textures" or "levels" folder.
std::string TextureGamePath(const std::string& path)
{
    std::size_t at = path.rfind("/textures/");
    if (at == std::string::npos)
        at = path.rfind("/levels/");
    return at == std::string::npos ? path : path.substr(at + 1);
}

void DumpTextureImage(const noolith::Bytes& file, const std::string& gamePath, std::string& out)
{
    using namespace noolith;
    TextureImage image;
    try
    {
        image = ReadDds(file);
    }
    catch (const std::exception& e)
    {
        out += "error ";
        Escape(e.what(), out);
        out += "\n";
        return;
    }
    char line[160];
    std::snprintf(line, sizeof(line), "%s %s %u %u %u %u %u %d ", ToString(image.format), ToString(image.kind), image.width, image.height,
        image.depth, image.faces, static_cast<unsigned>(image.mips.size()), image.hasAlpha ? 1 : 0);
    out += line;
    Escape(image.sourceFormat, out);
    std::snprintf(line, sizeof(line), " %llu:%08x\n", static_cast<unsigned long long>(image.data.size()), Crc32(image.data.data(), image.data.size()));
    out += line;
    for (const NtexMip& mip : image.mips)
    {
        std::snprintf(line, sizeof(line), " %u %u %u %llu\n", mip.width, mip.height, mip.depth, static_cast<unsigned long long>(mip.dataSize));
        out += line;
    }
    const TextureRole role = GuessTextureRole(gamePath, nullptr, image.kind);
    const Bytes ntex = WriteNtex(image, role);
    std::snprintf(line, sizeof(line), " role %s %d ntex %llu:%08x\n", ToString(role), IsSrgbRole(role) ? 1 : 0,
        static_cast<unsigned long long>(ntex.size()), Crc32(ntex.data(), ntex.size()));
    out += line;
}

void DumpTextureParams(const noolith::Bytes& file, const std::string& gamePath, std::string& out)
{
    using namespace noolith;
    const std::optional<TextureParams> params = ReadThm(file);
    if (!params)
    {
        out += "not a thm\n";
        return;
    }
    out += "type " + (params->thmType ? std::to_string(*params->thmType) : std::string("none")) + " bump ";
    Escape(params->bumpName, out);
    out += " detail ";
    Escape(params->detailName, out);
    out += " " + Bits(params->detailScale) + " usage ";
    Escape(params->detailUsage, out);
    out += " material " + (params->material ? Bits(*params->material) : std::string("none"));
    out += std::string(" role ") + ToString(GuessTextureRole(gamePath, &*params, TextureKind::Texture2D)) + "\n";
}

std::string DumpDds(const std::string& path)
{
    std::string out;
    DumpTextureImage(ReadBytes(path), TextureGamePath(path), out);
    return out;
}

std::string DumpThm(const std::string& path)
{
    std::string out;
    DumpTextureParams(ReadBytes(path), TextureGamePath(path), out);
    return out;
}

std::string DumpTexture(const std::string& seedText)
{
    using namespace noolith;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const names[] = {"textures\\wood\\wood_board1.dds", "textures\\wood\\wood_board1_bump.dds", "textures\\wood\\wood_board1_bump#.dds",
        "levels\\zaton\\lmap#1_1.dds", "levels/zaton/terrain/terrain_zaton_mask.dds", "Textures\\Sky\\sky_9_cube.dds", "textures\\ui\\ui_common.dds",
        "textures\\intro\\intro_back", "textures\\detail\\detail_grnd_grass.dds", "textures\\water\\water_normal.dds", "textures\\act\\act_nmap_face.dds",
        "textures\\prop\\prop_bumper.dds", "textures\\map\\map_lm.dds", "textures\\a.b\\thing", "thing.dds", ""};
    const std::uint32_t nameCount = static_cast<std::uint32_t>(sizeof(names) / sizeof(names[0]));
    static const std::uint32_t sizes[] = {1, 2, 3, 4, 5, 8, 16, 17, 32, 1, 4, 8, 16, 0, 20000, 64};
    static const std::uint32_t depths[] = {0, 1, 2, 4, 5, 1, 0, 9};
    static const std::uint32_t mipCounts[] = {0, 1, 2, 3, 5, 9, 40, 4};
    static const char* const codes[] = {"DXT1", "DXT2", "DXT3", "DXT4", "DXT5", "ATI1", "BC4U", "ATI2", "BC5U", "ABCD", "DX10", "DX10", "DX10"};
    static const std::uint32_t formats[] = {71, 72, 74, 75, 77, 78, 80, 81, 83, 84, 98, 99, 28, 29, 87, 91, 61, 10, 2, 95};
    auto put = [](Bytes& f, std::size_t o, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f[o + static_cast<std::size_t>(k)] = static_cast<std::uint8_t>(v >> (8 * k));
    };

    std::string out;
    for (int file = 0; file < 30; ++file)
    {
        Bytes f(128, 0);
        std::memcpy(f.data(), "DDS ", 4);
        put(f, 4, next() % 20 == 0 ? 100u : 124u);
        put(f, 8, 0x1007u | (next() % 4 != 0 ? 0x20000u : 0u));
        put(f, 12, sizes[next() % 16]);
        put(f, 16, sizes[next() % 16]);
        put(f, 24, depths[next() % 8]);
        put(f, 28, mipCounts[next() % 8]);
        put(f, 76, 32);
        const std::uint32_t layout = next() % 28;
        if (layout < 13)
        {
            put(f, 80, 0x4);
            std::memcpy(&f[84], codes[layout], 4);
            if (layout >= 10)
            {
                f.resize(next() % 9 == 0 ? 140 : 148, 0);
                if (f.size() == 148)
                {
                    put(f, 128, formats[next() % 20]);
                    put(f, 136, next() % 3 == 0 ? 4u : 0u);
                    put(f, 140, next() % 5 == 0 ? 6u : 1u);
                }
            }
        }
        else if (layout == 13)
        {
            put(f, 80, 0x4);
            put(f, 84, 113);
        }
        else if (layout == 14)
        {
            put(f, 80, 0x4);
            put(f, 84, 36);
        }
        else
        {
            // flags, bits, and the masks for red, green, blue and alpha
            static const std::uint32_t legacy[13][6] = {
                {0x41, 32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000}, {0x40, 32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0},
                {0x41, 32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0}, {0x41, 32, 0x000000FF, 0x0000FF00, 0x00FF0000, 0xFF000000},
                {0x40, 32, 0x000000FF, 0x0000FF00, 0x00FF0000, 0}, {0x40, 24, 0x00FF0000, 0x0000FF00, 0x000000FF, 0},
                {0x40, 16, 0xF800, 0x07E0, 0x001F, 0}, {0x41, 16, 0x7C00, 0x03E0, 0x001F, 0x8000},
                {0x41, 16, 0x0F00, 0x00F0, 0x000F, 0xF000}, {0x20001, 16, 0xFF, 0, 0, 0xFF00},
                {0x20000, 8, 0xFF, 0, 0, 0}, {0x2, 8, 0, 0, 0, 0xFF}, {0x40, 8, 0xE0, 0x1C, 0x03, 0}};
            const std::uint32_t* row = legacy[layout - 15];
            put(f, 80, row[0]);
            for (std::size_t k = 1; k < 6; ++k)
                put(f, 84 + k * 4, row[k]);
        }
        static const std::uint32_t caps[] = {0, 0, 0, 0x200, 0x200000, 0x200200, 0, 0x200};
        put(f, 112, caps[next() % 8]);
        const std::uint32_t payload = next() % 4 == 0 ? next() % 300 : next() % 40000;
        for (std::uint32_t i = 0; i < payload; ++i)
            f.push_back(static_cast<std::uint8_t>(next()));
        if (next() % 25 == 0)
            f.resize(next() % 128);
        DumpTextureImage(f, names[next() % nameCount], out);
    }

    for (int file = 0; file < 12; ++file)
    {
        static const std::uint32_t ids[] = {0x0812, 0x0812, 0x0814, 0x0815, 0x0816, 0x0817, 0x0810, 0x80000814u};
        Bytes f;
        const std::uint32_t chunks = next() % 7;
        for (std::uint32_t c = 0; c < chunks; ++c)
        {
            const std::uint32_t id = ids[next() % 8];
            const std::uint32_t size = next() % 48;
            const std::size_t at = f.size();
            f.resize(at + 8 + size, 0);
            put(f, at, id);
            put(f, at + 4, size);
            for (std::uint32_t i = 0; i < size; ++i)
            {
                const std::uint32_t v = next();
                f[at + 8 + i] = v % 7 == 0 ? std::uint8_t{0} : static_cast<std::uint8_t>(v >> 3);
            }
            if (size >= 8 && next() % 3 != 0)
                put(f, at + 12, next() % 5);
        }
        if (!f.empty() && next() % 6 == 0)
            f.pop_back();
        DumpTextureParams(f, names[next() % nameCount], out);
    }
    return out;
}

// What decoding an .ntex gives.
void DumpDecoded(const noolith::Bytes& ntex, std::string& out)
{
    using namespace noolith;
    DecodedTexture decoded;
    std::string error;
    if (!DecodeNtex(ntex, decoded, &error))
    {
        out += " not decoded: ";
        Escape(error, out);
        out += "\n";
        return;
    }
    char line[160];
    std::snprintf(line, sizeof(line), " decoded %u %u %s %d %d %llu:%08x\n", decoded.width, decoded.height, ToString(decoded.role), decoded.srgb ? 1 : 0,
        decoded.hasAlpha ? 1 : 0, static_cast<unsigned long long>(decoded.bgra.size()), Crc32(decoded.bgra.data(), decoded.bgra.size()));
    out += line;
}

// An image through the enhancer: what it is after, then what its .ntex decodes to.
void DumpEnhanced(noolith::TextureImage& image, noolith::TextureRole role, const noolith::TextureEnhanceOptions& options, std::string& out)
{
    using namespace noolith;
    try
    {
        const bool changed = EnhanceTexture(image, role, options);
        char line[160];
        std::snprintf(line, sizeof(line), "%s %s %u %u %u %d %llu:%08x\n", changed ? "enhanced" : "kept", ToString(image.format), image.width, image.height,
            static_cast<unsigned>(image.mips.size()), image.hasAlpha ? 1 : 0, static_cast<unsigned long long>(image.data.size()),
            Crc32(image.data.data(), image.data.size()));
        out += line;
        for (const NtexMip& mip : image.mips)
        {
            std::snprintf(line, sizeof(line), " %u %u %u %llu\n", mip.width, mip.height, mip.depth, static_cast<unsigned long long>(mip.dataSize));
            out += line;
        }
    }
    catch (const std::exception& e)
    {
        out += "error ";
        Escape(e.what(), out);
        out += "\n";
    }
    DumpDecoded(WriteNtex(image, role), out);
}

std::string DumpEnhance(const std::string& path)
{
    using namespace noolith;
    std::string out;
    TextureImage image;
    try
    {
        image = ReadDds(ReadBytes(path));
    }
    catch (const std::exception& e)
    {
        out += "error ";
        Escape(e.what(), out);
        out += "\n";
        return out;
    }
    const TextureRole role = GuessTextureRole(TextureGamePath(path), nullptr, image.kind);
    out += std::string("role ") + ToString(role) + "\n";
    DumpEnhanced(image, role, TextureEnhanceOptions{}, out);
    return out;
}

std::string DumpEnhancer(const std::string& seedText)
{
    using namespace noolith;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const PixelFormat formats[16] = {PixelFormat::BC1, PixelFormat::BC1, PixelFormat::BC2, PixelFormat::BC3, PixelFormat::BC3, PixelFormat::BC4,
        PixelFormat::BC5, PixelFormat::BC7, PixelFormat::BC7, PixelFormat::BGRA8, PixelFormat::RGBA8, PixelFormat::G8, PixelFormat::RGBA16F,
        PixelFormat::Unknown, PixelFormat::BC1, PixelFormat::BC5};
    static const std::uint32_t sizes[12] = {4, 5, 8, 12, 16, 20, 3, 32, 7, 24, 9, 4};
    static const TextureRole roles[12] = {TextureRole::Diffuse, TextureRole::Diffuse, TextureRole::Diffuse, TextureRole::Bump, TextureRole::BumpError,
        TextureRole::Lightmap, TextureRole::Mask, TextureRole::Detail, TextureRole::Sky, TextureRole::Ui, TextureRole::Normal, TextureRole::Detail};
    static const std::uint32_t scales[8] = {2, 2, 2, 2, 1, 3, 0, 4};
    static const float sharpens[4] = {0.5f, 0.5f, 0.0f, 1.0f};
    static const float contrasts[4] = {1.05f, 1.05f, 1.0f, 1.2f};
    static const std::uint32_t maxSizes[4] = {4096, 4096, 64, 16};
    auto put = [](Bytes& f, std::size_t o, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f[o + static_cast<std::size_t>(k)] = static_cast<std::uint8_t>(v >> (8 * k));
    };

    std::string out;
    for (int n = 0; n < 16; ++n)
    {
        TextureImage image;
        image.format = formats[next() % 16];
        image.width = sizes[next() % 12];
        image.height = sizes[next() % 12];
        // 0: a cube map, 1: a volume, 2: no mips at all, the rest: a plain texture
        const std::uint32_t shape = next() % 12;
        if (shape == 0)
        {
            image.kind = TextureKind::Cube;
            image.faces = 6;
        }
        else if (shape == 1)
        {
            image.kind = TextureKind::Volume;
            image.depth = 4;
        }
        image.hasAlpha = next() % 4 == 0;
        image.sourceFormat = "made up";
        const std::uint32_t wanted = shape == 2 ? 0 : 1 + next() % 7;
        const bool smooth = next() % 2 == 0;
        const bool opaque = next() % 2 == 0;
        const std::uint32_t base = next();
        std::uint32_t w = image.width, h = image.height;
        for (std::uint32_t m = 0; m < wanted; ++m)
        {
            NtexMip mip;
            mip.width = w;
            mip.height = h;
            mip.dataSize = MipDataSize(image.format, w, h);
            const std::size_t at = image.data.size();
            for (std::uint64_t i = 0; i < mip.dataSize; ++i)
                image.data.push_back(static_cast<std::uint8_t>(smooth ? base + next() % 24 : next()));
            if (opaque && image.format == PixelFormat::BC1)
            {
                // No block with see-through pixels: the first colour above the second, or the
                // two the same and every pixel the first.
                for (std::size_t b = at; b + 8 <= image.data.size(); b += 8)
                {
                    std::uint8_t* block = &image.data[b];
                    const std::uint32_t c0 = block[0] | (block[1] << 8), c1 = block[2] | (block[3] << 8);
                    if (c0 < c1)
                    {
                        std::swap(block[0], block[2]);
                        std::swap(block[1], block[3]);
                    }
                    else if (c0 == c1)
                        std::memset(block + 4, 0, 4);
                }
            }
            if (opaque && (image.format == PixelFormat::BGRA8 || image.format == PixelFormat::RGBA8))
                for (std::size_t i = at + 3; i < image.data.size(); i += 4)
                    image.data[i] = 255;
            image.mips.push_back(mip);
            if (w == 1 && h == 1)
                break;
            w = std::max(1u, w / 2);
            h = std::max(1u, h / 2);
        }
        // Now and then the first mip says it is longer or shorter than it is, or half the data is gone.
        const std::uint32_t damage = next() % 10;
        if (damage == 0 && !image.mips.empty())
            image.mips[0].dataSize += 1 + next() % 64;
        else if (damage == 1)
            image.data.resize(image.data.size() / 2);
        else if (damage == 2 && !image.mips.empty())
            image.mips[0].dataSize /= 2;

        const TextureRole role = roles[next() % 12];
        TextureEnhanceOptions options;
        options.enabled = next() % 10 != 0;
        options.scale = scales[next() % 8];
        options.sharpen = sharpens[next() % 4];
        options.contrast = contrasts[next() % 4];
        options.maxSize = maxSizes[next() % 4];
        // 0: a graphics card that hands the pixels back as the top mip, 1: one that fails, the rest: none
        const std::uint32_t gpu = next() % 4;
        if (gpu < 2)
            options.gpu = [&out, gpu](const GpuTextureJob& job, GpuTextureResult& result) {
                char line[200];
                std::snprintf(line, sizeof(line), " gpu %u %u %u %d %s %s %s %u %llu:%08x\n", job.width, job.height, job.scale, job.colour ? 1 : 0,
                    Bits(job.sharpen).c_str(), Bits(job.contrast).c_str(), ToString(job.format), job.mipCount,
                    static_cast<unsigned long long>(job.rgba.size()), Crc32(job.rgba.data(), job.rgba.size()));
                out += line;
                if (gpu == 1)
                    return false;
                result.width = job.width * job.scale;
                result.height = job.height * job.scale;
                NtexMip mip;
                mip.width = result.width;
                mip.height = result.height;
                mip.dataSize = job.rgba.size();
                result.mips.push_back(mip);
                result.data = job.rgba;
                return true;
            };

        char line[160];
        std::snprintf(line, sizeof(line), "image %d %s %s %u %u role %s\n", n, ToString(image.format), ToString(image.kind), image.width, image.height,
            ToString(role));
        out += line;
        DumpEnhanced(image, role, options, out);

        // Its .ntex with one thing wrong, four times.
        const Bytes ntex = WriteNtex(image, role);
        for (int k = 0; k < 4; ++k)
        {
            Bytes bad = ntex;
            switch (next() % 8)
            {
            case 0: bad.resize(next() % (bad.size() + 1)); break;
            case 1: put(bad, 12, 1 + next() % 2); break;                      // the kind
            case 2: put(bad, 32, next() % 2 == 0 ? 0u : 1000000u); break;     // the number of mips
            case 3: put(bad, 8, next() % 14); break;                          // the format
            case 4: put(bad, 0, 0x12345678u); break;                          // the magic
            case 5: put(bad, 40, next() % 9); break;                          // the role (one there is)
            case 6: put(bad, 16, 1 + next() % 100000); break;                 // the width
            default: put(bad, 36, next() % 4); break;                         // the flags
            }
            DumpDecoded(bad, out);
        }
    }
    return out;
}

std::string DumpVfs(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    auto relative = [&](const std::filesystem::path& path) { return PathToUtf8(path.lexically_relative(install->root)); };
    std::string out = "install " + InstallName(*install) + "\n";
    out += std::string("game ") + ToString(install->game) + " (" + ToShortString(install->game) + ")\n";
    out += std::string("edition ") + ToString(install->edition) + "\n";
    out += std::string("store ") + ToString(install->store) + "\n";
    out += "patch " + install->patch + "\n";
    out += "fsgame " + relative(install->fsgame) + "\n";
    out += "gamedata " + relative(VirtualFileSystem::GameDataFolder(*install)) + "\n";
    const auto order = VirtualFileSystem::ArchivesInMountOrder(*install);
    out += "mount order " + std::to_string(order.size()) + "\n";
    for (const auto& path : order)
        out += relative(path) + "\n";
    try
    {
        const VirtualFileSystem vfs(*install);
        out += "archives " + std::to_string(vfs.Archives().size()) + "\n";
        for (const auto& archive : vfs.Archives())
            out += relative(archive->Path()) + "\n";
        out += "warnings " + std::to_string(vfs.Warnings().size()) + "\n";
        for (const std::string& warning : vfs.Warnings())
            out += warning + "\n";
        out += "files " + std::to_string(vfs.Files().size()) + "\n";
        char line[64];
        for (const auto& [path, file] : vfs.Files())
        {
            Escape(path, out);
            out += "\t" + std::to_string(file.size) + "\t";
            out += file.archive ? relative(file.archive->Path()) : "loose " + relative(file.loosePath);
            try
            {
                const Bytes data = vfs.Read(file);
                std::snprintf(line, sizeof(line), "\t%08x\n", Crc32(data.data(), data.size()));
                out += line;
            }
            catch (const std::exception&)
            {
                out += "\tunreadable\n";
            }
        }
        const auto mismatches = vfs.CrcMismatches();
        out += "crc mismatches " + std::to_string(mismatches.size()) + "\n";
        for (const std::string& path : mismatches)
        {
            Escape(path, out);
            out += "\n";
        }
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    out += "fingerprint " + VirtualFileSystem::SourceFingerprint(*install) + "\n";
    return out;
}

// Every file under a folder, in the order of their names: its size and the CRC of what is in it.
void DumpFolder(const std::filesystem::path& root, std::string& out)
{
    namespace fs = std::filesystem;
    std::vector<std::pair<std::string, fs::path>> files;
    std::error_code ec;
    for (fs::recursive_directory_iterator it(root, ec), end; !ec && it != end; it.increment(ec))
    {
        if (!it->is_regular_file())
            continue;
        std::string name = noolith::PathToUtf8(it->path().lexically_relative(root));
        std::replace(name.begin(), name.end(), '\\', '/');
        files.emplace_back(std::move(name), it->path());
    }
    std::sort(files.begin(), files.end());
    out += "files " + std::to_string(files.size()) + "\n";
    for (const auto& [name, path] : files)
    {
        const noolith::Bytes data = ReadBytes(noolith::PathToUtf8(path));
        Escape(name, out);
        out += "\t" + CrcOf(data) + "\n";
    }
}

// One run of the texture conversion into a folder: its report, how its progress was told,
// every file in the folder afterwards, and the index.
void DumpConversion(const noolith::VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const std::string& pattern, bool enhance,
    unsigned threads, std::string& out)
{
    using namespace noolith;
    out += "convert ";
    Escape(pattern, out);
    out += std::string(" enhance ") + (enhance ? "1" : "0") + " threads " + std::to_string(threads) + "\n";
    TextureConversionOptions options;
    options.pattern = pattern;
    options.enhance.enabled = enhance;
    options.threads = threads;
    std::vector<std::size_t> told;
    std::size_t lastTotal = 0;
    options.progress = [&told, &lastTotal](std::size_t done, std::size_t total) {
        told.push_back(done);
        lastTotal = total;
    };
    try
    {
        const TextureConversionReport report = ConvertTextures(vfs, outRoot, options);
        out += "converted " + std::to_string(report.converted) + "\nfailed " + std::to_string(report.failed) + "\nbytes in "
            + std::to_string(report.bytesIn) + "\nbytes out " + std::to_string(report.bytesOut) + "\nparams thm "
            + std::to_string(report.paramsFromThm) + "\nparams ltx " + std::to_string(report.paramsFromLtx) + "\nenhanced "
            + std::to_string(report.enhanced) + "\n";
        for (const auto& [name, count] : report.sourceFormats)
            out += "format " + name + " " + std::to_string(count) + "\n";
        for (const auto& [name, count] : report.roles)
            out += "role " + name + " " + std::to_string(count) + "\n";
        for (const std::string& error : report.errors)
        {
            out += "error ";
            Escape(error, out);
            out += "\n";
        }
    }
    catch (const std::exception& e)
    {
        out += "threw ";
        Escape(e.what(), out);
        out += "\n";
    }
    // (The threads tell their progress in any order: each count once is what has to hold.)
    std::sort(told.begin(), told.end());
    bool each = true;
    for (std::size_t i = 0; i < told.size(); ++i)
        each = each && told[i] == i + 1;
    out += "progress " + std::to_string(told.size()) + " of " + std::to_string(lastTotal) + (each ? " each once\n" : " NOT each once\n");
    DumpFolder(outRoot, out);
    out += "index\n";
    const Bytes index = ReadBytes(PathToUtf8(outRoot / "textures.json"));
    out.append(index.begin(), index.end());
}

// A folder of this program's own in the temporary folder, empty.
std::filesystem::path ScratchFolder(const std::string& name)
{
    const std::filesystem::path folder = std::filesystem::temp_directory_path() / ("noolith-parity-cpp-" + name);
    std::error_code ec;
    std::filesystem::remove_all(folder, ec);
    std::filesystem::create_directories(folder, ec);
    return folder;
}

void WriteMadeUp(const std::filesystem::path& path, const std::string& data)
{
    std::error_code ec;
    std::filesystem::create_directories(path.parent_path(), ec);
    std::ofstream file(path, std::ios::binary);
    file.write(data.data(), static_cast<std::streamsize>(data.size()));
}

std::string DumpTextureConversion(const std::string& seedText)
{
    using namespace noolith;
    namespace fs = std::filesystem;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto put = [](std::string& f, std::size_t o, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f[o + static_cast<std::size_t>(k)] = static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k)));
    };
    auto add = [](std::string& f, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k))));
    };

    // A DDS file that is mostly a good one: a made-up size, layout and kind, with noise for pixels.
    auto makeDds = [&next, &put] {
        static const std::uint32_t sizes[] = {4, 8, 16, 32, 12, 20, 24, 1};
        const std::uint32_t w = sizes[next() % 8];
        const std::uint32_t h = sizes[next() % 8];
        const bool chain = next() % 2 == 0;
        const std::uint32_t layout = next() % 7;
        const std::uint32_t kind = next() % 10;
        std::string f(128, '\0');
        std::memcpy(f.data(), "DDS ", 4);
        put(f, 4, 124);
        std::uint32_t mips = 1;
        if (chain)
            for (std::uint32_t m = std::max(w, h); m > 1; m >>= 1)
                ++mips;
        std::uint32_t flags = 0x1007u | (mips > 1 ? 0x20000u : 0u);
        put(f, 12, h);
        put(f, 16, w);
        put(f, 28, mips);
        put(f, 76, 32);
        if (layout < 3)
        {
            static const char* const codes[] = {"DXT1", "DXT3", "DXT5"};
            put(f, 80, 0x4);
            std::memcpy(&f[84], codes[layout], 4);
        }
        else
        {
            // flags, bits, and the masks for red, green, blue and alpha
            static const std::uint32_t legacy[4][6] = {{0x41, 32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000},
                {0x40, 32, 0x00FF0000, 0x0000FF00, 0x000000FF, 0}, {0x40, 24, 0x00FF0000, 0x0000FF00, 0x000000FF, 0}, {0x20000, 8, 0xFF, 0, 0, 0}};
            const std::uint32_t* row = legacy[layout - 3];
            put(f, 80, row[0]);
            for (std::size_t k = 1; k < 6; ++k)
                put(f, 84 + k * 4, row[k]);
        }
        std::uint32_t faces = 1;
        std::uint32_t depth = 1;
        if (kind == 0)
        {
            put(f, 112, 0xFE00);
            faces = 6;
        }
        else if (kind == 1)
        {
            put(f, 112, 0x200000);
            depth = 4;
            put(f, 24, depth);
            flags |= 0x800000u;
        }
        put(f, 8, flags);
        std::uint32_t payload = faces * depth * w * h * 6 + 64;
        if (next() % 9 == 0)
            payload = next() % 600;
        for (std::uint32_t i = 0; i < payload; ++i)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
        const std::uint32_t broken = next() % 20;
        if (broken == 0)
            f.resize(next() % 128);
        else if (broken == 1)
            f[0] = 'X';
        else if (broken == 2)
            put(f, 16, 0);
        return f;
    };

    static const std::uint32_t floats[] = {0x3F800000u, 0x40A00000u, 0x41480000u, 0x3EAAAAABu};   // 1, 5, 12.5, 0.333...
    auto makeThm = [&next, &add] {
        static const char* const details[] = {"detail\\detail_grnd_grass", "detail_grnd_asphalt", "levels\\zaton\\detail_x", "Detail/Detail_Mixed.dds"};
        static const char* const bumps[] = {"wood\\wood_board1_bump", "prop\\prop_bumper_bump", "textures\\act\\act_face_bump", "a.b\\thing_bump"};
        std::string f;
        if (next() % 6 == 0)
        {
            for (int i = 0; i < 40; ++i)
                f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
            return f;
        }
        add(f, 0x0812);
        add(f, 32);
        for (int i = 0; i < 32; ++i)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
        if (next() % 2 == 0)
        {
            add(f, 0x0814);
            add(f, 4);
            add(f, next() % 5);
        }
        if (next() % 2 == 0)
        {
            const std::string name = details[next() % 4];
            add(f, 0x0815);
            add(f, static_cast<std::uint32_t>(name.size()) + 5);
            f += name;
            f.push_back('\0');
            add(f, floats[next() % 4]);
        }
        if (next() % 2 == 0)
        {
            add(f, 0x0816);
            add(f, 8);
            add(f, next() % 4);
            add(f, floats[next() % 4]);
        }
        if (next() % 2 == 0)
        {
            const std::string name = bumps[next() % 4];
            add(f, 0x0817);
            add(f, static_cast<std::uint32_t>(name.size()) + 9);
            add(f, floats[next() % 4]);
            add(f, 1 + next() % 3);
            f += name;
            f.push_back('\0');
        }
        return f;
    };

    // The install: what marks the game, and loose files under gamedata.
    const fs::path root = ScratchFolder("texconv-" + seedText);
    const fs::path install = root / "install";
    WriteMadeUp(install / "fsgame.ltx", "; made up\n");
    static const char* const marks[] = {"bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"};
    WriteMadeUp(install / marks[next() % 3], "x");
    static const char* const names[] = {"textures/wood/wood_board1", "textures/wood/wood_board1_bump", "textures/wood/wood_board1_bump#",
        "textures/wood/wood_plank", "textures/detail/detail_grnd_grass", "textures/sky/sky_9_cube", "textures/ui/ui_common",
        "textures/prop/prop_bumper", "textures/water/water_normal", "textures/map/map_lm", "textures/terrain/terrain_zaton",
        "textures/terrain/terrain_zaton_mask", "textures/act/act_nmap_face", "textures/a.b/thing", "Textures/Mixed/Case_Name",
        "levels/zaton/lmap#1_1", "levels/zaton/terrain/terrain_zaton", "levels/zaton/level_lods", "levels/jupiter/terrain/terrain_jupiter",
        "levels/jupiter/wood/wood_board1", "thing"};
    const std::size_t nameCount = sizeof(names) / sizeof(names[0]);
    const std::size_t inTextures = 15;   // how many of the names are under textures
    const fs::path gamedata = install / "gamedata";
    for (std::size_t i = 0; i < nameCount; ++i)
        if (next() % 4 != 0)
            WriteMadeUp(gamedata / (std::string(names[i]) + ".dds"), makeDds());
    for (std::size_t i = 0; i < nameCount; ++i)
        if (next() % 3 == 0)
            WriteMadeUp(gamedata / (std::string(names[i]) + ".thm"), makeThm());
    WriteMadeUp(gamedata / "textures/wood/readme.txt", "not a texture\n");

    // textures.ltx: lines of every shape, and for two seeds in three a name that is not ASCII
    // (in Windows-1251, which makes the file not UTF-8, or in UTF-8).
    const std::uint32_t flavour = next() % 3;
    const std::string grass = flavour == 1 ? "detail\\detail_\xf2\xf0\xe0\xe2\xe0"
        : flavour == 2 ? "detail\\detail_\xd1\x82\xd1\x80\xd0\xb0\xd0\xb2\xd0\xb0" : "detail\\detail_grnd_grass";
    auto inLtx = [](const char* name) {
        std::string text = std::string(name).substr(9);   // without "textures/"
        std::replace(text.begin(), text.end(), '/', '\\');
        return text;
    };
    std::string ltx = "; made up\n[association]\n";
    for (std::size_t i = 0; i < inTextures; ++i)
    {
        if (next() % 2 != 0)
            continue;
        const std::uint32_t shape = next() % 5;
        ltx += inLtx(names[i]);
        if (shape == 0)
            ltx += " = " + grass + ", 5.000000 usage[diffuse_or_bump]";
        else if (shape == 1)
            ltx += " = detail\\detail_grnd_asphalt, 12.5 usage[bump]";
        else if (shape == 2)
            ltx += " = " + grass + " usage[diffuse]";
        else if (shape == 3)
            ltx += " = detail\\detail_grnd_earth,0.25";
        ltx += "\n";
    }
    ltx += "[specification]\n";
    for (std::size_t i = 0; i < inTextures; ++i)
    {
        if (next() % 2 != 0)
            continue;
        const std::uint32_t shape = next() % 5;
        ltx += inLtx(names[i]) + " = ";
        if (shape == 0)
            ltx += "bump_mode[use:" + inLtx(names[i]) + "_bump], material[2.00]";
        else if (shape == 1)
            ltx += "bump_mode[none], material[0.50]";
        else if (shape == 2)
            ltx += "bump_mode[use:" + inLtx(names[i]) + "_bump";
        else if (shape == 3)
            ltx += "material[1.5], bump_mode[use:wood\\wood_board1_bump]";
        else
            ltx += "bump_mode[use:textures\\act\\act_face_bump], material[x]";
        ltx += "\n";
    }
    WriteMadeUp(gamedata / "textures/textures.ltx", ltx);
    if (next() % 2 == 0)
        WriteMadeUp(gamedata / "levels/zaton/textures.ltx",
            "[association]\nterrain\\terrain_zaton = detail\\detail_grnd_grass, 8.0 usage[diffuse]\nlmap#1_1 = detail\\detail_x, 2\n"
            "[specification]\nlevel_lods = bump_mode[use:level_lods_bump], material[3]\n");
    const std::uint32_t there = next() % 3;   // the index that is already in the last folder

    std::string out;
    const auto found = IdentifyInstall(install);
    if (!found)
    {
        out += "not an install\n";
    }
    else
    {
        try
        {
            const VirtualFileSystem vfs(*found);
            // Everything; then some of it again on top (which keeps the rest of the index), the
            // second time without the enhancer.
            DumpConversion(vfs, root / "out1", "*.dds", true, 2, out);
            DumpConversion(vfs, root / "out1", "textures\\wood\\*", true, 2, out);
            DumpConversion(vfs, root / "out1", "levels\\*", false, 1, out);
            // Everything without the enhancer.
            DumpConversion(vfs, root / "out2", "*", false, 1, out);
            // Some of it onto an index that is not this run's: not JSON, another version, or good.
            const std::string before = there == 0 ? "not an index"
                : std::string("{\"format\": \"noolith-textures\", \"version\": ") + std::to_string(there == 1 ? kNtexVersion + 1 : kNtexVersion)
                    + ", \"textures\": {\"zzz/kept\": {\"file\": \"zzz/kept.ntex\", \"n\": [1, 2]}, \"textures/wood/wood_plank\": {\"old\": true}}}";
            WriteMadeUp(root / "out3" / "textures.json", before);
            DumpConversion(vfs, root / "out3", "*wood*", true, 0, out);
        }
        catch (const std::exception& e)
        {
            out += "no game data: ";
            Escape(e.what(), out);
            out += "\n";
        }
    }
    std::error_code ec;
    fs::remove_all(root, ec);
    return out;
}

std::string DumpTextures(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    std::string out;
    const std::filesystem::path root = ScratchFolder("textures");
    try
    {
        const VirtualFileSystem vfs(*install);
        DumpConversion(vfs, root, "*.dds", true, 0, out);
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    std::error_code ec;
    std::filesystem::remove_all(root, ec);
    return out;
}

// One level read and written: what was read (the cells, the tree groups and where they stand,
// the collision, the lights), the report of the writing, and every file written. `full` adds
// the text of level.json.
void DumpOneLevel(const noolith::VirtualFileSystem& vfs, const std::string& name, float cellSize, unsigned threads, bool glb, bool full,
    const std::filesystem::path& outRoot, std::string& out)
{
    using namespace noolith;
    out += "level ";
    Escape(name, out);
    out += "\n";
    auto meshLine = [](const Mesh& mesh) {
        return "vertices " + std::to_string(mesh.vertices.size()) + " indices " + std::to_string(mesh.indices.size()) + " sections "
            + std::to_string(mesh.sections.size()) + " materials " + std::to_string(mesh.materials.size()) + " flags " + std::to_string(mesh.flags);
    };
    auto addFloats = [](Bytes& to, const float* values, std::size_t count) {
        for (std::size_t i = 0; i < count; ++i)
        {
            std::uint32_t bits;
            std::memcpy(&bits, &values[i], 4);
            for (int k = 0; k < 4; ++k)
                to.push_back(static_cast<std::uint8_t>(bits >> (8 * k)));
        }
    };
    try
    {
        const LevelData level = ReadLevel(vfs, name, cellSize, threads);
        out += "name ";
        Escape(level.name, out);
        out += "\nxrlc " + std::to_string(level.xrlcVersion) + "\nvisuals " + std::to_string(level.visualsTotal) + " skipped "
            + std::to_string(level.visualsSkipped) + "\n";
        for (const std::string& warning : level.warnings)
        {
            out += "warning ";
            Escape(warning, out);
            out += "\n";
        }
        out += "cells " + std::to_string(level.cells.size()) + "\n";
        for (const LevelCell& cell : level.cells)
            out += "cell " + std::to_string(cell.x) + " " + std::to_string(cell.y) + " " + meshLine(cell.mesh) + "\n";
        out += "trees " + std::to_string(level.trees.size()) + "\n";
        for (const LevelTreeGroup& tree : level.trees)
        {
            Bytes places;
            for (const auto& instance : tree.instances)
                addFloats(places, instance.data(), 12);
            out += "tree " + meshLine(tree.mesh) + " instances " + std::to_string(tree.instances.size()) + " " + CrcOf(places) + "\n";
        }
        out += "collision " + std::to_string(level.collision.size()) + "\n";
        for (const LevelCell& cell : level.collision)
            out += "cell " + std::to_string(cell.x) + " " + std::to_string(cell.y) + " " + meshLine(cell.mesh) + "\n";
        out += "lights " + std::to_string(level.lights.size()) + "\n";
        for (const LevelLight& light : level.lights)
        {
            Bytes values;
            addFloats(values, light.color, 3);
            addFloats(values, light.position, 3);
            addFloats(values, light.direction, 3);
            addFloats(values, &light.range, 1);
            out += "light " + std::to_string(light.type) + " " + std::to_string(light.controller) + " " + CrcOf(values) + "\n";
        }
        const LevelWriteReport report = WriteLevel(level, outRoot, glb, threads);
        out += "written files " + std::to_string(report.files) + " bytes " + std::to_string(report.bytes) + " triangles "
            + std::to_string(report.triangles) + " collision " + std::to_string(report.collisionTriangles) + " tree instances "
            + std::to_string(report.treeInstances) + "\n";
        const std::filesystem::path folder = outRoot / "levels" / PathFromUtf8(level.name);
        DumpFolder(folder, out);
        if (full)
        {
            const Bytes json = ReadBytes(PathToUtf8(folder / "level.json"));
            out.append(json.begin(), json.end());
        }
    }
    catch (const std::exception& e)
    {
        out += "threw ";
        Escape(e.what(), out);
        out += "\n";
    }
}

// A made-up level's files: vertex buffers of every layout, visuals of every kind, trees, sliding
// windows, lights and collision, with faults in each. `state` is the caller's run of made-up
// numbers, which goes on from where this leaves it.
struct MadeUpLevel
{
    std::string level, geom, cform;
};

MadeUpLevel MakeUpLevel(std::uint32_t& state)
{
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto u16 = [](std::string& f, std::uint32_t v) {
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v)));
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> 8)));
    };
    auto u32 = [](std::string& f, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k))));
    };
    auto f32 = [&u32](std::string& f, float v) {
        std::uint32_t bits;
        std::memcpy(&bits, &v, 4);
        u32(f, bits);
    };
    auto noise = [&next](std::string& f, std::uint32_t count) {
        for (std::uint32_t i = 0; i < count; ++i)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
    };
    // A number a float holds exactly: -2000..2000 over `scale`.
    auto sane = [&next](float scale) {
        const int v = static_cast<int>(next() % 4001) - 2000;
        return static_cast<float>(v) / scale;
    };
    auto chunk = [&u32](std::string& to, std::uint32_t id, const std::string& data) {
        u32(to, id);
        u32(to, static_cast<std::uint32_t>(data.size()));
        to += data;
    };

    // The vertex layouts: each element's offset, type, usage and usage index.
    struct El
    {
        std::uint16_t offset;
        std::uint8_t type, usage, index;
    };
    static const std::vector<std::vector<El>> layouts = {
        {{0, 2, 0, 0}, {12, 4, 3, 0}, {16, 4, 6, 0}, {20, 4, 7, 0}, {24, 6, 5, 0}, {28, 6, 5, 1}},
        {{0, 2, 0, 0}, {12, 4, 3, 0}, {16, 4, 6, 0}, {20, 4, 7, 0}, {24, 4, 10, 0}, {28, 6, 5, 0}},
        {{0, 2, 0, 0}, {12, 4, 3, 0}, {16, 4, 6, 0}, {20, 4, 7, 0}, {24, 7, 5, 0}},
        {{0, 2, 0, 0}, {12, 2, 3, 0}, {24, 1, 5, 0}, {32, 1, 5, 1}},
        {{0, 3, 0, 0}, {16, 8, 3, 0}, {20, 10, 6, 0}, {28, 10, 7, 0}, {36, 15, 5, 0}, {40, 11, 5, 1}, {44, 8, 10, 0}},
        {{0, 2, 0, 0}, {12, 9, 5, 0}, {16, 3, 10, 0}, {32, 13, 5, 1}, {36, 16, 5, 2}, {44, 5, 10, 1}, {48, 12, 3, 0}, {56, 0, 9, 0}}};
    auto sizeOf = [](std::uint8_t type) -> std::uint32_t {
        if (type < 4)
            return (type + 1u) * 4u;
        return type == 7 || type == 10 || type == 12 || type == 16 ? 8u : 4u;
    };

    // level.geom: the vertex buffers, the index buffers, the sliding windows.
    const std::uint32_t vbCount = 1 + next() % 3;
    std::vector<std::uint32_t> vertexCounts;
    std::string vbs;
    u32(vbs, vbCount);
    for (std::uint32_t b = 0; b < vbCount; ++b)
    {
        const std::vector<El>& layout = layouts[next() % layouts.size()];
        for (const El& e : layout)
        {
            u16(vbs, 0);
            u16(vbs, e.offset);
            vbs.push_back(static_cast<char>(e.type));
            vbs.push_back('\0');
            vbs.push_back(static_cast<char>(e.usage));
            vbs.push_back(static_cast<char>(e.index));
        }
        u16(vbs, 0xFF);
        u16(vbs, 0);
        vbs.push_back(static_cast<char>(17));
        vbs.append(3, '\0');
        const std::uint32_t count = 20 + next() % 200;
        vertexCounts.push_back(count);
        u32(vbs, count);
        for (std::uint32_t v = 0; v < count; ++v)
            for (const El& e : layout)
            {
                if (e.type < 4)
                    for (std::uint32_t k = 0; k <= e.type; ++k)
                        f32(vbs, sane(e.usage == 0 ? 8.0f : 64.0f));
                else if (e.type == 15 || e.type == 16)
                    for (std::uint32_t k = 0; k < sizeOf(e.type) / 2; ++k)
                        u16(vbs, next() & 0xBFFFu);   // (no infinities, nothing that is not a number)
                else
                    noise(vbs, sizeOf(e.type));
            }
    }
    const std::uint32_t ibCount = 1 + next() % 2;
    std::string ibs;
    u32(ibs, ibCount);
    for (std::uint32_t b = 0; b < ibCount; ++b)
    {
        const std::uint32_t count = 3 * (30 + next() % 200);
        u32(ibs, count);
        for (std::uint32_t i = 0; i < count; ++i)
        {
            const std::uint32_t index = next() % 16;
            u16(ibs, next() % 300 == 0 ? 500u : index);
        }
    }
    std::string geom;
    chunk(geom, 9, vbs);
    chunk(geom, 10, ibs);
    if (next() % 4 != 0)
    {
        std::string swis;
        const std::uint32_t count = 1 + next() % 3;
        u32(swis, count);
        for (std::uint32_t s = 0; s < count; ++s)
        {
            noise(swis, 16);
            const std::uint32_t windows = next() % 3;
            u32(swis, windows);
            for (std::uint32_t w = 0; w < windows; ++w)
            {
                u32(swis, 3 * (next() % 10));
                u16(swis, next() % 20);
                u16(swis, next() % 100);
            }
        }
        chunk(geom, 11, swis);
    }

    // level: the header, the shaders, the visuals, the lights.
    std::string levelFile;
    if (next() % 8 != 0)
    {
        std::string header;
        u16(header, 13 + next() % 2);
        u16(header, 0);
        chunk(levelFile, 1, header);
    }
    static const char* const shaderNames[] = {"", "default/wood\\wood_board1,lmap#1_1", "def_shaders\\def_aref/trees\\trees_fuflo",
        "details\\set/Terrain\\Terrain_made_up,terrain\\terrain_made_up_mask", "noslash", "effects\\water/water\\water_studen,,levels_dummy,",
        "models\\selflight/lights\\lights_a", "default/", "/wood\\wood_plank,LMAP#2_3"};
    const std::uint32_t shaderCount = 3 + next() % 7;
    {
        std::string shaders;
        u32(shaders, shaderCount);
        for (std::uint32_t i = 0; i < shaderCount; ++i)
        {
            shaders += shaderNames[i];
            shaders.push_back('\0');
        }
        chunk(levelFile, 2, shaders);
    }
    // A geometry container: where a visual's vertices and indices are.
    struct Container
    {
        std::uint32_t vb, vBase, vCount, ib, iBase, iCount, shader;
    };
    auto container = [&next, &vertexCounts, vbCount, ibCount, shaderCount] {
        Container c;
        c.vb = next() % vbCount;
        c.vBase = next() % (vertexCounts[c.vb] - 16);
        c.vCount = 16 + next() % (vertexCounts[c.vb] - 16 - c.vBase + 1);
        c.ib = next() % ibCount;
        c.iBase = 3 * (next() % 20);
        c.iCount = 3 * (1 + next() % 8);
        c.shader = next() % (shaderCount + 2);
        return c;
    };
    Container treeKinds[3];
    for (Container& c : treeKinds)
        c = container();
    const std::uint32_t visualCount = 20 + next() % 40;
    const std::uint32_t oddity = next() % 12;
    const std::uint32_t oddAt = next() % visualCount;
    {
        std::string visuals;
        for (std::uint32_t i = 0; i < visualCount; ++i)
        {
            static const std::uint8_t types[] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 7, 7, 7, 11, 11, 1, 1, 6, 3, 10, 8, 0};
            const std::uint8_t type = types[next() % 24];
            const bool tree = type == 7 || type == 11;
            const std::uint32_t fault = next() % 40;
            Container c = container();
            if (tree)
                c = treeKinds[next() % 3];
            if (fault == 1)
                c.vb = vbCount;
            if (fault == 2)
                c.iCount = 300000;
            std::string ogf;
            if (fault != 4)
            {
                std::string header;
                header.push_back(static_cast<char>(4));
                header.push_back(static_cast<char>(type));
                u16(header, c.shader);
                noise(header, 28);
                chunk(ogf, 1, header);
            }
            if (fault != 0)
            {
                std::string gc;
                u32(gc, c.vb);
                u32(gc, c.vBase);
                u32(gc, c.vCount);
                u32(gc, c.ib);
                u32(gc, c.iBase);
                u32(gc, c.iCount);
                if (fault == 3)
                    gc.resize(8);
                chunk(ogf, 21, gc);
            }
            if (type == 2 && next() % 3 != 0)
            {
                std::string swi;
                noise(swi, 16);
                const std::uint32_t windows = next() % 3;
                u32(swi, windows);
                for (std::uint32_t w = 0; w < windows; ++w)
                {
                    u32(swi, 3 * (next() % 10));
                    u16(swi, 1 + next() % 6);
                    u16(swi, next() % 100);
                }
                chunk(ogf, 6, swi);
            }
            if (tree && fault != 5)
            {
                std::string def;
                for (int k = 0; k < 16; ++k)
                    f32(def, sane(16.0f));
                noise(def, 24);
                chunk(ogf, 12, def);
            }
            if (type == 11 && next() % 4 != 0)
            {
                std::string sc;
                u32(sc, next() % 4);
                chunk(ogf, 20, sc);
            }
            std::uint32_t id = i;
            if (i == oddAt && oddity == 1)
                id |= 0x80000000u;
            else if (i == oddAt && oddity == 2)
                id = 1000 + i;
            else if (i == oddAt && oddity == 3 && i > 0)
                id = i - 1;
            chunk(visuals, id, ogf);
        }
        chunk(levelFile, 3, visuals);
    }
    if (next() % 5 != 0)
    {
        std::string lights;
        const std::uint32_t count = next() % 5;
        for (std::uint32_t i = 0; i < count; ++i)
        {
            u32(lights, next() % 4);
            u32(lights, 1 + next() % 3);
            for (int k = 0; k < 26; ++k)
                f32(lights, sane(16.0f));
        }
        noise(lights, next() % 50);
        chunk(levelFile, 6, lights);
    }

    // level.cform: the collision's vertices and triangles, each with its game material.
    std::string cform;
    {
        const std::uint32_t vertices = 30 + next() % 100;
        const std::uint32_t faces = 20 + next() % 200;
        u32(cform, 4);
        u32(cform, vertices);
        u32(cform, faces);
        noise(cform, 24);
        for (std::uint32_t i = 0; i < vertices * 3; ++i)
            f32(cform, sane(8.0f));
        for (std::uint32_t i = 0; i < faces; ++i)
        {
            for (int k = 0; k < 3; ++k)
            {
                const std::uint32_t corner = next() % vertices;
                u32(cform, next() % 40 == 0 ? vertices + corner : corner);
            }
            const std::uint32_t material = next() % 5;
            u32(cform, material | ((next() & 0x3FFFFu) << 14));
        }
        if (next() % 15 == 0)
            cform.resize(cform.size() - 1 - next() % 40);
    }

    return {levelFile, geom, cform};
}

std::string DumpLevelSeed(const std::string& seedText)
{
    using namespace noolith;
    namespace fs = std::filesystem;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const MadeUpLevel made = MakeUpLevel(state);
    const std::string& levelFile = made.level;
    const std::string& geom = made.geom;
    const std::string& cform = made.cform;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };

    // The install: what marks the game, and the level's files loose under gamedata.
    const fs::path root = ScratchFolder("level-" + seedText);
    const fs::path install = root / "install";
    WriteMadeUp(install / "fsgame.ltx", "; made up\n");
    static const char* const marks[] = {"bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"};
    WriteMadeUp(install / marks[next() % 3], "x");
    static const char* const levelNames[] = {"l01_made_up", "Zaton", "k00.marsh"};
    const std::string levelName = levelNames[next() % 3];
    const fs::path levels = install / "gamedata" / "levels";
    WriteMadeUp(levels / levelName / "level", levelFile);
    WriteMadeUp(levels / levelName / "level.geom", geom);
    if (next() % 5 != 0)
        WriteMadeUp(levels / levelName / "level.cform", cform);
    WriteMadeUp(levels / levelName / "terrain" / "terrain_made_up.dds", "x");
    WriteMadeUp(levels / "empty" / "level", "x");
    WriteMadeUp(levels / "deep" / "inner" / "level", "x");
    WriteMadeUp(levels / "nolevel" / "level.geom", "x");
    static const float cellSizes[] = {10000.0f, 2500.0f, 50000.0f};
    const float cellSize = cellSizes[next() % 3];
    const unsigned threads = next() % 3;

    std::string out;
    const auto found = IdentifyInstall(install);
    if (!found)
    {
        out += "not an install\n";
    }
    else
    {
        try
        {
            const VirtualFileSystem vfs(*found);
            for (const std::string& name : ListLevels(vfs))
            {
                out += "listed ";
                Escape(name, out);
                out += "\n";
            }
            DumpOneLevel(vfs, levelName, cellSize, threads, true, true, root / "out", out);
            DumpOneLevel(vfs, "empty", cellSize, threads, false, true, root / "out", out);
            DumpOneLevel(vfs, "nowhere", cellSize, threads, false, true, root / "out", out);
        }
        catch (const std::exception& e)
        {
            out += "no game data: ";
            Escape(e.what(), out);
            out += "\n";
        }
    }
    std::error_code ec;
    fs::remove_all(root, ec);
    return out;
}

std::string DumpLevels(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    std::string out;
    const std::filesystem::path root = ScratchFolder("levels");
    try
    {
        const VirtualFileSystem vfs(*install);
        for (const std::string& name : ListLevels(vfs))
            DumpOneLevel(vfs, name, 10000.0f, 0, false, false, root, out);
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    std::error_code ec;
    std::filesystem::remove_all(root, ec);
    return out;
}

// --- the conversion of an install

// A manifest's text with what differs from run to run taken out: the seconds, and whatever
// `masks` names (the install's folder, the fingerprints: they have the files' times in them).
std::string MaskedManifest(const std::filesystem::path& outRoot, const std::vector<std::pair<std::string, std::string>>& masks)
{
    const noolith::Bytes data = ReadBytes(noolith::PathToUtf8(outRoot / "manifest.json"));
    std::string text(data.begin(), data.end());
    for (const auto& [from, to] : masks)
    {
        if (from.empty())
            continue;
        for (std::size_t at = text.find(from); at != std::string::npos; at = text.find(from, at + to.size()))
            text.replace(at, from.size(), to);
    }
    const std::string key = "\"seconds\": ";
    const std::size_t seconds = text.find(key);
    if (seconds != std::string::npos)
    {
        const std::size_t end = text.find(',', seconds);
        if (end != std::string::npos)
            text.replace(seconds + key.size(), end - seconds - key.size(), "S");
    }
    return text;
}

void DumpStatus(const std::filesystem::path& outRoot, const std::string& fingerprint, const std::string& label, std::string& out)
{
    const noolith::DataStatus status = noolith::ReadDataStatus(outRoot, fingerprint);
    char steps[16];
    std::snprintf(steps, sizeof(steps), "%08x", status.outdatedSteps);
    out += "status " + label + ": ";
    out += status.state == noolith::DataState::Missing ? "missing" : status.state == noolith::DataState::Outdated ? "outdated" : "current";
    out += std::string(" outdated ") + steps + " converter [" + status.converter + "] changed " + (status.sourceChanged ? "1" : "0") + "\n";
}

void DumpConvertedFrom(const std::filesystem::path& outRoot, const std::filesystem::path& root, std::string& out)
{
    const auto from = noolith::ConvertedFrom(outRoot);
    if (!from)
    {
        out += "from nothing\n";
        return;
    }
    std::string where = noolith::PathToUtf8(from->root.lexically_relative(root));
    std::replace(where.begin(), where.end(), '\\', '/');
    out += std::string("from ") + noolith::ToShortString(from->game) + " " + where + "\n";
}

// One run of the conversion into a folder: its report, how its progress was told, every file
// in the folder afterwards, the indexes and the manifest.
void DumpConvertRun(const noolith::VirtualFileSystem& vfs, const std::filesystem::path& outRoot, const std::string& label, std::uint32_t steps,
    const std::string& pattern, const std::vector<std::string>& levels, bool glb, bool enhance, unsigned threads,
    const std::vector<std::pair<std::string, std::string>>& masks, std::string& out)
{
    using namespace noolith;
    char stepsText[16];
    std::snprintf(stepsText, sizeof(stepsText), "%08x", steps);
    out += "run " + label + ": steps " + stepsText + " pattern ";
    Escape(pattern, out);
    out += " levels";
    for (const std::string& level : levels)
    {
        out += " ";
        Escape(level, out);
    }
    out += std::string(" glb ") + (glb ? "1" : "0") + " enhance " + (enhance ? "1" : "0") + " threads " + std::to_string(threads) + "\n";
    ConversionOptions options;
    options.steps = steps;
    options.pattern = pattern;
    options.levels = levels;
    options.writeGlb = glb;
    options.enhanceTextures = enhance;
    options.threads = threads;
    std::map<std::string, std::pair<std::vector<std::size_t>, std::size_t>> told;
    std::mutex mutex;
    options.progress = [&told, &mutex](const std::string& step, std::size_t done, std::size_t total) {
        std::lock_guard<std::mutex> lock(mutex);
        auto& of = told[step];
        of.first.push_back(done);
        of.second = total;
    };
    try
    {
        const ConversionReport report = ConvertInstall(vfs, outRoot, options);
        for (const auto& [name, step] : report.steps)
        {
            out += "step " + name + " converted " + std::to_string(step.converted) + " failed " + std::to_string(step.failed) + " bytes "
                + std::to_string(step.bytesOut) + "\n";
            for (const std::string& error : step.errors)
            {
                out += "error ";
                Escape(error, out);
                out += "\n";
            }
        }
        out += "warnings " + std::to_string(report.warnings.size()) + "\n";
        for (const std::string& warning : report.warnings)
        {
            Escape(warning, out);
            out += "\n";
        }
    }
    catch (const std::exception& e)
    {
        out += "threw ";
        Escape(e.what(), out);
        out += "\n";
    }
    // (The threads tell their progress in any order: each count once is what has to hold.)
    for (auto& [name, of] : told)
    {
        std::sort(of.first.begin(), of.first.end());
        bool each = true;
        for (std::size_t i = 0; i < of.first.size(); ++i)
            each = each && of.first[i] == i + 1;
        out += "progress " + name + " " + std::to_string(of.first.size()) + " of " + std::to_string(of.second) + (each ? " each once\n" : " NOT each once\n");
    }
    // Every file but the manifest (the times in it differ from run to run), which follows as text.
    std::string folder;
    DumpFolder(outRoot, folder);
    const std::size_t manifest = folder.find("\nmanifest.json\t");
    if (manifest != std::string::npos)
        folder.erase(manifest, folder.find('\n', manifest + 1) - manifest);
    out += folder;
    for (const char* index : {"models.json", "animations.json", "physics.json"})
    {
        out += std::string("index ") + index + "\n";
        const Bytes text = ReadBytes(PathToUtf8(outRoot / index));
        out.append(text.begin(), text.end());
    }
    out += "manifest\n" + MaskedManifest(outRoot, masks);
}

std::string DumpConvertSeed(const std::string& seedText)
{
    using namespace noolith;
    namespace fs = std::filesystem;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    // The level first (its maker takes the numbers it needs).
    const MadeUpLevel level = MakeUpLevel(state);
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto u16 = [](std::string& f, std::uint32_t v) {
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v)));
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> 8)));
    };
    auto u32 = [](std::string& f, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k))));
    };
    auto f32 = [&u32](std::string& f, float v) {
        std::uint32_t bits;
        std::memcpy(&bits, &v, 4);
        u32(f, bits);
    };
    auto noise = [&next](std::uint32_t count) {
        std::string f;
        for (std::uint32_t i = 0; i < count; ++i)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
        return f;
    };
    // A number a float holds exactly: -2000..2000 over `scale`.
    auto sane = [&next](float scale) {
        const int v = static_cast<int>(next() % 4001) - 2000;
        return static_cast<float>(v) / scale;
    };
    auto chunk = [&u32](std::uint32_t id, const std::string& data) {
        std::string to;
        u32(to, id);
        u32(to, static_cast<std::uint32_t>(data.size()));
        to += data;
        return to;
    };
    auto header = [](char kind) { return std::string{'\x04', kind, '\0', '\0'}; };

    // A model's texture and shader (OGF_TEXTURE): a name that is not ASCII among them, and
    // shaders of every way of blending.
    auto makeTexture = [&next] {
        static const char* const textures[] = {"wood\\wood_board1", "act\\act_stalker", "Prop\\Prop_Barrel.dds", "detail\\detail_\xf2\xf0\xe0\xe2\xe0",
            "a,b\\c"};
        static const char* const shaders[] = {"default", "def_shaders\\def_aref", "models\\lightplanes", "effects\\wallmark", "glass", "Models/Model"};
        std::string texture = textures[next() % 5];
        texture.push_back('\0');
        texture += shaders[next() % 6];
        texture.push_back('\0');
        return texture;
    };
    // A static leaf: vertices with a normal and one UV set, and triangles between them.
    auto makeLeaf = [&]() -> std::string {
        const std::string texture = makeTexture();
        const std::uint32_t count = 4 + next() % 6;
        std::string vertices;
        u32(vertices, 0x112);
        u32(vertices, count);
        for (std::uint32_t i = 0; i < count; ++i)
        {
            for (int k = 0; k < 3; ++k)
                f32(vertices, sane(8.0f));
            f32(vertices, 0.0f);
            f32(vertices, 1.0f);
            f32(vertices, 0.0f);
            for (int k = 0; k < 2; ++k)
                f32(vertices, sane(100.0f));
        }
        const std::uint32_t corners = 3 * (1 + next() % 4);
        std::string indices;
        u32(indices, corners);
        for (std::uint32_t i = 0; i < corners; ++i)
            u16(indices, next() % count);
        return chunk(1, header('\0')) + chunk(2, texture) + chunk(3, vertices) + chunk(4, indices);
    };
    // A static model: a leaf, two under a hierarchy, or one of three that cannot be read.
    auto makeStatic = [&]() -> std::string {
        const std::uint32_t variant = next() % 6;
        if (variant < 4)
            return makeLeaf();
        if (variant == 4)
        {
            const std::string first = makeLeaf();
            const std::string second = makeLeaf();
            return chunk(1, header('\x01')) + chunk(9, chunk(0, first) + chunk(1, second));
        }
        const std::uint32_t broken = next() % 3;
        if (broken == 0)
            return noise(40);
        if (broken == 1)
            return chunk(1, std::string{'\x02', '\0', '\0', '\0'});
        std::string leaf = makeLeaf();
        leaf.resize(leaf.size() / 2);
        return leaf;
    };
    // A skeleton: up to three bones with their physics (a mass that is not a number now and
    // then), one skinned leaf, and sometimes user data, motion references of either kind, no
    // physics at all, or a file cut short.
    auto makeSkeleton = [&]() -> std::string {
        static const char* const boneNames[] = {"Root", "Arm", "Hand"};
        static const char* const parents[] = {"", "root", "arm"};
        static const char* const materials[] = {"objects\\metal", "default_object", "Creatures/Actor"};
        const std::uint32_t bones = 1 + next() % 3;
        std::string names;
        u32(names, bones);
        for (std::uint32_t b = 0; b < bones; ++b)
        {
            names += boneNames[b];
            names.push_back('\0');
            names += parents[b];
            names.push_back('\0');
            names.append(60, '\0');
        }
        std::string ik;
        for (std::uint32_t b = 0; b < bones; ++b)
        {
            u32(ik, 1);
            ik += materials[next() % 3];
            ik.push_back('\0');
            u16(ik, next() % 4);
            u16(ik, next() % 8);
            for (int k = 0; k < 9; ++k)
                f32(ik, sane(2000.0f));
            for (int k = 0; k < 18; ++k)   // the box's centre and half size, the sphere, the cylinder
                f32(ik, sane(100.0f));
            u32(ik, next() % 6);
            for (int k = 0; k < 12; ++k)
                f32(ik, sane(100.0f));
            for (int k = 0; k < 2; ++k)
                f32(ik, sane(10.0f));
            u32(ik, next() % 4);
            for (int k = 0; k < 3; ++k)
                f32(ik, sane(1.0f));
            for (int k = 0; k < 6; ++k)
                f32(ik, sane(500.0f));
            const std::uint32_t odd = next() % 8;
            if (odd == 0)
                u32(ik, 0x7F800000u);
            else if (odd == 1)
                u32(ik, 0x7FC00000u);
            else
                f32(ik, sane(4.0f));
            for (int k = 0; k < 3; ++k)
                f32(ik, sane(100.0f));
        }
        const std::uint32_t count = 3 + next() % 4;
        std::string vertices;
        u32(vertices, 2);
        u32(vertices, count);
        for (std::uint32_t i = 0; i < count; ++i)
        {
            u16(vertices, next() % bones);
            u16(vertices, next() % bones);
            for (int k = 0; k < 3; ++k)
                f32(vertices, sane(8.0f));
            static const float frame[9] = {0.0f, 0.0f, 1.0f, 1.0f, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f};
            for (const float v : frame)
                f32(vertices, v);
            f32(vertices, static_cast<float>(next() % 5) / 4.0f);
            for (int k = 0; k < 2; ++k)
                f32(vertices, sane(100.0f));
        }
        const std::uint32_t corners = 3 * (1 + next() % 3);
        std::string indices;
        u32(indices, corners);
        for (std::uint32_t i = 0; i < corners; ++i)
            u16(indices, next() % count);
        const std::string texture = makeTexture();
        const std::string leaf = chunk(1, header('\x05')) + chunk(2, texture) + chunk(3, vertices) + chunk(4, indices);
        std::string file = chunk(1, header('\x03')) + chunk(13, names);
        if (next() % 5 != 0)
            file += chunk(16, ik);
        if (next() % 2 == 0)
            file += chunk(17, "[x]\r\nk = v\r\n");
        const std::uint32_t refs = next() % 3;
        if (refs == 1)
        {
            std::string list;
            u32(list, 2);
            list += "actors\\a";
            list.push_back('\0');
            list += "actors\\b";
            list.push_back('\0');
            file += chunk(24, list);
        }
        else if (refs == 2)
        {
            std::string list = "actors\\stalker_animation,actors\\b";
            list.push_back('\0');
            file += chunk(19, list);
        }
        file += chunk(9, chunk(0, leaf));
        if (next() % 7 == 0)
            file.resize(file.size() * 3 / 4);
        return file;
    };
    // Motions: two bones in one partition and one motion of two frames (a name that is not
    // ASCII among them); a version that is refused, half a file or noise now and then.
    auto makeOmf = [&]() -> std::string {
        static const char* const motionNames[] = {"Idle_0", "Walk_Fwd", "\xe1\xe5\xe3"};
        const std::string name = motionNames[next() % 3];
        std::string params;
        u16(params, next() % 9 == 0 ? 5u : 4u);
        u16(params, 1);
        params += "Body";
        params.push_back('\0');
        u16(params, 2);
        params += "Root";
        params.push_back('\0');
        u32(params, 0);
        params += "Arm";
        params.push_back('\0');
        u32(params, 1);
        u16(params, 1);
        params += name;
        params.push_back('\0');
        u32(params, next() % 256);
        u16(params, 0);
        u16(params, 0);
        for (int k = 0; k < 4; ++k)
            f32(params, sane(100.0f));
        u32(params, 1);
        params += "step\r\n";
        u32(params, 1);
        f32(params, 0.1f);
        f32(params, 0.2f);
        std::string motion = name;
        motion.push_back('\0');
        u32(motion, 2);
        motion.push_back('\x02');   // the root: one rotation, no translation keys
        for (int k = 0; k < 4; ++k)
            u16(motion, next());
        for (int k = 0; k < 3; ++k)
            f32(motion, sane(100.0f));
        motion.push_back('\x01');   // the arm: a rotation and a translation for each frame
        u32(motion, 0);
        for (int k = 0; k < 8; ++k)
            u16(motion, next());
        u32(motion, 0);
        motion += noise(6);
        for (int k = 0; k < 6; ++k)
            f32(motion, sane(100.0f));
        std::string count;
        u32(count, 1);
        std::string file = chunk(15, params) + chunk(14, chunk(0, count) + chunk(1, motion));
        const std::uint32_t fault = next() % 6;
        if (fault == 0)
            file.resize(file.size() / 2);
        else if (fault == 1)
            file = noise(30);
        return file;
    };
    // A small block-compressed texture with noise for pixels.
    auto makeDds = [&]() -> std::string {
        auto put = [](std::string& f, std::size_t o, std::uint32_t v) {
            for (int k = 0; k < 4; ++k)
                f[o + static_cast<std::size_t>(k)] = static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k)));
        };
        const std::uint32_t w = 4u << (next() % 2);
        const std::uint32_t h = 4u << (next() % 2);
        const bool dxt5 = next() % 2 == 0;
        std::string f(128, '\0');
        std::memcpy(f.data(), "DDS ", 4);
        put(f, 4, 124);
        put(f, 8, 0x1007);
        put(f, 12, h);
        put(f, 16, w);
        put(f, 28, 1);
        put(f, 76, 32);
        put(f, 80, 0x4);
        std::memcpy(&f[84], dxt5 ? "DXT5" : "DXT1", 4);
        f += noise((w / 4) * (h / 4) * (dxt5 ? 16u : 8u));
        return f;
    };

    // The install: what marks the game, and loose files under gamedata for every step.
    const fs::path root = ScratchFolder("convert-" + seedText);
    const fs::path install = root / "install";
    WriteMadeUp(install / "fsgame.ltx", "; made up\n");
    static const char* const marks[] = {"bin/XR_3DA.exe", "bin/xrEngine.exe", "Stalker-COP.exe"};
    WriteMadeUp(install / marks[next() % 3], "x");
    static const char* const levelNames[] = {"l01_made_up", "zaton"};
    const std::string levelName = levelNames[next() % 2];
    const fs::path gamedata = install / "gamedata";
    WriteMadeUp(gamedata / "textures/wood/wood_board1.dds", makeDds());
    WriteMadeUp(gamedata / "textures/act/act_stalker.dds", makeDds());
    WriteMadeUp(gamedata / "textures/ui/ui_common.dds", makeDds());
    WriteMadeUp(gamedata / "textures/prop/broken.dds", noise(50));
    WriteMadeUp(gamedata / "meshes/props/box.ogf", makeStatic());
    WriteMadeUp(gamedata / "meshes/props/barrel.ogf", makeStatic());
    WriteMadeUp(gamedata / "meshes/actors/stalker.ogf", makeSkeleton());
    WriteMadeUp(gamedata / "meshes/actors/zombie.ogf", makeSkeleton());
    WriteMadeUp(gamedata / "levels" / levelName / "meshes/brk.ogf", makeStatic());
    WriteMadeUp(gamedata / "meshes/readme.txt", "not a model\n");
    WriteMadeUp(gamedata / "meshes/actors/stalker.omf", makeOmf());
    WriteMadeUp(gamedata / "meshes/actors/extra.omf", makeOmf());
    WriteMadeUp(gamedata / "levels" / levelName / "level", level.level);
    WriteMadeUp(gamedata / "levels" / levelName / "level.geom", level.geom);
    WriteMadeUp(gamedata / "levels" / levelName / "level.cform", level.cform);
    WriteMadeUp(gamedata / "levels/empty/level", "x");

    // Text: Windows-1251 and UTF-8, and XML declarations of every kind (the encoding in other
    // letters, said to be UTF-8 already, past the 200 bytes that are searched, and with the
    // 200th byte in the middle of a letter).
    const std::string hello = "\xcf\xf0\xe8\xe2\xe5\xf2";   // in Windows-1251
    WriteMadeUp(gamedata / "configs/system.ltx", "[actor]\nname = " + hello + " ; a comment\n");
    const std::uint32_t declaration = next() % 5;
    std::string xml;
    if (declaration == 0)
        xml = "<?xml version=\"1.0\" encoding=\"windows-1251\" ?>\n<w>" + hello + "</w>\n";
    else if (declaration == 1)
        xml = "<?xml version='1.0' Encoding=\"WINDOWS-1251\"?>\n<w>" + hello + "</w>\n";
    else if (declaration == 2)
        xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<w>\xd0\x9f\xd1\x80</w>\n";
    else if (declaration == 3)
        xml = "<!--" + std::string(185, 'x') + "-->\n<?xml version=\"1.0\" encoding=\"windows-1251\"?>\n<w/>\n";
    else
    {
        xml = "a";
        for (int i = 0; i < 20; ++i)
            xml += hello;
        xml += "<?xml encoding=\"windows-1251\"?>\n";
    }
    WriteMadeUp(gamedata / "configs/ui/ui_main.xml", xml);
    {
        std::string early = "b";
        for (int i = 0; i < 10; ++i)
            early += hello;
        WriteMadeUp(gamedata / "configs/text/rus/strings.xml", early + "<?xml encoding=\"windows-1251\"?><string_table/>\n");
    }
    WriteMadeUp(gamedata / "configs/empty.xml", "");
    WriteMadeUp(gamedata / "configs/gameplay/.ltx", hello + "\n");
    WriteMadeUp(gamedata / "configs/blob.bin", noise(50));
    WriteMadeUp(gamedata / "configs/noext", noise(20));
    WriteMadeUp(gamedata / "config/old_style.ltx", "[old]\n");
    WriteMadeUp(gamedata / "scripts/_g.script", "-- " + hello + "\nfunction f() end\n");
    WriteMadeUp(gamedata / "scripts/notes.TXT", hello + "\r\n");
    WriteMadeUp(gamedata / "scripts/lib.lua", "x = 1\n");
    WriteMadeUp(gamedata / "scripts/stalker_tools.dat", noise(10));

    // What is copied as it is, and what is not.
    WriteMadeUp(gamedata / "game.graph", noise(30));
    WriteMadeUp(gamedata / "sounds/weapons/shot.ogg", noise(40));
    WriteMadeUp(gamedata / "spawns/all.spawn", noise(40));
    WriteMadeUp(gamedata / "ai/alife.x", noise(8));
    WriteMadeUp(gamedata / "anims/cam.anm", noise(8));
    WriteMadeUp(gamedata / "video/intro.ogm", noise(16));
    WriteMadeUp(gamedata / "clip.mp4", noise(16));
    WriteMadeUp(gamedata / "shaders.xr", noise(16));
    WriteMadeUp(gamedata / "textures/ui/ui_font.ini", "[symbol_coords]\n");
    WriteMadeUp(gamedata / "textures/ui/skipped.txt", "x");
    WriteMadeUp(gamedata / "other.bin", "x");
    for (const char* name : {"level.ai", "level.game", "level.spawn", "level.other", "level_rs.spawn", "stalker.details"})
        WriteMadeUp(gamedata / "levels" / levelName / name, noise(12));

    const bool enhance = next() % 4 == 0;
    const bool glb = next() % 2 == 0;
    const unsigned threads = next() % 3;
    const std::uint32_t someSteps = (next() % 128) | StepModels;
    static const char* const patterns[] = {"*stalker*", "meshes\\props\\*", "configs\\*", "*.ogf"};
    const std::string somePattern = patterns[next() % 4];
    const bool twoLevels = next() % 2 == 0;
    const std::uint32_t there = next() % 8;
    const std::uint32_t ontoSteps = (1u << (next() % 7)) | StepText;
    const bool ontoLimited = next() % 3 == 0;

    std::string out;
    const auto found = IdentifyInstall(install);
    if (!found)
    {
        out += "not an install\n";
    }
    else
    {
        try
        {
            const std::string fingerprint = VirtualFileSystem::SourceFingerprint(*found);
            const std::string source = JsonEscape(PathToUtf8(found->root));
            std::vector<std::pair<std::string, std::string>> masks = {{source, "ROOT"}, {fingerprint, "FP1"}};
            const fs::path out1 = root / "out1";
            {
                const VirtualFileSystem vfs(*found);
                // Everything; then some steps for some files on top; then a level by its name.
                DumpStatus(out1, "", "before", out);
                DumpConvertRun(vfs, out1, "all", StepAll, "*", {}, glb, enhance, threads, masks, out);
                DumpStatus(out1, "", "all, not compared", out);
                DumpStatus(out1, fingerprint, "all, the same source", out);
                DumpStatus(out1, "0123456789abcdef", "all, another source", out);
                DumpConvertedFrom(out1, root, out);
                DumpConvertRun(vfs, out1, "some", someSteps, somePattern, {}, false, enhance, threads, masks, out);
                DumpStatus(out1, fingerprint, "some", out);
                std::vector<std::string> levels;
                if (twoLevels)
                    levels.push_back("nowhere");
                levels.push_back(levelName);
                DumpConvertRun(vfs, out1, "levels", StepLevels | StepCopy, "*", levels, glb, false, threads, masks, out);
                DumpStatus(out1, fingerprint, "levels", out);
                // Some files into a folder with nothing in it: no step is whole.
                DumpConvertRun(vfs, root / "out2", "fresh", StepModels | StepAnimations | StepPhysics | StepText | StepCopy, somePattern, {}, false,
                    false, threads, masks, out);
                DumpStatus(root / "out2", fingerprint, "fresh", out);

                // Onto a manifest that is already there: not one, another format, the old layout
                // (current and too old), the new one (whole, mixed, with odd numbers), empty.
                static const char* const stepNames[] = {"textures", "models", "animations", "physics", "levels", "text", "copy"};
                const std::string head = "{\"format\": \"noolith-converted-data\", ";
                std::string before;
                if (there == 0)
                    before = "not a manifest";
                else if (there == 1)
                    before = "{\"format\": \"something-else\", \"manifestVersion\": 2, \"steps\": {\"models\": {\"converter\": \"0.4.3\", \"complete\": true}}}";
                else if (there == 2 || there == 3)
                {
                    before = head + "\"converter\": \"" + (there == 2 ? "0.4.3" : "0.4.0") + "\", \"source\": \"" + source + "\", \"steps\": {";
                    for (std::size_t i = 0; i < 7; ++i)
                        before += std::string(i ? ", " : "") + "\"" + stepNames[i] + "\": {\"converted\": 3, \"failed\": 1, \"bytes\": 100}";
                    before += "}}";
                }
                else if (there == 4)
                {
                    before = head + "\"manifestVersion\": 2, \"steps\": {";
                    for (std::size_t i = 0; i < 7; ++i)
                        before += std::string(i ? ", " : "") + "\"" + stepNames[i] + "\": {\"converter\": \"0.4.3\", \"complete\": true, \"sourceFingerprint\": \""
                            + fingerprint + "\", \"converted\": 7.5, \"failed\": 2.9, \"bytes\": 1e15}";
                    before += "}}";
                }
                else if (there == 5)
                    before = head + "\"manifestVersion\": 2, \"steps\": {\"textures\": {\"converter\": \"0.4.0\", \"complete\": true}, "
                        "\"models\": {\"converter\": \"0.4.0\", \"complete\": true}, \"animations\": {\"converter\": \"9.9\", \"complete\": true}, "
                        "\"physics\": {\"converter\": \"0.4.3\", \"complete\": false}, "
                        "\"levels\": {\"converter\": \"0.4.3\", \"complete\": true, \"sourceFingerprint\": \"aaaa\"}, "
                        "\"text\": {\"converter\": 5, \"complete\": \"yes\"}, \"copy\": \"not an object\", "
                        "\"bogus\": {\"converter\": \"0.4.3\", \"complete\": true}}}";
                else if (there == 6)
                {
                    before = head + "\"manifestVersion\": 3, \"source\": \"" + source + "/nowhere\", \"steps\": {";
                    for (std::size_t i = 0; i < 7; ++i)
                        before += std::string(i ? ", " : "") + "\"" + stepNames[i] + "\": {\"converter\": \"0.4.3\", \"complete\": true, \"converted\": \"many\"}";
                    before += "}}";
                }
                const fs::path out3 = root / "out3";
                WriteMadeUp(out3 / "manifest.json", before);
                DumpStatus(out3, "", "there, not compared", out);
                DumpStatus(out3, fingerprint, "there, the same source", out);
                DumpConvertedFrom(out3, root, out);
                DumpConvertRun(vfs, out3, "onto", ontoSteps, ontoLimited ? somePattern : "*", {}, false, false, threads, masks, out);
                DumpStatus(out3, fingerprint, "onto", out);
            }

            // The install changes: what was converted from it as it was is out of date, and a
            // run limited to some files does not make a step whole again.
            WriteMadeUp(gamedata / "configs/added.ltx", "[added]\n");
            const std::string changed = VirtualFileSystem::SourceFingerprint(*found);
            out += std::string("fingerprint ") + (changed != fingerprint ? "changed" : "the same") + "\n";
            masks.emplace_back(changed, "FP2");
            DumpStatus(out1, changed, "source changed", out);
            const VirtualFileSystem vfs(*found);
            DumpConvertRun(vfs, out1, "text again", StepText, "*", {}, false, false, threads, masks, out);
            DumpStatus(out1, changed, "text again", out);
            DumpConvertRun(vfs, out1, "models limited", StepModels, "*stalker*", {}, false, false, threads, masks, out);
            DumpStatus(out1, changed, "models limited", out);
        }
        catch (const std::exception& e)
        {
            out += "no game data: ";
            Escape(e.what(), out);
            out += "\n";
        }
    }
    std::error_code ec;
    fs::remove_all(root, ec);
    return out;
}

// An install converted but for its textures and levels, then a few textures and one level.
std::string DumpConvertInstall(const std::string& folder)
{
    using namespace noolith;
    const auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        return "not an install\n";
    std::string out;
    const std::filesystem::path root = ScratchFolder("conversion");
    try
    {
        const VirtualFileSystem vfs(*install);
        const std::string fingerprint = VirtualFileSystem::SourceFingerprint(*install);
        const std::vector<std::pair<std::string, std::string>> masks = {{JsonEscape(PathToUtf8(install->root)), "ROOT"}, {fingerprint, "FP1"}};
        DumpStatus(root, fingerprint, "before", out);
        DumpConvertRun(vfs, root, "all but textures and levels", StepModels | StepAnimations | StepPhysics | StepText | StepCopy, "*", {}, false, false,
            0, masks, out);
        DumpConvertRun(vfs, root, "some textures", StepTextures, "textures\\ui\\ui_c*", {}, false, false, 0, masks, out);
        const std::vector<std::string> levels = ListLevels(vfs);
        if (!levels.empty())
            DumpConvertRun(vfs, root, "one level", StepLevels, "*", {levels.front()}, false, false, 0, masks, out);
        DumpStatus(root, fingerprint, "after", out);
        DumpConvertedFrom(root, install->root.parent_path(), out);
    }
    catch (const std::exception&)
    {
        out += "no game data\n";
    }
    std::error_code ec;
    std::filesystem::remove_all(root, ec);
    return out;
}

// --- the game's rules (Game/Items, Trade, Upgrades, Detector)

// A float as its bits; every not-a-number as one (which of them an operation gives is the
// processor's business).
std::string Num(float value)
{
    return std::isnan(value) ? "nan" : Bits(value);
}

// A game folder's configs: its "configs" or "config" folder, or the folder itself.
std::string ConfigFolderOf(const std::string& folder)
{
    std::error_code ec;
    for (const char* name : {"configs", "config"})
        if (std::filesystem::is_directory(noolith::PathFromUtf8(folder) / name, ec))
            return folder + "/" + name;
    return folder;
}

noolith::Ini ParseMadeUp(const std::string& text)
{
    return noolith::Ini(text, "", [](const std::string&, std::string&) { return false; },
        [](const std::string&, const std::string&) { return std::vector<std::string>(); });
}

using Next = std::function<std::uint32_t()>;

// Values as a config might have them: numbers of every shape, words, lists, nothing.
const std::vector<std::string>& MadeUpValues()
{
    static const std::vector<std::string> values = {"0", "1", "2", "3", "7", "12", "0.5", "0.05", "1.5", "-0.25", "30", "100", "1e2", "-7.9", " 4 ", "0x10",
        "2147483648", "-3000000000", "abc", "true", "on", "false", "1, 2", "0.3,0.7", "0.05, 2, 9", ",", "nan", "inf", "1.0f", ""};
    return values;
}

// Sections <prefix>0, <prefix>1, ...: each perhaps a child of an earlier one, with one in `oneIn`
// of `lines`, most of them with a value.
std::string MadeUpSections(const Next& next, const std::string& prefix, std::uint32_t count, const std::vector<std::string>& lines, std::uint32_t oneIn)
{
    const std::vector<std::string>& values = MadeUpValues();
    std::string text;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        text += "[" + prefix + std::to_string(i) + "]";
        if (i > 0 && next() % 3 == 0)
            text += ":" + prefix + std::to_string(next() % i);
        text += "\n";
        for (const std::string& line : lines)
        {
            if (next() % oneIn != 0)
                continue;
            text += line;
            if (next() % 8 != 0)
                text += " = " + values[next() % values.size()];
            text += "\n";
        }
    }
    return text;
}

void DumpFloatMap(const char* label, const std::map<std::string, float>& map, std::string& out)
{
    out += label;
    for (const auto& [name, value] : map)
    {
        out += " ";
        Escape(name, out);
        out += "=" + Num(value);
    }
    out += "\n";
}

// Every section of a config as an item: all it is read as, or that it is none.
void DumpItemsOf(const noolith::Ini& system, std::string& out)
{
    using namespace noolith::game;
    const ItemCatalogue catalogue(&system);
    std::size_t items = 0;
    for (const auto& section : system.Sections())
    {
        const ItemInfo* i = catalogue.Get(section->name);
        if (!i)
            continue;
        ++items;
        out += "item ";
        Escape(i->section, out);
        out += " class ";
        Escape(i->className, out);
        out += " kind " + std::to_string(static_cast<int>(i->kind)) + " name ";
        Escape(i->name, out);
        out += " short ";
        Escape(i->nameShort, out);
        out += " description ";
        Escape(i->description, out);
        out += "\n grid " + std::to_string(i->gridX) + " " + std::to_string(i->gridY) + " " + std::to_string(i->gridWidth) + " " + std::to_string(i->gridHeight)
            + " weight " + Num(i->weight) + " cost " + Num(i->cost) + " slot " + std::to_string(i->slot) + " belt " + (i->belt ? "1" : "0") + " quest "
            + (i->questItem ? "1" : "0") + " condition " + (i->usingCondition ? "1" : "0") + " ruck " + (i->defaultToRuck ? "1" : "0") + " weapon "
            + (i->IsWeapon() ? "1" : "0") + "\n magazine " + std::to_string(i->magSize) + " " + std::to_string(i->ammoElapsed) + " ammo";
        for (const std::string& name : i->ammoClasses)
        {
            out += " ";
            Escape(name, out);
        }
        out += " grenades";
        for (const std::string& name : i->grenadeClasses)
        {
            out += " ";
            Escape(name, out);
        }
        out += " modes ";
        Escape(i->fireModes, out);
        out += " box " + std::to_string(i->boxSize) + "\n eat " + std::to_string(i->portions) + " " + Num(i->eatHealth) + " " + Num(i->eatPower) + " "
            + Num(i->eatMaxPower) + " " + Num(i->eatSatiety) + " " + Num(i->eatRadiation) + " " + Num(i->eatAlcohol) + " " + Num(i->woundsHeal) + " "
            + Num(i->boostTime) + " sound ";
        Escape(i->useSound, out);
        out += " more " + Num(i->additionalWeight) + " " + std::to_string(i->artefactCount) + " " + Num(i->powerLoss) + " asked "
            + Num(i->Property("burn_protection")) + " " + Num(i->Property("health_restore")) + " " + Num(catalogue.Float(section->name, "cost", -1.0f)) + " ";
        Escape(catalogue.String(section->name, "class", "?"), out);
        out += "\n";
        DumpFloatMap(" boosts", i->boosts, out);
        DumpFloatMap(" properties", i->properties, out);
        // The same one the second time.
        if (catalogue.Get(section->name) != i)
            out += " NOT KEPT\n";
    }
    out += "items " + std::to_string(items) + " of " + std::to_string(system.SectionCount()) + " sections\n";
    const ItemCatalogue none;
    out += std::string("without a config ") + (none.Get("anything") ? "1" : "0") + " " + Num(none.Float("a", "b", 2.5f)) + " " + none.String("a", "b", "c") + "\n";
}

std::string DumpItems(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::string out;
    DumpItemsOf(system, out);
    return out;
}

std::string DumpItemSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const std::vector<std::string> lines = {"inv_grid_x", "inv_grid_y", "inv_grid_width", "inv_grid_height", "inv_name", "inv_name_short", "description",
        "inv_weight", "cost", "slot", "belt", "quest_item", "default_to_ruck", "use_condition", "ammo_mag_size", "ammo_elapsed", "ammo_class", "grenade_class",
        "fire_modes", "box_size", "eat_portions_num", "eat_health", "eat_power", "eat_max_power", "eat_satiety", "eat_radiation", "eat_alcohol", "wounds_heal_perc",
        "boost_time", "boost_health_restore", "boost_radiation_protection", "boost_", "use_sound", "burn_protection", "shock_protection", "radiation_protection",
        "chemical_burn_protection", "telepatic_protection", "strike_protection", "explosion_protection", "wound_protection", "fire_wound_protection",
        "health_restore_speed", "radiation_restore_speed", "satiety_restore_speed", "power_restore_speed", "bleeding_restore_speed", "additional_inventory_weight",
        "additional_inventory_weight2", "burn_immunity", "shock_immunity", "radiation_immunity", "telepatic_immunity", "chemical_burn_immunity", "strike_immunity",
        "explosion_immunity", "wound_immunity", "fire_wound_immunity", "artefact_count", "power_loss"};
    static const char* const classes[] = {"WP_PM", "WP_KNIFE", "WP_BINOC", "WP_SCOPE", "W_RPG7", "G_F1", "II_BOLT", "AMMO_S", "S_VOG25", "E_STLK", "E_HLMET",
        "ARTEFACT", "AF_MEDUZA", "S_FOOD", "II_MEDKI", "DET_ELIT", "D_SIMDET", "TORCH_S", "D_PDA", "O_PHYS_S", "wp_pm", ""};
    const std::uint32_t count = 6 + next() % 20;
    std::string text = MadeUpSections(next, "s", count, lines, 3);
    // Their classes, the grid most have, and where some keep their immunities.
    for (std::uint32_t i = 0; i < count; ++i)
    {
        text += "[c" + std::to_string(i) + "]:s" + std::to_string(i) + "\n";
        if (next() % 6 != 0)
            text += std::string("class = ") + classes[next() % 22] + "\n";
        if (next() % 4 != 0)
            text += "inv_grid_x = " + std::to_string(next() % 20) + "\n";
        if (next() % 3 == 0)
            text += "hit_absorbation_sect = s" + std::to_string(next() % (count + 2)) + "\n";
    }
    std::string out;
    DumpItemsOf(ParseMadeUp(text), out);
    return out;
}

// A trader's terms after one section was read as its buying, selling and showing list: every
// item of the section, and what each costs at made-up conditions, attitudes and discounts.
void DumpTradeSection(const noolith::Ini& lists, const std::string& section, const noolith::Ini& system, const Next& next, std::string& out)
{
    using namespace noolith::game;
    TradeParameters trader;
    trader.LoadDefaults(system);
    trader.Process(TradeParameters::Action::Buy, lists, section, system);
    trader.Process(TradeParameters::Action::Sell, lists, section, system);
    trader.ProcessShow(lists, section);
    out += "terms ";
    Escape(section, out);
    out += "\n";
    static const int attitudes[] = {-1000, -400, 0, 250, 1000, 5000, kNoTradeGoodwill};
    static const float conditions[] = {1.0f, 0.37f, 0.0f, 0.99f};
    static const float discounts[] = {1.0f, 0.8f, 1.25f, 0.0f};
    for (std::uint32_t i = 0, count = lists.LineCount(section); i <= count; ++i)
    {
        // (And one the section does not name, which the defaults decide.)
        const noolith::Ini::Item* line = nullptr;
        std::string name = "no_such_thing";
        if (i < count && lists.ReadLine(section, static_cast<int>(i), line) && line)
            name = line->name;
        const std::string* costText = system.ReadString(name, "cost");
        const float cost = costText ? static_cast<float>(std::atof(costText->c_str())) : 100.0f;
        Escape(name, out);
        for (const TradeParameters::Action action : {TradeParameters::Action::Buy, TradeParameters::Action::Sell})
        {
            const TradeFactors& factors = trader.Factors(action, name);
            out += std::string(" ") + (trader.Enabled(action, name) ? "1" : "0") + " " + Num(factors.friendFactor) + " " + Num(factors.enemyFactor);
            const int attitude = attitudes[next() % 7];
            const float condition = conditions[next() % 4];
            const float discount = discounts[next() % 4];
            out += " " + std::to_string(TradePrice(trader, action, name, cost, 1.0f, 0, 1.0f)) + " "
                + std::to_string(TradePrice(trader, action, name, cost, condition, attitude, discount));
        }
        out += std::string(" shown ") + (trader.Shown(name) ? "1" : "0") + "\n";
    }
    // The scripts' own default factors.
    trader.SetDefaults(TradeParameters::Action::Buy, 0.7f, 0.1f);
    out += "defaults " + Num(trader.Factors(TradeParameters::Action::Buy, "no_such_thing").friendFactor) + " "
        + std::to_string(TradePrice(trader, TradeParameters::Action::Buy, "no_such_thing", 1000.0f, 0.5f, 300, 1.0f)) + "\n";
}

// Every trade list of a game's configs (the files named trade*.ltx, wherever the game keeps
// them), each of its sections read as a trader's terms.
std::string DumpTrades(const std::string& folder)
{
    namespace fs = std::filesystem;
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::vector<std::string> files;
    const fs::path base = noolith::PathFromUtf8(configs);
    std::error_code ec;
    for (fs::recursive_directory_iterator it(base, ec), end; !ec && it != end; it.increment(ec))
    {
        if (!it->is_regular_file())
            continue;
        std::string name = noolith::PathToUtf8(it->path().lexically_relative(base));
        std::replace(name.begin(), name.end(), '\\', '/');
        const std::string file = noolith::Ini::Lower(noolith::PathToUtf8(it->path().filename()));
        if (file.rfind("trade", 0) == 0 && file.size() > 4 && file.compare(file.size() - 4, 4, ".ltx") == 0)
            files.push_back(name);
    }
    std::sort(files.begin(), files.end());
    std::string out = "trade lists " + std::to_string(files.size()) + "\n";
    for (const std::string& name : files)
    {
        const noolith::Ini lists = noolith::LoadIniFile(configs + "/" + name);
        out += "list " + name + " " + std::to_string(lists.SectionCount()) + "\n";
        for (const auto& section : lists.Sections())
            DumpTradeSection(lists, section->name, system, next, out);
    }
    return out;
}

std::string DumpTradeSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    // The game's items and its default factors (some missing, some odd).
    std::string systemText = "[trade]\n";
    for (const char* line : {"buy_price_factor_hostile", "buy_price_factor_friendly", "sell_price_factor_hostile", "sell_price_factor_friendly"})
        if (next() % 4 != 0)
            systemText += std::string(line) + " = " + values[next() % values.size()] + "\n";
    const std::uint32_t items = 3 + next() % 10;
    for (std::uint32_t i = 0; i < items; ++i)
    {
        systemText += "[item" + std::to_string(i) + "]\n";
        if (next() % 5 != 0)
            systemText += "cost = " + std::to_string(next() % 5000) + "\n";
    }
    // Lists: items with two factors, with one, named alone, with nothing after the sign, and
    // names the game does not have.
    std::string listText;
    const std::uint32_t sections = 1 + next() % 4;
    for (std::uint32_t s = 0; s < sections; ++s)
    {
        listText += "[list" + std::to_string(s) + "]\n";
        for (std::uint32_t i = 0; i < items + 2; ++i)
        {
            const std::uint32_t shape = next() % 7;
            if (shape == 0)
                continue;
            listText += "item" + std::to_string(i);
            if (shape == 1)
                listText += " = " + values[next() % values.size()];
            else if (shape == 2)
            {
                listText += " = 0." + std::to_string(next() % 100);
                listText += ", " + std::to_string(next() % 3);
                listText += "." + std::to_string(next() % 10);
            }
            else if (shape == 3)
            {
                listText += " = " + std::to_string(next() % 3);
                listText += "." + std::to_string(next() % 100);
            }
            else if (shape == 4)
                listText += " =";
            listText += "\n";
        }
    }
    const noolith::Ini system = ParseMadeUp(systemText);
    const noolith::Ini lists = ParseMadeUp(listText);
    std::string out;
    for (const auto& section : lists.Sections())
        DumpTradeSection(lists, section->name, system, next, out);
    DumpTradeSection(lists, "no_such_list", system, next, out);
    return out;
}

// Every item of a config that can be upgraded: its tree, then upgrades installed one after
// another under both games' rules, with scripts that answer by what they are asked.
void DumpUpgradesOf(const noolith::Ini& system, std::string& out)
{
    using namespace noolith::game;
    UpgradeManager manager(system);
    std::vector<std::string> ran;
    manager.host.precondition = [](const std::string& functor, const std::string& parameter, const std::string& section) {
        const std::size_t sum = (functor.size() + parameter.size() * 3 + section.size() * 5) % 9;
        return sum < 5 ? 0 : static_cast<int>(sum) - 5;
    };
    manager.host.effect = [&ran](const std::string& functor, const std::string& parameter, const std::string& section, bool loading) {
        ran.push_back(functor + "(" + parameter + "," + section + (loading ? ",loading)" : ")"));
    };
    manager.host.prerequisites = [](const std::string& functor, const std::string& parameter, const std::string& section) {
        return functor + "(" + parameter + ") for " + section;
    };
    static const char* const numbers[] = {"cost", "inv_weight", "hit_power", "cam_dispersion", "fire_dispersion_base", "rpm", "ammo_mag_size", "no_such_line"};
    static const char* const texts[] = {"scope_status", "silencer_status", "grenade_launcher_status", "ammo_class", "no_such_line"};
    std::size_t items = 0;
    for (const auto& section : system.Sections())
    {
        if (!system.LineExist(section->name, "upgrades") && !system.LineExist(section->name, "upgrade_scheme"))
            continue;
        ++items;
        const std::string& item = section->name;
        out += "item ";
        Escape(item, out);
        out += " scheme ";
        Escape(manager.Scheme(item), out);
        out += "\n";
        std::vector<std::string> ids;
        for (const UpgradeManager::Upgrade* u : manager.UpgradesOf(item))
        {
            ids.push_back(u->id);
            out += " upgrade ";
            for (const std::string* text : {&u->id, &u->group, &u->name, &u->description, &u->icon, &u->section, &u->preconditionFunctor, &u->preconditionParameter,
                     &u->effectFunctor, &u->effectParameter, &u->prereqFunctor, &u->prereqParameter})
            {
                Escape(*text, out);
                out += "|";
            }
            for (const std::string& effect : u->effects)
            {
                Escape(effect, out);
                out += ",";
            }
            out += "|";
            for (const std::string& property : u->properties)
            {
                Escape(property, out);
                out += ",";
            }
            out += "| " + std::to_string(u->schemeX) + " " + std::to_string(u->schemeY) + " known " + (u->known ? "1" : "0") + " ";
            const UpgradeManager::Upgrade* at = manager.ByIndex(item, u->schemeX, u->schemeY);
            Escape(at ? at->id : "-", out);
            out += " needs ";
            Escape(manager.Prerequisites(u->id), out);
            out += "\n";
        }
        for (const bool clearSky : {false, true})
        {
            manager.clearSkyRules = clearSky;
            std::vector<std::string> installed;
            manager.InitInstall(item, installed);
            out += clearSky ? " clear sky's rules, comes with" : " comes with";
            for (const std::string& id : installed)
            {
                out += " ";
                Escape(id, out);
            }
            out += "\n";
            for (const std::string& id : ids)
            {
                const int before = static_cast<int>(manager.CanInstall(item, installed, id));
                // (Known from here on: under the second rules every upgrade is.)
                const bool wasKnown = manager.IsKnown(id);
                const bool made = manager.MakeKnown(id);
                const int after = static_cast<int>(manager.CanInstall(item, installed, id));
                const int loading = static_cast<int>(manager.CanInstall(item, installed, id, true));
                const bool done = manager.Install(item, installed, id);
                out += "  ";
                Escape(id, out);
                out += " " + std::to_string(before) + " " + (wasKnown ? "1" : "0") + (made ? "1" : "0") + " " + std::to_string(after) + " " + std::to_string(loading)
                    + " " + (done ? "installed" : "not") + "\n";
            }
            out += "  has";
            for (const std::string& id : installed)
            {
                out += " ";
                Escape(id, out);
            }
            out += "\n  numbers";
            for (const char* line : numbers)
                out += " " + Num(manager.Value(item, installed, line, 0.25f));
            out += "\n  texts";
            for (const char* line : texts)
            {
                out += " ";
                Escape(manager.Text(item, installed, line, "none"), out);
            }
            out += "\n";
        }
    }
    out += "upgradable items " + std::to_string(items) + "\n";
    out += std::string("no such: ") + std::to_string(static_cast<int>(manager.CanInstall("no_such_item", {}, "no_such_upgrade"))) + " "
        + (manager.Find("no_such_upgrade") ? "1" : "0") + (manager.MakeKnown("no_such_upgrade") ? "1" : "0") + (manager.IsKnown("no_such_upgrade") ? "1" : "0") + " ["
        + manager.Scheme("no_such_item") + "] [" + manager.Prerequisites("no_such_upgrade") + "] " + std::to_string(manager.UpgradesOf("no_such_item").size()) + "\n";
    out += "effects " + std::to_string(ran.size()) + "\n";
    for (const std::string& line : ran)
    {
        Escape(line, out);
        out += "\n";
    }
}

std::string DumpUpgrades(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::string out;
    DumpUpgradesOf(system, out);
    return out;
}

std::string DumpUpgradeSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    const std::uint32_t groups = 2 + next() % 6;
    const std::uint32_t upgrades = 3 + next() % 10;
    const std::uint32_t settings = 1 + next() % 5;
    // A list of up to three of <prefix>0..<prefix>(count): some of them not there.
    const auto list = [&next](const std::string& prefix, std::uint32_t count) {
        std::string text;
        const std::uint32_t n = next() % 4;
        for (std::uint32_t i = 0; i < n; ++i)
            text += std::string(i ? ", " : "") + prefix + std::to_string(next() % (count + 1));
        return text;
    };
    std::string text;
    const std::uint32_t items = 1 + next() % 3;
    for (std::uint32_t i = 0; i < items; ++i)
    {
        text += "[item" + std::to_string(i) + "]\n";
        if (next() % 6 != 0)
            text += "upgrades = " + list("gr", groups) + "\n";
        if (next() % 3 != 0)
            text += "upgrade_scheme = scheme_" + std::to_string(next() % 3) + "\n";
        if (next() % 2 == 0)
            text += "installed_upgrades = " + list("up", upgrades) + "\n";
        for (const char* line : {"cost", "inv_weight", "hit_power", "rpm", "scope_status", "ammo_class"})
            if (next() % 2 == 0)
                text += std::string(line) + " = " + values[next() % values.size()] + "\n";
    }
    for (std::uint32_t i = 0; i < groups; ++i)
    {
        text += "[gr" + std::to_string(i) + "]\n";
        if (next() % 8 != 0)
            text += "elements = " + list("up", upgrades) + "\n";
    }
    for (std::uint32_t i = 0; i < upgrades; ++i)
    {
        text += "[up" + std::to_string(i) + "]\n";
        if (next() % 6 != 0)
            text += "section = set" + std::to_string(next() % (settings + 1)) + "\n";
        if (next() % 2 == 0)
            text += "known = " + values[next() % values.size()] + "\n";
        if (next() % 3 != 0)
        {
            text += "scheme_index = " + std::to_string(next() % 3);
            text += ", " + std::to_string(next() % 4) + "\n";
        }
        else if (next() % 2 == 0)
            text += "scheme_index = " + values[next() % values.size()] + "\n";
        if (next() % 2 == 0)
            text += "effects = " + list("gr", groups) + "\n";
        if (next() % 2 == 0)
            text += "property = prop_a, prop_b\n";
        for (const char* line : {"name", "description", "icon", "precondition_functor", "precondition_parameter", "effect_functor", "effect_parameter",
                 "prereq_functor", "prereq_params"})
            if (next() % 2 == 0)
                text += std::string(line) + " = " + std::string(1 + next() % 9, 'x') + "\n";
    }
    for (std::uint32_t i = 0; i < settings; ++i)
    {
        text += "[set" + std::to_string(i) + "]\n";
        for (const char* line : {"cost", "inv_weight", "hit_power", "rpm", "scope_status", "ammo_class"})
            if (next() % 2 == 0)
                text += std::string(line) + " = " + values[next() % values.size()] + "\n";
    }
    std::string out;
    DumpUpgradesOf(ParseMadeUp(text), out);
    return out;
}

// Every detector of a config with its settings, every artefact with its rank, then each
// detector carried for some frames among artefacts scattered around it.
void DumpDetectorsOf(const noolith::Ini& system, const Next& next, std::string& out)
{
    using namespace noolith::game;
    std::vector<std::pair<std::string, DetectorParams>> detectors;
    std::vector<DetectedArtefact> artefacts;
    for (const auto& section : system.Sections())
    {
        DetectorParams params;
        if (DetectorParams::Load(system, section->name, params))
        {
            out += "detector ";
            Escape(section->name, out);
            out += " kind " + std::to_string(static_cast<int>(params.kind)) + " rank " + std::to_string(params.rank) + " " + Num(params.radius) + " "
                + Num(params.visRadius) + "\n";
            for (const auto& [artefact, type] : params.types)
            {
                out += " finds ";
                Escape(artefact, out);
                out += " " + Num(type.periodNear) + " " + Num(type.periodFar) + " " + Num(type.radius) + " ";
                Escape(type.sound, out);
                out += "\n";
            }
            detectors.emplace_back(section->name, params);
        }
        if (system.LineExist(section->name, "af_rank") || system.LineExist(section->name, "can_be_controlled"))
        {
            DetectedArtefact a;
            ReadArtefactDetection(system, section->name, a);
            a.id = static_cast<std::uint16_t>(artefacts.size() + 1);
            out += "artefact ";
            Escape(a.section, out);
            out += " rank " + std::to_string(a.rank) + " hides " + (a.canHide ? "1" : "0") + "\n";
            if (artefacts.size() < 40)
                artefacts.push_back(a);
        }
    }
    // A number of metres a float holds exactly, within `reach` either way.
    const auto metres = [&next](int reach) {
        const int v = static_cast<int>(next() % static_cast<std::uint32_t>(reach * 16 + 1)) - reach * 8;
        return static_cast<float>(v) / 8.0f;
    };
    for (const auto& [name, params] : detectors)
    {
        out += "carried ";
        Escape(name, out);
        out += "\n";
        std::vector<DetectedArtefact> around = artefacts;
        for (DetectedArtefact& a : around)
            for (float& p : a.position)
                p = metres(20);
        std::vector<ArtefactVisibility> visible(around.size());
        Detector detector;
        detector.params = params;
        float at[3] = {0.0f, 0.0f, 0.0f};
        for (int frame = 0; frame < 40; ++frame)
        {
            const float dt = static_cast<float>(1 + next() % 12) / 60.0f;
            for (float& p : at)
                p += metres(2);
            float camera[3];
            for (int k = 0; k < 3; ++k)
                camera[k] = at[k] + metres(1);
            if (frame == 25)
                detector.Reset();
            const Detector::Frame f = detector.Update(dt, at, camera, around);
            out += " " + std::to_string(frame) + " seen";
            for (const std::uint16_t id : f.seen)
            {
                out += " " + std::to_string(id);
                if (visible[id - 1u].Show())
                    out += "!";
            }
            for (std::size_t a = 0; a < around.size(); ++a)
                if (visible[a].Update(dt * 20.0f, around[a].rank))
                    out += " hid " + std::to_string(a + 1);
            out += " nearest " + (f.hasNearest ? std::to_string(f.nearest) : std::string("-")) + " " + Num(f.signal) + " beep " + (f.beep ? "1" : "0") + " ";
            Escape(f.beepSound, out);
            out += " " + Num(f.beepFrequency) + " " + Num(f.flashSeconds) + " to " + (f.hasDirection ? "1" : "0") + " " + Num(f.direction[0]) + " "
                + Num(f.direction[1]) + " " + Num(f.direction[2]) + " dots";
            for (const Detector::Dot& dot : f.dots)
            {
                out += " " + std::to_string(dot.id) + ":";
                Escape(dot.section, out);
                out += ":" + Num(dot.position[0]) + Num(dot.position[1]) + Num(dot.position[2]);
            }
            out += "\n";
        }
    }
    out += "detectors " + std::to_string(detectors.size()) + "\n";
}

std::string DumpDetectors(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    DumpDetectorsOf(system, next, out);
    return out;
}

std::string DumpDetectorSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    const std::uint32_t artefacts = 2 + next() % 6;
    std::string text;
    for (std::uint32_t i = 0; i < artefacts; ++i)
    {
        text += "[af" + std::to_string(i) + "]\n";
        if (next() % 5 != 0)
            text += "af_rank = " + std::to_string(next() % 4) + "\n";
        else
            text += "af_rank = " + values[next() % values.size()] + "\n";
        const std::uint32_t hides = next() % 3;
        if (hides == 1)
            text += "can_be_controlled = true\n";
        else if (hides == 2)
            text += "can_be_controlled = " + values[next() % values.size()] + "\n";
    }
    static const char* const classes[] = {"DET_SIMP", "DET_ADVA", "DET_ELIT", "DET_SCIE", "II_MEDKI", "det_simp"};
    const std::uint32_t detectors = 1 + next() % 5;
    for (std::uint32_t i = 0; i < detectors; ++i)
    {
        text += "[det" + std::to_string(i) + "]";
        if (i > 0 && next() % 3 == 0)
            text += ":det" + std::to_string(next() % i);
        text += "\n";
        if (next() % 8 != 0)
            text += std::string("class = ") + classes[next() % 6] + "\n";
        if (next() % 3 != 0)
            text += "af_radius = " + std::to_string(5 + next() % 60) + "\n";
        else if (next() % 2 == 0)
            text += "af_radius = " + values[next() % values.size()] + "\n";
        if (next() % 2 == 0)
            text += "af_vis_radius = " + std::to_string(next() % 12) + "\n";
        // af_class_1, 2, ...: now and then one is left out (which ends the list), names an
        // artefact the game does not have, or has its settings in the oldest form.
        const std::uint32_t kinds = next() % 6;
        for (std::uint32_t k = 1; k <= kinds; ++k)
        {
            const std::string n = std::to_string(k);
            if (next() % 9 == 0)
                continue;
            text += "af_class_" + n + " = af" + std::to_string(next() % (artefacts + 1)) + "\n";
            const std::uint32_t form = next() % 5;
            if (form == 0)
            {
                text += "af_min_freq_" + n + " = " + values[next() % values.size()] + "\n";
                text += "af_max_freq_" + n + " = " + std::to_string(1 + next() % 20) + "\n";
            }
            else if (form == 1)
                text += "af_freq_" + n + " = " + values[next() % values.size()] + "\n";
            else if (form < 4)
            {
                text += "af_freq_" + n + " = 0.0" + std::to_string(1 + next() % 9);
                text += ", " + std::to_string(next() % 3);
                text += "." + std::to_string(next() % 10) + "\n";
            }
            if (next() % 4 != 0)
                text += "af_sound_" + n + "_ = detectors\\beep" + std::to_string(next() % 3) + ", 1\n";
            if (next() % 4 == 0)
                text += "af_radius_" + n + " = " + std::to_string(next() % 50) + "\n";
        }
    }
    std::string out;
    DumpDetectorsOf(ParseMadeUp(text), next, out);
    return out;
}

// --- hits (Game/Combat)

// A config's immunities, bone damage scales, bone armour, outfits and everything alive: each as
// read, then put through made-up hits (and, for the living, the game's time going by).
void DumpCombatOf(const noolith::Ini& system, const Next& next, std::string& out)
{
    using namespace noolith::game;
    out += "hit types";
    for (int i = -1; i <= kHitTypeCount; ++i)
    {
        const char* name = HitTypeName(static_cast<HitType>(i));
        out += std::string(" ") + name + "=" + std::to_string(static_cast<int>(HitTypeFromName(name)));
    }
    out += " " + std::to_string(static_cast<int>(HitTypeFromName("Fire_Wound"))) + std::to_string(static_cast<int>(HitTypeFromName("nothing"))) + "\ndifficulties";
    for (int i = -1; i <= static_cast<int>(Difficulty::Count); ++i)
    {
        const char* name = DifficultyName(static_cast<Difficulty>(i));
        out += std::string(" ") + name + "=" + std::to_string(static_cast<int>(DifficultyFromName(name)));
    }
    out += " " + std::to_string(static_cast<int>(DifficultyFromName("GD_Master"))) + std::to_string(static_cast<int>(DifficultyFromName("nothing"))) + "\n";

    // The game's random numbers from a seed.
    SeedGameRandom(next());
    out += "random";
    static const float ranges[][2] = {{0.5f, 1.5f}, {0.0f, 1.0f}, {-3.0f, 7.0f}, {2.0f, 2.0f}, {5.0f, 1.0f}, {0.0f, 1e-30f}};
    for (const auto& range : ranges)
        for (int k = 0; k < 3; ++k)
            out += " " + Num(RandomFloat(range[0], range[1]));
    for (const int n : {1, 2, 6, 100, 1000000, 0, -3, 2147483647})
        for (int k = 0; k < 3; ++k)
            out += " " + std::to_string(RandomInt(n));
    out += "\n";

    static const char* const immunityLines[] = {"burn_immunity", "strike_immunity", "shock_immunity", "wound_immunity", "radiation_immunity", "telepatic_immunity",
        "chemical_burn_immunity", "explosion_immunity", "fire_wound_immunity", "physic_strike_wound_immunity"};
    std::set<std::string> damageSections;
    std::vector<std::string> protectionSections, outfitSections, entitySections;
    for (const auto& section : system.Sections())
    {
        const std::string& name = section->name;
        bool immune = false;
        for (const char* line : immunityLines)
            immune = immune || system.LineExist(name, line);
        if (immune)
        {
            Immunities loaded;
            loaded.Load(system, name);
            Immunities inverted;
            inverted.Load(system, name, true);
            Immunities added = loaded;
            added.Add(system, name, true);
            added.Add(system, name);
            out += "immunity ";
            Escape(name, out);
            for (int t = 0; t < kHitTypeCount; ++t)
                out += " " + Num(loaded[static_cast<HitType>(t)]) + "/" + Num(inverted[static_cast<HitType>(t)]) + "/" + Num(added[static_cast<HitType>(t)]);
            out += "\n";
        }
        if (const std::string* damage = system.ReadString(name, "damage"))
            damageSections.insert(*damage);
        if (system.LineExist(name, "hit_fraction_npc") || system.LineExist(name, "hit_fraction"))
            protectionSections.push_back(name);
        if (system.LineExist(name, "bones_koeff_protection") || system.LineExist(name, "hit_fraction_actor"))
            outfitSections.push_back(name);
        if (system.LineExist(name, "damage") || system.LineExist(name, "condition_sect") || system.LineExist(name, "immunities_sect"))
            entitySections.push_back(name);
    }
    // The names of a section's lines (a damage or protection section's bones), and one of them
    // or another name by the made-up numbers.
    const auto bonesOf = [&system](const std::string& section) {
        std::vector<std::string> names;
        if (const noolith::Ini::Section* s = system.FindSection(section))
            for (const noolith::Ini::Item& line : s->data)
                names.push_back(line.name);
        return names;
    };
    const auto pick = [&next](const std::vector<std::string>& names) {
        static const char* const others[] = {"", "bip01_head", "Bip01_Spine", "no_such_bone"};
        const std::uint32_t n = next() % static_cast<std::uint32_t>(names.size() + 4);
        return n < names.size() ? names[n] : std::string(others[n - names.size()]);
    };

    for (const std::string& name : damageSections)
    {
        BoneDamage damage;
        damage.Load(system, name);
        out += "damage ";
        Escape(name, out);
        out += "\n";
        std::vector<std::string> bones = bonesOf(name);
        bones.push_back("");
        bones.push_back("no_such_bone");
        for (const std::string& bone : bones)
        {
            float hit = 0.0f, wound = 0.0f, aimed = 0.0f, aimedWound = 0.0f;
            damage.Scale(bone, false, hit, wound);
            damage.Scale(bone, true, aimed, aimedWound);
            out += " ";
            Escape(bone, out);
            out += " " + Num(hit) + " " + Num(wound) + " " + Num(aimed) + " " + Num(aimedWound) + " " + std::to_string(damage.AnimIndex(bone)) + "\n";
        }
    }

    std::vector<BoneProtections> protections;
    for (const std::string& name : protectionSections)
    {
        BoneProtections bones;
        bones.Load(system, name);
        BoneProtections preset;
        preset.formula = BoneProtections::Formula::ActorCop;
        preset.hitFraction = 0.25f;
        preset.Load(system, name);
        out += "protection ";
        Escape(name, out);
        out += " formula " + std::to_string(static_cast<int>(bones.formula)) + " " + Num(bones.hitFraction) + " preset " + std::to_string(static_cast<int>(preset.formula))
            + " " + Num(preset.hitFraction) + "\n";
        const std::vector<std::string> names = bonesOf(name);
        std::vector<std::string> all = names;
        all.push_back("no_such_bone");
        for (const std::string& bone : all)
        {
            out += " ";
            Escape(bone, out);
            out += " " + Num(bones.Protection(bone)) + " " + Num(bones.Armor(bone)) + " " + (bones.PassBullet(bone) ? "1" : "0") + "\n";
        }
        out += " hits";
        for (int k = 0; k < 8; ++k)
        {
            const float power = static_cast<float>(1 + next() % 200) / 100.0f;
            const float ap = static_cast<float>(next() % 100) / 100.0f;
            const std::string bone = pick(names);
            bool addWound = true;
            const float through = BoneArmorHit(bones, power, bone, ap, addWound);
            out += " " + Num(through) + (addWound ? "+" : "-");
        }
        out += "\n";
        if (protections.size() < 6)
            protections.push_back(bones);
    }

    std::vector<Armor> armors;
    for (const std::string& name : outfitSections)
    {
        Armor armor;
        armor.Load(system, name);
        out += "outfit ";
        Escape(name, out);
        out += " formula " + std::to_string(static_cast<int>(armor.bones.formula)) + " " + Num(armor.bones.hitFraction) + " loss " + Num(armor.powerLoss) + " protection";
        for (int t = 0; t < kHitTypeCount; ++t)
            out += " " + Num(armor.protection[static_cast<std::size_t>(t)]) + "/" + Num(armor.wear[static_cast<HitType>(t)]);
        out += "\n hits";
        const std::string* bonesSection = system.ReadString(name, "bones_koeff_protection");
        const std::vector<std::string> names = bonesSection ? bonesOf(*bonesSection) : std::vector<std::string>();
        Armor worn = armor;
        for (int k = 0; k < 12; ++k)
        {
            const float power = static_cast<float>(1 + next() % 200) / 100.0f;
            const float ap = static_cast<float>(next() % 100) / 100.0f;
            const HitType type = static_cast<HitType>(next() % 12);
            const std::string bone = pick(names);
            bool addWound = true;
            const float through = worn.HitThrough(power, bone, ap, addWound, type);
            out += " " + Num(through) + (addWound ? "+" : "-") + Num(worn.condition);
        }
        out += "\n";
        if (armors.size() < 6)
            armors.push_back(armor);
    }

    for (const std::string& name : entitySections)
    {
        EntityCondition entity;
        entity.Load(system, name);
        out += "entity ";
        Escape(name, out);
        for (const float value : {entity.rules.healthHitPart, entity.rules.powerHitPart, entity.rules.minWoundSize, entity.killHitThreshold, entity.lastChanceHealth,
                 entity.invulnerableTime, entity.radiationV, entity.radiationHealthV, entity.moraleV, entity.psyHealthV, entity.bleedingV, entity.woundIncarnationV,
                 entity.healthRestoreV})
            out += " " + Num(value);
        out += " immune";
        for (int t = 0; t < kHitTypeCount; ++t)
            out += " " + Num(entity.rules.immunities[static_cast<HitType>(t)]);
        out += "\n";
        const std::string* damage = system.ReadString(name, "damage");
        const std::vector<std::string> names = damage ? bonesOf(*damage) : std::vector<std::string>();
        // Some have a rank, some a body with its own armour, some boosters.
        if (next() % 3 == 0)
            entity.rankImmunity = static_cast<float>(1 + next() % 8) / 4.0f;
        if (!protections.empty() && next() % 3 == 0)
            entity.boneArmor = &protections[next() % protections.size()];
        if (next() % 4 == 0)
        {
            entity.rules.boostImmunity[next() % 12] = 0.25f;
            entity.rules.boostProtection[next() % 12] = 0.125f;
        }
        for (int step = 0; step < 24; ++step)
        {
            if (next() % 3 != 0)
            {
                Hit hit;
                hit.type = static_cast<HitType>(next() % 12);
                hit.power = static_cast<float>(next() % 120) / 400.0f;
                hit.armorPiercing = static_cast<float>(next() % 60) / 100.0f;
                hit.bone = pick(names);
                hit.aimBullet = next() % 2 == 0;
                hit.addWound = next() % 4 != 0;
                hit.who = next() % 1000;
                Armor* outfit = nullptr;
                Armor* helmet = nullptr;
                if (!armors.empty() && next() % 3 == 0)
                    outfit = &armors[next() % armors.size()];
                if (!armors.empty() && next() % 4 == 0)
                    helmet = &armors[next() % armors.size()];
                const HitEffect e = entity.ApplyHit(hit, outfit, helmet == outfit ? nullptr : helmet);
                out += " hit " + std::to_string(static_cast<int>(hit.type)) + " " + Num(e.health) + " " + Num(e.power) + " " + Num(e.radiation) + " " + Num(e.psyHealth) + " "
                    + Num(e.woundSize) + " " + Num(e.hitScale) + " " + Num(e.woundScale);
            }
            else
            {
                const float seconds = static_cast<float>(next() % 500) / 10.0f;
                entity.Update(seconds);
                out += " time " + Num(seconds);
            }
            out += " is " + Num(entity.health) + " " + Num(entity.power) + " " + Num(entity.radiation) + " " + Num(entity.psyHealth) + " " + Num(entity.morale) + " wounds "
                + std::to_string(entity.wounds.List().size()) + " " + Num(entity.BleedingSpeed()) + " by " + std::to_string(entity.lastHitter) + (entity.Alive() ? " alive\n" : " dead\n");
        }
        for (const Wounds::Wound& wound : entity.wounds.List())
        {
            out += " wound ";
            Escape(wound.bone, out);
            out += " " + Num(wound.Total()) + " " + Num(wound.Blood()) + "\n";
        }
    }
    out += "sections " + std::to_string(damageSections.size()) + " " + std::to_string(protectionSections.size()) + " " + std::to_string(outfitSections.size()) + " "
        + std::to_string(entitySections.size()) + "\n";
}

std::string DumpCombats(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    DumpCombatOf(system, next, out);
    return out;
}

std::string DumpCombatSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    static const std::vector<std::string> immunityLines = {"burn_immunity", "strike_immunity", "shock_immunity", "wound_immunity", "radiation_immunity",
        "telepatic_immunity", "chemical_burn_immunity", "explosion_immunity", "fire_wound_immunity", "physic_strike_wound_immunity"};
    static const char* const boneNames[] = {"default", "bip01_head", "bip01_spine", "Bip01_L_Hand", "bip01_r_foot", "hit_fraction", "hit_fraction_npc"};
    // A number with two decimals, now and then one of the odd values.
    const auto number = [&next, &values](std::uint32_t below) {
        if (next() % 12 == 0)
            return values[next() % values.size()];
        const std::uint32_t n = next() % below;
        return std::to_string(n / 100) + "." + std::to_string(n % 100 / 10) + std::to_string(n % 10);
    };
    std::string text = MadeUpSections(next, "imm", 2 + next() % 4, immunityLines, 2);
    // Bone damage: hit scale, animation, wound scale and sometimes an aim scale.
    const std::uint32_t damages = 1 + next() % 3;
    for (std::uint32_t i = 0; i < damages; ++i)
    {
        text += "[dmg" + std::to_string(i) + "]\n";
        for (int b = 0; b < 5; ++b)
        {
            if (next() % 3 == 0)
                continue;
            text += std::string(boneNames[b]) + " = " + number(500);
            text += ", " + std::to_string(static_cast<int>(next() % 6) - 1);
            text += ", " + number(300);
            if (next() % 2 == 0)
                text += ", " + number(500);
            text += "\n";
        }
        if (next() % 6 == 0)
            text += "bip01_neck\n";
    }
    // Bone armour: coefficient, armour, whether a bullet passes; the fraction that gets through.
    const std::uint32_t armours = 1 + next() % 4;
    for (std::uint32_t i = 0; i < armours; ++i)
    {
        text += "[arm" + std::to_string(i) + "]\n";
        const std::uint32_t fraction = next() % 4;
        if (fraction == 1)
            text += "hit_fraction = " + number(100) + "\n";
        else if (fraction == 2)
            text += "hit_fraction_npc = " + number(100) + "\n";
        else if (fraction == 3)
            text += "hit_fraction_actor = " + number(100) + "\n";
        for (int b = 0; b < 5; ++b)
        {
            if (next() % 3 == 0)
                continue;
            text += std::string(boneNames[b]) + " = " + number(100);
            text += ", " + number(80);
            text += ", " + std::to_string(next() % 2) + "\n";
        }
    }
    // Outfits: protections of every kind, their bones' armour, how they wear.
    static const std::vector<std::string> protectionLines = {"burn_protection", "strike_protection", "shock_protection", "wound_protection", "radiation_protection",
        "telepatic_protection", "chemical_burn_protection", "explosion_protection", "fire_wound_protection", "physic_strike_protection", "power_loss"};
    const std::uint32_t outfits = 1 + next() % 4;
    for (std::uint32_t i = 0; i < outfits; ++i)
    {
        text += "[outfit" + std::to_string(i) + "]\n";
        for (const std::string& line : protectionLines)
            if (next() % 3 != 0)
                text += line + " = " + number(100) + "\n";
        if (next() % 4 != 0)
            text += "hit_fraction_actor = " + number(100) + "\n";
        if (next() % 5 != 0)
            text += "bones_koeff_protection = arm" + std::to_string(next() % (armours + 1)) + "\n";
        if (next() % 3 != 0)
            text += "immunities_sect = imm" + std::to_string(next() % 3) + "\n";
    }
    // The living: their condition's rates, immunities and bone damage.
    static const std::vector<std::string> conditionLines = {"health_hit_part", "power_hit_part", "min_wound_size", "killing_hit_treshold", "last_chance_health",
        "invulnerable_time", "radiation_v", "radiation_health_v", "morale_v", "psy_health_v", "bleeding_v", "wound_incarnation_v", "health_restore_v"};
    const std::uint32_t entities = 1 + next() % 4;
    for (std::uint32_t i = 0; i < entities; ++i)
    {
        text += "[cond" + std::to_string(i) + "]\n";
        for (const std::string& line : conditionLines)
            if (next() % 3 != 0)
                text += line + " = " + number(line == "invulnerable_time" ? 90000 : 100) + "\n";
        text += "[entity" + std::to_string(i) + "]\n";
        if (next() % 4 != 0)
            text += "condition_sect = cond" + std::to_string(next() % (entities + 1)) + "\n";
        if (next() % 4 != 0)
            text += "immunities_sect = imm" + std::to_string(next() % 3) + "\n";
        if (next() % 4 != 0)
            text += "damage = dmg" + std::to_string(next() % (damages + 1)) + "\n";
        if (next() % 3 == 0)
            text += "health_hit_part = " + number(200) + "\n";
    }
    std::string out;
    DumpCombatOf(ParseMadeUp(text), next, out);
    return out;
}

// --- post-process effectors (Game/PostProcess)

void DumpPostProcessInfo(const noolith::game::PostProcessInfo& info, std::string& out)
{
    for (const float value : {info.blur, info.gray, info.dualityH, info.dualityV, info.noiseIntensity, info.noiseGrain, info.noiseFps, info.colorBase[0], info.colorBase[1],
             info.colorBase[2], info.colorGray[0], info.colorGray[1], info.colorGray[2], info.colorAdd[0], info.colorAdd[1], info.colorAdd[2], info.colorMapInfluence,
             info.colorMapInterpolate})
        out += " " + Num(value);
    out += " [";
    Escape(info.colorMap1, out);
    out += "] [";
    Escape(info.colorMap2, out);
    out += std::string("] ") + (info.IsIdentity() ? "identity" : "changed") + (info.IsIdentity(0.25f) ? " near\n" : " far\n");
}

// A .ppe file's bytes: whether they load (and cut short at made-up places), the curves at times
// before, through and past the file's length, then effectors playing it: added, stopped, taken
// away and given factors over 40 frames.
void DumpPostProcessBytes(const std::vector<std::uint8_t>& file, const Next& next, std::string& out)
{
    using namespace noolith::game;
    const auto animation = std::make_shared<PostProcessAnimation>();
    const bool loaded = animation->Load(file.data(), file.size());
    out += "bytes " + std::to_string(file.size()) + (loaded ? " loaded" : " refused") + " length " + Num(animation->Length()) + "\ncut";
    for (int k = 0; k < 12; ++k)
    {
        const std::size_t size = file.empty() ? 0 : next() % file.size();
        PostProcessAnimation part;
        const bool whole = part.Load(file.data(), size);
        out += " " + std::to_string(size) + (whole ? "+" : "-") + Num(part.Length());
    }
    out += "\n";
    if (!loaded)
        return;
    const float length = animation->Length();
    for (int k = -2; k <= 20; ++k)
    {
        const float time = length * static_cast<float>(k) / 16.0f + (k == -2 ? -1.0f : 0.0f);
        out += "at " + Num(time);
        DumpPostProcessInfo(animation->Evaluate(time), out);
    }
    PostProcessEffectors playing;
    float clock = static_cast<float>(next() % 100);
    for (int frame = 0; frame < 40; ++frame)
    {
        const float dt = static_cast<float>(1 + next() % 30) / 60.0f;
        clock += dt;
        const int id = static_cast<int>(next() % 4);
        const std::uint32_t what = next() % 12;
        std::string did = "-";
        if (what < 3)
        {
            playing.Add(id, animation, what == 0);
            did = "add";
        }
        else if (what == 3)
        {
            const float speed = static_cast<float>(1 + next() % 4) / 2.0f;
            did = playing.Stop(id, speed) ? "stop" : "stop?";
        }
        else if (what == 4)
        {
            playing.Remove(id);
            did = "remove";
        }
        else if (what == 5)
        {
            const float factor = static_cast<float>(next() % 5) / 4.0f;
            const float speed = static_cast<float>(1 + next() % 6);
            did = playing.SetDesiredFactor(id, factor, speed) ? "wish" : "wish?";
        }
        else if (what == 6)
        {
            const float factor = static_cast<float>(next() % 5) / 4.0f;
            did = playing.SetCurrentFactor(id, factor) ? "set" : "set?";
        }
        else if (what == 7)
        {
            playing.Add(id, nullptr, true);
            did = "none";
        }
        const PostProcessInfo& now = playing.Update(clock, dt);
        out += "frame " + std::to_string(frame) + " " + did + " " + std::to_string(id) + " playing " + std::to_string(playing.Count()) + (playing.Has(id) ? "+" : "-");
        DumpPostProcessInfo(now, out);
    }
}

std::string DumpPostProcess(const std::string& path)
{
    const noolith::Bytes file = ReadBytes(path);
    std::uint32_t state = static_cast<std::uint32_t>(file.size());
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    DumpPostProcessBytes(file, next, out);
    return out;
}

std::string DumpPostProcessSeed(const std::string& seedText)
{
    using namespace noolith::game;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::vector<std::uint8_t> file;
    const auto u8 = [&file](std::uint32_t v) { file.push_back(static_cast<std::uint8_t>(v)); };
    const auto u16 = [&file](std::uint32_t v) {
        file.push_back(static_cast<std::uint8_t>(v));
        file.push_back(static_cast<std::uint8_t>(v >> 8));
    };
    const auto f32 = [&file](float v) {
        std::uint8_t bytes[4];
        std::memcpy(bytes, &v, 4);
        file.insert(file.end(), bytes, bytes + 4);
    };
    // An envelope of up to six keys of every shape, their times going up (now and then not).
    const auto envelope = [&] {
        u8(next() % 7);
        u8(next() % 7);
        const std::uint32_t count = next() % 3 == 0 ? 0 : 1 + next() % 6;
        u16(count);
        float time = static_cast<float>(next() % 8) / 4.0f;
        for (std::uint32_t k = 0; k < count; ++k)
        {
            f32(static_cast<float>(static_cast<int>(next() % 401) - 200) / 100.0f);
            f32(time);
            const std::uint32_t shape = next() % 7;
            u8(shape);
            if (shape != 4)
                for (int p = 0; p < 7; ++p)
                    u16(next() % 16 == 0 ? next() : 32768 + next() % 2048 - 1024);
            if (next() % 10 != 0)
                time += static_cast<float>(1 + next() % 12) / 8.0f;
        }
    };
    const std::uint32_t versions = next() % 8;
    const std::uint32_t version = versions == 0 ? 1 : versions == 1 ? 0 : versions == 2 ? 17 : 2;
    for (int k = 0; k < 4; ++k)
        u8(version >> (8 * k));
    for (int c = 0; c < 3; ++c)
    {
        f32(static_cast<float>(next() % 3));
        for (int k = 0; k < 3; ++k)
            envelope();
    }
    for (int k = 0; k < 7; ++k)
        envelope();
    if (version >= 2)
    {
        envelope();
        static const char* const maps[] = {"", "fx\\cm_night", "cm_\xf2\xe5\xf1\xf2"};
        for (const char* c = maps[next() % 3]; *c; ++c)
            u8(static_cast<std::uint8_t>(*c));
        if (next() % 4 != 0)
            u8(0);
    }
    if (next() % 12 == 0)
        file.resize(file.size() - next() % file.size());

    // The first of the envelopes on its own, at times all round its keys.
    std::string out;
    Envelope alone;
    std::size_t pos = 8;
    const bool read = file.size() > 8 && alone.Load(file.data(), file.size(), pos);
    out += std::string("envelope ") + (read ? "read " : "not read ") + std::to_string(alone.keys.size()) + " " + std::to_string(alone.behavior[0])
        + std::to_string(alone.behavior[1]) + " " + Num(alone.Length()) + "\n";
    for (const Envelope::Key& key : alone.keys)
        out += " key " + Num(key.value) + " " + Num(key.time) + " " + std::to_string(key.shape) + " " + Num(key.tension) + " " + Num(key.continuity) + " " + Num(key.bias) + " "
            + Num(key.param[0]) + " " + Num(key.param[1]) + " " + Num(key.param[2]) + " " + Num(key.param[3]) + "\n";
    out += " values";
    for (int k = -24; k <= 96; ++k)
        out += " " + Num(alone.Evaluate(static_cast<float>(k) / 8.0f));
    out += "\n";
    DumpPostProcessBytes(file, next, out);
    return out;
}

// --- server entities (Game/ServerEntities)

// A spawn packet's state as an A-Life object with its shapes (as far as they read), and as a
// zone of each of the four server classes.
void DumpZoneState(const std::uint8_t* data, std::size_t size, std::uint16_t version, std::string& out)
{
    using namespace noolith::game;
    AlifeObjectState object;
    std::vector<SpawnShape> shapes;
    noolith::ByteReader r(data, size);
    std::string failed;
    try
    {
        ReadAlifeObjectState(r, version, object);
        shapes = ReadShapes(r);
    }
    catch (const std::exception& e)
    {
        failed = e.what();
    }
    out += " object " + std::to_string(object.graphId) + " " + Num(object.distance) + " " + std::to_string(object.nodeId) + " " + std::to_string(object.flags) + " "
        + Crc(object.customData) + " " + std::to_string(object.storyId) + " " + std::to_string(object.spawnStoryId) + " shapes " + std::to_string(shapes.size()) + " at "
        + std::to_string(r.Position()) + " [" + failed + "]\n";
    for (const ZoneEntity entity : {ZoneEntity::Custom, ZoneEntity::Anomalous, ZoneEntity::Visual, ZoneEntity::Torrid})
    {
        ZoneSpawnState zone;
        const bool read = ReadZoneSpawnState(data, size, version, entity, zone);
        out += " zone " + std::to_string(static_cast<int>(entity)) + (read ? " read " : " not read ") + std::to_string(zone.restrictorType) + " " + Num(zone.maxPower) + " "
            + std::to_string(zone.ownerId) + " " + std::to_string(zone.enabledTime) + " " + std::to_string(zone.disabledTime) + " " + std::to_string(zone.startTimeShift) + " "
            + Num(zone.offlineRadius) + " " + std::to_string(zone.artefactSpawnCount) + " " + std::to_string(zone.artefactPositionOffset) + " [";
        Escape(zone.visual, out);
        out += "] [";
        Escape(zone.startupAnimation, out);
        out += "] [";
        Escape(zone.attackAnimation, out);
        out += "] [";
        Escape(zone.motion, out);
        out += "] " + std::to_string(zone.object.nodeId) + " shapes";
        for (const SpawnShape& shape : zone.shapes)
        {
            out += shape.type == SpawnShape::Type::Sphere ? " sphere" : " box";
            if (shape.type == SpawnShape::Type::Sphere)
                for (const float v : shape.sphere)
                    out += " " + Num(v);
            else
                for (const float v : shape.box)
                    out += " " + Num(v);
        }
        out += "\n";
    }
}

std::string DumpServerEntities(const std::string& path)
{
    using namespace noolith::game;
    AllSpawn spawn;
    if (!spawn.Read(ReadBytes(path)))
        return "not a spawn file\n";
    std::string out = "spawns " + std::to_string(spawn.Spawns().size()) + "\n";
    for (const AllSpawn::Spawn& s : spawn.Spawns())
    {
        const SpawnEntity& e = s.entity;
        out += std::to_string(s.id) + " ";
        Escape(e.section, out);
        out += " version " + std::to_string(e.version) + " state " + std::to_string(e.state.size()) + "\n";
        DumpZoneState(e.state.data(), e.state.size(), e.version, out);
    }
    return out;
}

std::string DumpServerEntitySeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // The packet versions on each side of every change of the format.
    static const std::uint16_t versions[] = {0, 1, 3, 4, 7, 8, 21, 22, 23, 24, 25, 26, 27, 28, 38, 39, 49, 50, 57, 58, 61, 62, 66, 67, 74, 75, 78, 79, 80, 82, 83, 84, 101,
        102, 103, 104, 105, 106, 107, 111, 112, 113, 117, 118, 122, 128};
    std::string out;
    for (int run = 0; run < 6; ++run)
    {
        const std::uint16_t version = versions[next() % 46];
        const std::uint32_t entity = next() % 4;
        std::vector<std::uint8_t> data;
        const auto noise = [&data, &next](std::uint32_t count) {
            for (std::uint32_t i = 0; i < count; ++i)
                data.push_back(static_cast<std::uint8_t>(next()));
        };
        const auto text = [&data, &next] {
            static const char* const texts[] = {"", "idle", "dynamics\\anomaly\\fuzz", "[logic]\ncfg = x.ltx", "\xe7\xee\xed\xe0"};
            for (const char* c = texts[next() % 5]; *c; ++c)
                data.push_back(static_cast<std::uint8_t>(*c));
            data.push_back(0);
        };
        if (next() % 10 == 0)
            noise(next() % 200);
        else
        {
            // A state as its classes write it for this version (CSE_ALifeObject, the shapes, the
            // restrictor, the custom zone, then the class's own), every number made up.
            if (version >= 1)
            {
                if (version > 24)
                {
                    if (version < 83)
                        noise(4);
                }
                else
                    noise(1);
                if (version < 83)
                    noise(4);
                if (version < 4)
                    noise(2);
                noise(6);
            }
            if (version >= 4)
                noise(4);
            if (version >= 8)
                noise(4);
            if (version > 22 && version <= 79)
                noise(2);
            if (version > 23 && version < 84)
                text();
            if (version > 49)
                noise(4);
            if (version > 57)
                text();
            if (version > 61)
                noise(4);
            if (version > 111)
                noise(4);
            const std::uint32_t shapes = next() % 4;
            data.push_back(static_cast<std::uint8_t>(shapes));
            for (std::uint32_t s = 0; s < shapes; ++s)
            {
                const std::uint32_t type = next() % 12 == 0 ? 2 : next() % 2;
                data.push_back(static_cast<std::uint8_t>(type));
                noise(type == 0 ? 16 : 48);
            }
            if (version > 74)
                noise(1);
            noise(4);
            if (version < 113)
                noise(8);
            if (version > 66 && version < 118)
                noise(4);
            if (version > 102)
                noise(4);
            if (version > 105)
                noise(8);
            if (version > 106)
                noise(4);
            if (entity == 3)
                text();
            else if (entity != 0)
            {
                if (version > 21)
                {
                    noise(4);
                    if (version < 113)
                    {
                        noise(4);
                        const std::uint32_t count = next() % 3;
                        data.push_back(static_cast<std::uint8_t>(count));
                        data.push_back(0);
                        for (std::uint32_t i = 0; i < count; ++i)
                        {
                            text();
                            noise(4);
                        }
                    }
                }
                if (version > 25)
                    noise(6);
                if (version < 67 && version > 27)
                    noise(4);
                if (version > 38 && version < 113)
                    noise(4);
                if (version > 78 && version < 113)
                    noise(12);
                if (version == 102)
                    noise(4);
                if (entity == 2)
                {
                    text();
                    if (version > 103)
                        noise(1);
                    text();
                    text();
                }
            }
            const std::uint32_t fault = next() % 8;
            if (fault == 0 && !data.empty())
                data.resize(next() % data.size());
            else if (fault == 1)
                noise(next() % 9);
        }
        out += "state version " + std::to_string(version) + " as " + std::to_string(entity) + " bytes " + std::to_string(data.size()) + "\n";
        DumpZoneState(data.data(), data.size(), version, out);
    }
    return out;
}

// --- restrictor shapes and the news (Game/Shapes.h, Game/News.h)

std::string DumpShapeSeed(const std::string& seedText)
{
    using namespace noolith::game;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // A number of quarters a float holds exactly, within `reach` either way.
    const auto exact = [&next](int reach) { return static_cast<float>(static_cast<int>(next() % static_cast<std::uint32_t>(reach * 8 + 1)) - reach * 4) / 4.0f; };
    RestrictorShapes shapes;
    const float origin[3] = {0.0f, 0.0f, 0.0f};
    std::string out = std::string("new ") + (shapes.Empty() ? "empty" : "not empty") + (shapes.Inside(origin) ? " inside\n" : " outside\n");
    float position[3] = {0.0f, 0.0f, 0.0f};
    if (next() % 4 != 0)
    {
        float angles[3];
        for (float& p : position)
            p = exact(200);
        for (float& a : angles)
            a = static_cast<float>(next() % 629) / 100.0f - 3.14f;
        shapes.SetTransform(position, angles);
    }
    const std::uint32_t spheres = next() % 3;
    for (std::uint32_t i = 0; i < spheres; ++i)
    {
        float center[3];
        for (float& c : center)
            c = exact(20);
        const float radius = static_cast<float>(next() % 40) / 4.0f;
        shapes.AddSphere(center, radius);
    }
    const std::uint32_t boxes = next() % 3;
    for (std::uint32_t i = 0; i < boxes; ++i)
    {
        // The unit cube scaled along its axes, sometimes sheared or turned, sometimes flat.
        float box[12] = {};
        const std::uint32_t kind = next() % 8;
        if (kind != 0)
        {
            for (int axis = 0; axis < 3; ++axis)
                box[axis * 4] = static_cast<float>(1 + next() % 10);
            if (kind < 3)
                for (int k = 0; k < 9; ++k)
                    if (k % 4 != 0)
                        box[k] = exact(4);
        }
        for (int k = 9; k < 12; ++k)
            box[k] = exact(30);
        shapes.AddBox(box);
    }
    out += "shapes " + std::to_string(spheres) + " " + std::to_string(boxes) + (shapes.Empty() ? " empty\n" : " not empty\n");
    static const float radii[] = {0.001f, 0.5f, 2.0f, 0.0f};
    int inside = 0;
    for (int line = 0; line < 6; ++line)
    {
        for (int k = 0; k < 64; ++k)
        {
            float point[3];
            for (int a = 0; a < 3; ++a)
                point[a] = position[a] + exact(25);
            const float radius = radii[next() % 4];
            const bool in = shapes.Inside(point, radius);
            inside += in ? 1 : 0;
            out += in ? '1' : '0';
        }
        out += "\n";
    }
    shapes.Clear();
    out += "inside " + std::to_string(inside) + (shapes.Empty() ? " cleared\n" : " NOT cleared\n");
    return out;
}

std::string DumpNewsSeed(const std::string& seedText)
{
    using namespace noolith::game;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const texts[] = {"", "st_tip", "A stalker has died.", "ui\\ui_iconsTotal"};
    const auto made = [&next] {
        GameNews news;
        news.type = next() % 2 == 0 ? GameNews::Type::News : GameNews::Type::Talk;
        news.caption = texts[next() % 4];
        news.text = texts[next() % 4];
        news.texture = texts[next() % 4];
        for (float& v : news.textureRect)
            v = static_cast<float>(next() % 400) / 4.0f;
        news.showTime = static_cast<int>(next() % 9000);
        return news;
    };
    const auto line = [](const GameNews& news, std::string& out) {
        out += " " + std::to_string(static_cast<int>(news.type)) + " [" + news.caption + "] [" + news.text + "] [" + news.texture + "] " + Num(news.textureRect[0]) + Num(news.textureRect[1])
            + Num(news.textureRect[2]) + Num(news.textureRect[3]) + " " + std::to_string(news.showTime) + " " + std::to_string(news.receiveTime) + "\n";
    };
    NewsLog log;
    std::uint32_t clock = next();
    std::uint64_t game = 0;
    std::string out;
    for (int step = 0; step < 40; ++step)
    {
        clock += next() % 3000;
        game += next() % 100000;
        const std::uint32_t what = next() % 8;
        out += "step " + std::to_string(step) + " " + std::to_string(what);
        if (what < 2)
            log.Add(made(), game);
        else if (what < 4)
        {
            const GameNews news = made();
            const std::uint32_t delay = next() % 10 == 0 ? 0xFFFFFFF0u : next() % 5000;
            log.AddDeferred(news, delay, clock);
        }
        else if (what == 4)
            log.Update(clock, game);
        else if (what == 5)
        {
            const std::vector<GameNews> fresh = log.TakeNew();
            out += " took " + std::to_string(fresh.size()) + "\n";
            for (const GameNews& news : fresh)
                line(news, out);
        }
        else if (what == 6 && next() % 4 == 0)
            log.Clear();
        out += " all " + std::to_string(log.All().size()) + " waiting " + std::to_string(log.DeferredCount()) + "\n";
    }
    log.Update(clock + 5000, game);
    out += "log " + std::to_string(log.All().size()) + " waiting " + std::to_string(log.DeferredCount()) + " new " + std::to_string(log.TakeNew().size()) + "\n";
    for (const GameNews& news : log.All())
        line(news, out);
    return out;
}

// --- the UI's XML reader (Ui/UiXml)

void DumpXmlNode(const noolith::ui::XmlNode& node, int depth, std::string& out)
{
    out.append(static_cast<std::size_t>(depth), ' ');
    Escape(node.name, out);
    for (const auto& [name, value] : node.attributes)
    {
        out += " ";
        Escape(name, out);
        out += "=[";
        Escape(value, out);
        out += "]";
    }
    out += " {";
    Escape(node.text, out);
    out += "}\n";
    for (const auto& child : node.children)
        DumpXmlNode(*child, depth + 1, out);
}

// What a reader answers about its file: each of the root's first children by its name and
// index (its text as text and as numbers, its first attribute the same ways, how many of its
// first child's name it has), a path two names deep, and the same from a local root.
void DumpXmlQueries(noolith::ui::XmlReader& xml, std::string& out)
{
    using namespace noolith::ui;
    const XmlNode* root = xml.Root();
    if (!root)
    {
        out += "no root\n";
        return;
    }
    out += "root ";
    Escape(root->name, out);
    out += " " + std::to_string(root->children.size()) + (xml.LocalRoot() == root ? " local" : " NOT local") + (xml.NavigateToNode("", 0) == root ? " found\n" : " NOT found\n");
    for (std::size_t i = 0; i < root->children.size() && i < 6; ++i)
    {
        const XmlNode& child = *root->children[i];
        int index = 0;
        for (std::size_t k = 0; k < i; ++k)
            index += root->children[k]->name == child.name ? 1 : 0;
        const std::string& path = child.name;
        const std::string tag = child.children.empty() ? "x" : child.children[0]->name;
        out += " ";
        Escape(path, out);
        out += "#" + std::to_string(index) + (xml.NavigateToNode(path, index) == &child ? " found" : " NOT found") + (xml.NodeExist(path, index + 50) ? " more [" : " [");
        Escape(xml.Read(path, index, "def"), out);
        out += "] " + Num(xml.ReadFlt(path, index, -1.0f)) + " " + std::to_string(xml.ReadInt(path, index, -1)) + " " + std::to_string(xml.GetNodesNum(path, index, tag)) + " "
            + std::to_string(root->ChildCount(path));
        const std::string attribute = child.attributes.empty() ? "x" : child.attributes[0].first;
        out += " [";
        Escape(xml.ReadAttrib(path, index, attribute, "def"), out);
        out += "] " + Num(xml.ReadAttribFlt(path, index, attribute, -1.0f)) + " " + std::to_string(xml.ReadAttribInt(path, index, attribute, -1)) + " [";
        Escape(xml.ReadAttrib(path, index, "no_such_attribute"), out);
        out += "]";
        if (!child.children.empty())
        {
            const std::string deep = path + ":" + tag;
            out += " deep [";
            Escape(xml.Read(deep, 0, "def"), out);
            out += "] " + std::to_string(xml.GetNodesNum(index == 0 ? path : "no_such_node", 0, tag));
            xml.SetLocalRoot(&child);
            out += " local [";
            Escape(xml.Read(tag, 0, "def"), out);
            out += std::string("]") + (xml.NodeExist(path, 0) ? "+" : "-") + (xml.LocalRoot() == &child ? "" : " NOT set");
            xml.SetLocalRoot(nullptr);
        }
        out += "\n";
    }
}

std::string DumpXml(const std::string& path)
{
    using namespace noolith::ui;
    std::string text;
    if (!noolith::IniReadDiskFile(path, text))
        return "no file\n";
    std::string out;
    XmlReader xml;
    out += xml.LoadText(text) ? "parsed\n" : "not parsed\n";
    if (const XmlNode* root = xml.Root())
        DumpXmlNode(*root, 0, out);
    DumpXmlQueries(xml, out);
    // As the game loads it: from its folder under configs, with what it includes, and the
    // widescreen file when there is one.
    std::string slashed = path;
    std::replace(slashed.begin(), slashed.end(), '\\', '/');
    const std::size_t configs = slashed.rfind("/configs/");
    const std::size_t name = slashed.rfind('/');
    if (configs != std::string::npos && name > configs + 8)
    {
        const std::string gameRoot = slashed.substr(0, configs);
        const std::string folder = slashed.substr(configs + 9, name - configs - 9);
        const std::string file = slashed.substr(name + 1);
        const XmlReadFileFn read = [&gameRoot](const std::string& relative, std::string& into) { return noolith::IniReadDiskFile(gameRoot + "/" + relative, into); };
        for (const bool widescreen : {false, true})
        {
            XmlReader loaded;
            const bool ok = loaded.Load(read, folder, file, widescreen);
            std::string tree;
            if (const XmlNode* root = loaded.Root())
                DumpXmlNode(*root, 0, tree);
            out += std::string("loaded ") + (widescreen ? "wide " : "") + (ok ? "yes [" : "no [") + loaded.FileName() + "] " + std::to_string(std::count(tree.begin(), tree.end(), '\n'))
                + " " + Crc(tree) + "\n";
        }
    }
    return out;
}

std::string DumpXmlSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // XML from pieces: tags that open and close (not always in step), attributes of every
    // form, entities, comments, CDATA, instructions, text, and now and then something broken.
    static const char* const names[] = {"w", "text", "auto_static", "btn", "string", "a", "b"};
    static const char* const values[] = {"", "1", "2.5", "-7", "ui\\\\back", "x&amp;y", "&lt;&#65;&#x42;&gt;", "&#1055;&#x44f;", "&unknown;", "&#-5;", "&toolongentityname;", "a'b",
        "12abc", "&quot;q&apos;", "\xf2\xe5\xea\xf1\xf2", "0x10", " 3 "};
    static const char* const pieces[] = {"<!-- a comment -->", "<![CDATA[<raw> & ]]>", "<?pi x?>", " some text ", "\n", "&amp;", "<!DOCTYPE w>", "<![CDATA[open", "<!-- open",
        "</", "<", ">", "#include \"ui\\\\x.xml\"\n", "\t", "12.5", "&#x20AC;"};
    std::string text;
    if (next() % 6 == 0)
        text += "\xEF\xBB\xBF";
    if (next() % 3 == 0)
        text += "<?xml version=\"1.0\" encoding=\"windows-1251\"?>\n";
    const std::uint32_t count = 4 + next() % 40;
    std::vector<std::string> open;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const std::uint32_t what = next() % 10;
        if (what < 4)
        {
            const std::string name = names[next() % 7];
            text += "<" + name;
            const std::uint32_t attributes = next() % 4;
            for (std::uint32_t a = 0; a < attributes; ++a)
            {
                if (next() % 8 != 0)
                    text += " ";
                text += names[next() % 7];
                const std::uint32_t form = next() % 8;
                const std::string value = values[next() % 17];
                if (form < 4)
                    text += "=\"" + value + "\"";
                else if (form == 4)
                    text += " = '" + value + "'";
                else if (form == 5)
                    text += "=" + value;
                else if (form == 6)
                    text += "=\"" + value;
            }
            const std::uint32_t end = next() % 8;
            if (end < 2)
                text += "/>";
            else if (end < 7)
            {
                text += ">";
                open.push_back(name);
            }
        }
        else if (what < 6 && !open.empty())
        {
            text += "</" + (next() % 10 == 0 ? std::string("other") : open.back()) + ">";
            open.pop_back();
        }
        else if (what < 8)
            text += values[next() % 17];
        else
            text += pieces[next() % 16];
    }
    if (next() % 3 != 0)
        while (!open.empty())
        {
            text += "</" + open.back() + ">";
            open.pop_back();
        }
    std::string out = "text " + Crc(text) + "\n";
    XmlReader xml;
    out += xml.LoadText(text) ? "parsed\n" : "not parsed\n";
    if (const XmlNode* root = xml.Root())
        DumpXmlNode(*root, 0, out);
    DumpXmlQueries(xml, out);
    out += "names";
    for (const char* file : {"menu", "menu.xml", "ui/a.b/menu", "a.b\\menu", ""})
        for (const bool widescreen : {false, true})
        {
            const bool has = next() % 2 == 0;
            out += " [" + CorrectXmlName(file, widescreen, [has](const std::string&) { return has; }) + "]";
        }
    out += "\n";
    return out;
}

// --- the AI graphs

void AddU32(noolith::Bytes& to, std::uint32_t v)
{
    for (int k = 0; k < 4; ++k)
        to.push_back(static_cast<std::uint8_t>(v >> (8 * k)));
}

void AddF32(noolith::Bytes& to, float v)
{
    std::uint32_t bits;
    std::memcpy(&bits, &v, 4);
    AddU32(to, bits);
}

std::string Bits3(const float* v)
{
    return Bits(v[0]) + " " + Bits(v[1]) + " " + Bits(v[2]);
}

// A level graph: what it holds, and what it answers to made-up questions (the vertex at a
// position and near it, heights, distances, ways from one vertex to another).
void DumpLevelGraph(const noolith::ai::LevelGraph& g, std::string& out)
{
    using namespace noolith;
    using namespace noolith::ai;
    const std::uint32_t count = g.VertexCount();
    out += "version " + std::to_string(g.Version()) + " vertices " + std::to_string(count) + " cell " + Bits(g.CellSize()) + " box "
        + Bits3(g.BoxMin()) + " " + Bits3(g.BoxMax()) + "\n";
    Bytes all, positions, normals;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const LevelGraph::Vertex& v = g.Vertices()[i];
        for (const std::uint32_t link : v.links)
            AddU32(all, link);
        AddU32(all, v.highCover | (static_cast<std::uint32_t>(v.lowCover) << 16));
        AddU32(all, v.plane | (static_cast<std::uint32_t>(v.y) << 16));
        AddU32(all, v.xz);
        float p[3];
        g.Position(i, p);
        for (const float c : p)
            AddF32(positions, c);
        g.Normal(i, p);
        for (const float c : p)
            AddF32(normals, c);
    }
    out += "vertices " + CrcOf(all) + " positions " + CrcOf(positions) + " normals " + CrcOf(normals) + "\n";

    std::uint32_t state = count * 2654435761u + 12345u;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto offset = [&next](float scale) {
        const int v = static_cast<int>(next() % 2001) - 1000;
        return static_cast<float>(v) / scale;
    };
    auto pathLine = [&g, &out](std::uint32_t from, std::uint32_t to, std::uint32_t maxVisited) {
        const std::vector<std::uint32_t> path = g.FindPath(from, to, maxVisited);
        Bytes ids;
        for (const std::uint32_t id : path)
            AddU32(ids, id);
        out += "path " + std::to_string(from) + " " + std::to_string(to) + " " + std::to_string(maxVisited) + " " + CrcOf(ids) + "\n";
    };
    // Vertices there are none of.
    float p[3];
    g.Position(count, p);
    out += "past the end " + Bits3(p);
    g.Normal(count + 7, p);
    out += " " + Bits3(p) + " " + Bits(g.PlaneY(count, 1.0f, 2.0f)) + " " + Bits(g.Distance(count, 0)) + "\n";
    pathLine(count, 0, 0);
    pathLine(0, 0, 0);
    const float origin[3] = {0.0f, 0.0f, 0.0f};
    out += "origin " + std::to_string(g.VertexId(origin)) + " " + std::to_string(g.VertexNear(origin)) + " " + std::to_string(g.NearestVertex(origin))
        + " " + (g.InsideBox(origin) ? "in" : "out") + "\n";
    if (count == 0)
        return;
    for (int i = 0; i < 300; ++i)
    {
        const std::uint32_t v = next() % count;
        const std::uint32_t w = next() % count;
        g.Position(v, p);
        p[0] += offset(64.0f);
        p[1] += offset(256.0f);
        p[2] += offset(64.0f);
        out += "probe " + std::to_string(v) + " " + std::to_string(g.VertexId(p)) + " " + std::to_string(g.VertexNear(p)) + " "
            + (g.InsideBox(p) ? "in" : "out") + " " + Bits(g.PlaneY(v, p[0], p[2])) + " " + Bits(g.Distance(v, w)) + "\n";
    }
    for (int i = 0; i < 4; ++i)
    {
        const float away[3] = {g.BoxMin()[0] - 50.0f - static_cast<float>(i) * 10.0f, g.BoxMin()[1], g.BoxMax()[2] + 30.0f + static_cast<float>(i)};
        out += "far " + std::to_string(g.NearestVertex(away)) + " " + std::to_string(g.VertexNear(away)) + "\n";
    }
    for (int i = 0; i < 60; ++i)
    {
        const std::uint32_t from = next() % count;
        const std::uint32_t kind = next() % 3;
        const std::uint32_t pick = next();
        // A way to a vertex not far off in the file with no limit, or to any vertex with one.
        pathLine(from, kind == 0 ? (from + pick % 2000) % count : pick % count, kind == 0 ? 0u : kind == 1 ? 500u : 20000u);
    }
}

std::string CrossLine(const noolith::ai::CrossTable& table)
{
    noolith::Bytes cells;
    for (std::uint32_t i = 0; i < table.LevelVertexCount(); ++i)
    {
        AddU32(cells, table.Vertex(i).gameVertex);
        AddF32(cells, table.Vertex(i).distance);
    }
    const noolith::ai::CrossTable::Cell past = table.Vertex(table.LevelVertexCount());
    return "version " + std::to_string(table.Version()) + " vertices " + std::to_string(table.LevelVertexCount()) + " game vertices "
        + std::to_string(table.GameVertexCount()) + " cells " + CrcOf(cells) + " past the end " + std::to_string(past.gameVertex) + " " + Bits(past.distance);
}

// A game graph: its levels, vertices, edges, death points and cross tables, and what it answers
// to made-up questions (levels by name, edges' lengths, the nearest vertex, ways between vertices).
void DumpGameGraph(const noolith::ai::GameGraph& g, std::string& out)
{
    using namespace noolith;
    using namespace noolith::ai;
    const std::uint32_t count = g.VertexCount();
    out += "version " + std::to_string(g.Version()) + " vertices " + std::to_string(count) + " levels " + std::to_string(g.Levels().size()) + "\n";
    auto upper = [](std::string text) {
        for (char& c : text)
            if (c >= 'a' && c <= 'z')
                c = static_cast<char>(c - 'a' + 'A');
        return text;
    };
    for (const auto& [id, level] : g.Levels())
    {
        out += "level " + std::to_string(id) + " ";
        Escape(level.name, out);
        out += " ";
        Escape(level.section, out);
        out += " " + Bits3(level.offset) + " " + CrcOf(Bytes(level.guid, level.guid + 16));
        const GameGraph::Level* found = g.FindLevel(upper(level.name));
        out += " by name " + (found ? std::to_string(found->id) : std::string("none")) + " by id " + (g.LevelById(id) == &level ? "yes" : "no")
            + " next id " + (g.LevelById(static_cast<std::uint8_t>(id + 1)) ? "yes" : "no") + " first vertex "
            + std::to_string(g.SomeVertexOfLevel(id)) + "\n";
        if (const CrossTable* table = g.CrossTableOf(id))
            out += "cross " + CrossLine(*table) + "\n";
        else
            out += "cross none\n";
    }
    Bytes all;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const GameGraph::Vertex& v = g.Vertices()[i];
        for (const float c : v.levelPoint)
            AddF32(all, c);
        for (const float c : v.gamePoint)
            AddF32(all, c);
        AddU32(all, v.levelId);
        AddU32(all, v.levelVertexId);
        for (const std::uint8_t type : v.vertexTypes)
            all.push_back(type);
        AddU32(all, v.edgeOffset);
        AddU32(all, v.deathPointOffset);
        AddU32(all, v.edgeCount | (static_cast<std::uint32_t>(v.deathPointCount) << 8));
        std::uint32_t n = 0;
        const GameGraph::Edge* edges = g.Edges(i, n);
        for (std::uint32_t k = 0; k < n; ++k)
        {
            AddU32(all, edges[k].vertex);
            AddF32(all, edges[k].distance);
        }
        const GameGraph::DeathPoint* points = g.DeathPoints(i, n);
        for (std::uint32_t k = 0; k < n; ++k)
        {
            for (const float c : points[k].point)
                AddF32(all, c);
            AddU32(all, points[k].levelVertexId);
            AddF32(all, points[k].distance);
        }
    }
    out += "vertices " + CrcOf(all) + "\n";
    const GameGraph::Level* nowhere = g.FindLevel("no such level");
    std::uint32_t none = 99;
    const bool noEdges = g.Edges(count, none) == nullptr && none == 0;
    out += std::string("none ") + (nowhere ? "found" : "none") + " " + (noEdges ? "no edges" : "edges") + " " + Bits(g.EdgeDistance(count, 0)) + " "
        + std::to_string(g.FindPath(count, 0).size()) + " " + std::to_string(g.FindPath(0, 0).size()) + "\n";
    if (count == 0)
        return;
    std::uint32_t state = count * 2654435761u + 54321u;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    for (int i = 0; i < 200; ++i)
    {
        const std::uint32_t v = next() % count;
        const std::uint32_t w = next() % count;
        const int nudge = static_cast<int>(next() % 2001) - 1000;
        const float p[3] = {g.Vertices()[w].levelPoint[0] + static_cast<float>(nudge) / 8.0f, g.Vertices()[w].levelPoint[1], g.Vertices()[w].levelPoint[2]};
        Bytes way, through;
        for (const std::uint32_t id : g.FindPath(v, w))
            AddU32(way, id);
        // The same, by way of only the vertices whose first location type is not a multiple of 3.
        for (const std::uint32_t id : g.FindPath(v, w, [&g, w](std::uint32_t id) { return g.Vertices()[id].vertexTypes[0] % 3 != 0 || id == w; }))
            AddU32(through, id);
        out += "ask " + std::to_string(v) + " " + std::to_string(w) + " " + Bits(g.EdgeDistance(v, w)) + " "
            + std::to_string(g.NearestVertexOnLevel(g.Vertices()[v].levelId, p)) + " " + CrcOf(way) + " " + CrcOf(through) + "\n";
    }
}

noolith::Bytes GameGraphBytes(const std::string& path, bool& found)
{
    const noolith::Bytes bytes = ReadBytes(path);
    found = true;
    if (path.size() < 6 || path.compare(path.size() - 6, 6, ".spawn") != 0)
        return bytes;
    // all.spawn: the graph is chunk 4 (Clear Sky and Call of Pripyat).
    const auto chunk = noolith::ByteReader(bytes).Chunk(4);
    found = chunk.has_value();
    return chunk ? noolith::Bytes(chunk->Data(), chunk->Data() + chunk->Size()) : noolith::Bytes();
}

std::string DumpLevelAi(const std::string& path)
{
    noolith::ai::LevelGraph graph;
    std::string error, out;
    if (!graph.Read(ReadBytes(path), &error))
        return "not a level graph: " + error + "\n";
    DumpLevelGraph(graph, out);
    return out;
}

std::string DumpGct(const std::string& path)
{
    const noolith::Bytes bytes = ReadBytes(path);
    noolith::ai::CrossTable table;
    std::string error;
    if (!table.Read(bytes.data(), bytes.size(), true, &error))
        return "not a cross table: " + error + "\n";
    return CrossLine(table) + "\n";
}

std::string DumpGameGraphFile(const std::string& path)
{
    bool found = false;
    const noolith::Bytes bytes = GameGraphBytes(path, found);
    if (!found)
        return "no chunk 4\n";
    noolith::ai::GameGraph graph;
    std::string error, out;
    if (!graph.Read(bytes.data(), bytes.size(), &error))
        return "not a game graph: " + error + "\n";
    DumpGameGraph(graph, out);
    return out;
}

// The graphs of a converted game's folder, as the game asks for them: the game graph, then each
// level in its levels folder (and one there is not) with its graph, cross table and id, and the
// game vertex at made-up positions; what was noted on the way.
std::string DumpAiGraphs(const std::string& folder)
{
    using namespace noolith;
    using namespace noolith::ai;
    namespace fs = std::filesystem;
    AiGraphs graphs(folder);
    std::string out;
    const GameGraph* game = graphs.Game();
    out += game ? "game version " + std::to_string(game->Version()) + " vertices " + std::to_string(game->VertexCount()) + "\n" : std::string("game none\n");
    std::vector<std::string> names;
    std::error_code ec;
    for (fs::directory_iterator it(PathFromUtf8(folder) / "levels", ec), end; !ec && it != end; it.increment(ec))
        if (it->is_directory())
            names.push_back(PathToUtf8(it->path().filename()));
    std::sort(names.begin(), names.end());
    names.push_back("nowhere");
    std::uint32_t state = static_cast<std::uint32_t>(names.size()) * 2654435761u + 999u;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    bool shout = false;
    for (std::string name : names)
    {
        // Every second one asked for in capitals.
        if (shout)
            for (char& c : name)
                if (c >= 'a' && c <= 'z')
                    c = static_cast<char>(c - 'a' + 'A');
        shout = !shout;
        out += "level ";
        Escape(name, out);
        const LevelGraph* graph = graphs.Level(name);
        out += graph ? " graph " + std::to_string(graph->Version()) + " " + std::to_string(graph->VertexCount()) : std::string(" graph none");
        const CrossTable* table = graphs.Cross(name);
        out += table ? " cross " + CrossLine(*table) : std::string(" cross none");
        out += " id " + std::to_string(graphs.LevelId(name)) + " at";
        const float origin[3] = {0.0f, 0.0f, 0.0f};
        out += " " + std::to_string(graphs.GameVertexAt(name, origin));
        if (graph && graph->VertexCount() != 0)
            for (int i = 0; i < 10; ++i)
            {
                float p[3];
                graph->Position(next() % graph->VertexCount(), p);
                const int nudge = static_cast<int>(next() % 2001) - 1000;
                p[0] += static_cast<float>(nudge) / 64.0f;
                out += " " + std::to_string(graphs.GameVertexAt(name, p));
            }
        out += "\n";
    }
    for (const std::string& warning : graphs.Warnings())
    {
        out += "warning ";
        Escape(warning, out);
        out += "\n";
    }
    return out;
}

std::string DumpAiGraphSeed(const std::string& seedText)
{
    using namespace noolith;
    using namespace noolith::ai;
    namespace fs = std::filesystem;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto u16 = [](std::string& f, std::uint32_t v) {
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v)));
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> 8)));
    };
    auto u32 = [](std::string& f, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k))));
    };
    auto f32 = [&u32](std::string& f, float v) {
        std::uint32_t bits;
        std::memcpy(&bits, &v, 4);
        u32(f, bits);
    };
    auto noise = [&next](std::string& f, std::uint32_t count) {
        for (std::uint32_t i = 0; i < count; ++i)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(next())));
    };
    auto sane = [&next](float scale) {
        const int v = static_cast<int>(next() % 4001) - 2000;
        return static_cast<float>(v) / scale;
    };
    auto chunk = [&u32](std::string& to, std::uint32_t id, const std::string& data) {
        u32(to, id);
        u32(to, static_cast<std::uint32_t>(data.size()));
        to += data;
    };
    auto asBytes = [](const std::string& text) { return Bytes(text.begin(), text.end()); };

    // A level graph of a made-up version: a grid of cells, some of them holes, some with two
    // floors, each linked to its neighbours (or not, or to nothing there is).
    auto makeLevel = [&](std::uint32_t& vertexCount) {
        const std::uint32_t version = 8 + next() % 6;
        static const float cells[] = {0.7f, 1.0f, 0.35f};
        const float cell = cells[next() % 3];
        const std::uint32_t columns = 3 + next() % 14;
        const std::uint32_t rows = 3 + next() % 14;
        std::vector<std::uint32_t> first(columns * rows), floors(columns * rows);
        std::uint32_t count = 0;
        for (std::uint32_t c = 0; c < columns * rows; ++c)
        {
            const std::uint32_t chance = next() % 20;
            floors[c] = chance < 3 ? 0u : chance < 5 ? 2u : 1u;
            first[c] = count;
            count += floors[c];
        }
        vertexCount = count;
        const std::uint32_t fault = next() % 40;
        std::string f;
        u32(f, fault == 1 ? 7u : fault == 2 ? 14u : version);
        u32(f, fault == 3 ? count + 1000 : count);
        f32(f, fault == 4 ? 0.0f : cell);
        f32(f, 20.0f);
        const float low[3] = {-10.0f, -2.0f, -20.0f};
        const float high[3] = {low[0] + static_cast<float>(columns - 1) * cell, 18.0f, low[2] + static_cast<float>(rows - 1) * cell};
        // (Now and then a box turned inside out: by a cell, which leaves no rows, or by far more.)
        for (int k = 0; k < 3; ++k)
            f32(f, fault == 5 ? high[k] + cell : fault == 7 ? high[k] + 40.0f : low[k]);
        for (int k = 0; k < 3; ++k)
            f32(f, high[k]);
        noise(f, 16);
        const std::uint32_t bits = version <= 10 ? 23u : version <= 12 ? 25u : 26u;
        const std::uint32_t linkBytes = version <= 10 ? 12u : 13u;
        for (std::uint32_t c = 0; c < columns * rows; ++c)
            for (std::uint32_t storey = 0; storey < floors[c]; ++storey)
            {
                const std::uint32_t x = c / rows, z = c % rows;
                std::uint32_t links[4];
                for (std::uint32_t side = 0; side < 4; ++side)
                {
                    const std::uint32_t nx = side == 0 ? x - 1 : side == 1 ? x + 1 : x;
                    const std::uint32_t nz = side == 2 ? z - 1 : side == 3 ? z + 1 : z;
                    const std::uint32_t chance = next() % 50;
                    links[side] = (1u << bits) - 1u;
                    if (nx < columns && nz < rows && floors[nx * rows + nz] != 0 && chance >= 5)
                        links[side] = first[nx * rows + nz] + (chance % 2) * (floors[nx * rows + nz] - 1);
                    if (chance == 0)
                        links[side] = count + 3;
                }
                std::string packed(linkBytes, '\0');
                for (std::uint32_t side = 0; side < 4; ++side)
                    for (std::uint32_t bit = 0; bit < bits; ++bit)
                        if (links[side] & (1u << bit))
                        {
                            const std::uint32_t at = side * bits + bit;
                            packed[at / 8] = static_cast<char>(static_cast<std::uint8_t>(packed[at / 8]) | (1u << (at % 8)));
                        }
                f += packed;
                u16(f, next());
                if (version >= 10)
                    u16(f, next());
                u16(f, next() % 4 == 0 ? next() : 126u);
                if (version >= 12)
                    u32(f, c);
                else
                {
                    u16(f, c);
                    f.push_back('\0');
                }
                u16(f, storey * 30000 + next() % 20000);
            }
        if (fault == 6)
            f.resize(next() % (f.size() + 1));
        return f;
    };

    // A cross table for a level of that many vertices, bare.
    auto makeCross = [&](std::uint32_t vertices, std::uint32_t gameVertices) {
        const std::uint32_t fault = next() % 12;
        std::string f;
        u32(f, fault == 1 ? 7u : 8 + next() % 6);
        u32(f, fault == 2 ? vertices + 5 : vertices);
        u32(f, gameVertices);
        noise(f, 32);
        for (std::uint32_t i = 0; i < vertices; ++i)
        {
            u16(f, next() % (gameVertices + 1));
            f32(f, sane(16.0f));
        }
        if (fault == 3)
            f.resize(next() % 44);
        return f;
    };

    // A game graph over some levels, with their cross tables after it from version 9 on.
    std::vector<std::string> levelNames;
    auto makeGame = [&](const std::vector<std::uint32_t>& levelVertices) {
        static const char* const names[] = {"Level_A", "l02_made_up", "ZATON", "k00.marsh"};
        const std::uint32_t shape = next() % 4;   // 8 with the long header, 8 with the short, 9, 10
        const std::uint32_t version = shape < 2 ? 8u : shape == 2 ? 9u : 10u;
        const std::uint32_t levels = static_cast<std::uint32_t>(levelVertices.size());
        const std::uint32_t count = 8 + next() % 50;
        const std::uint32_t fault = next() % 14;
        std::vector<std::uint32_t> edgeCounts(count), pointCounts(count);
        std::uint32_t edges = 0, points = 0;
        for (std::uint32_t v = 0; v < count; ++v)
        {
            edgeCounts[v] = next() % 5;
            pointCounts[v] = next() % 3;
            edges += edgeCounts[v];
            points += pointCounts[v];
        }
        std::string f;
        if (shape == 0)
        {
            u32(f, fault == 1 ? 7u : version);
            u32(f, levels);
            u32(f, count);
            u32(f, edges);
            u32(f, points);
            noise(f, 16);
        }
        else
        {
            f.push_back(static_cast<char>(fault == 1 ? 14 : static_cast<int>(version)));
            u16(f, count);
            u32(f, fault == 2 ? edges + 100000 : edges);
            u32(f, points);
            noise(f, 16);
            f.push_back(static_cast<char>(levels));
        }
        std::vector<std::uint32_t> ids;
        for (std::uint32_t l = 0; l < levels; ++l)
        {
            // (Now and then two levels with one id: the later one stays.)
            const std::uint32_t id = next() % 9 == 0 && l > 0 ? ids[l - 1] : 3 + l * 2;
            ids.push_back(id);
            f += names[l];
            f.push_back('\0');
            for (int k = 0; k < 3; ++k)
                f32(f, sane(2.0f));
            f.push_back(static_cast<char>(id));
            f += std::string("section_") + names[l];
            f.push_back('\0');
            noise(f, 16);
        }
        std::uint32_t edgeAt = 0, pointAt = 0;
        for (std::uint32_t v = 0; v < count; ++v)
        {
            for (int k = 0; k < 6; ++k)
                f32(f, sane(4.0f));
            const std::uint32_t level = next() % (levels + 1);
            const std::uint32_t node = next() % 60;
            u32(f, (level < levels ? ids[level] : 200u) | (node << 8));
            noise(f, 4);
            const std::uint32_t odd = next() % 25;
            u32(f, odd == 0 ? 5u : odd == 1 ? 4000000000u : count * 42 + edgeAt * 6);
            u32(f, odd == 2 ? 7u : odd == 3 ? 4000000000u : count * 42 + edges * 6 + pointAt * 20);
            f.push_back(static_cast<char>(edgeCounts[v]));
            f.push_back(static_cast<char>(pointCounts[v]));
            edgeAt += edgeCounts[v];
            pointAt += pointCounts[v];
        }
        for (std::uint32_t e = 0; e < edges; ++e)
        {
            const std::uint32_t to = next() % count;
            u16(f, next() % 30 == 0 ? count + to : to);
            // (Lengths in eighths, so that ways of one length are common.)
            f32(f, static_cast<float>(1 + next() % 40) / 8.0f);
        }
        for (std::uint32_t p = 0; p < points; ++p)
        {
            for (int k = 0; k < 3; ++k)
                f32(f, sane(4.0f));
            u32(f, next() % 500);
            f32(f, sane(16.0f));
        }
        if (version >= 9)
            for (std::uint32_t l = 0; l < levels; ++l)
            {
                const std::string table = makeCross(levelVertices[l], count);
                u32(f, static_cast<std::uint32_t>(table.size()) + (fault == 3 && l + 1 == levels ? 5000u : 4u));
                f += table;
            }
        if (fault == 4)
            f.resize(next() % (f.size() + 1));
        levelNames.assign(names, names + levels);
        return f;
    };

    std::string out;
    // The level graphs on their own, and their cross tables bare and in chunks.
    const std::uint32_t levels = 1 + next() % 4;
    std::vector<std::string> levelFiles;
    std::vector<std::uint32_t> levelVertices;
    for (std::uint32_t l = 0; l < levels; ++l)
    {
        std::uint32_t vertices = 0;
        levelFiles.push_back(makeLevel(vertices));
        levelVertices.push_back(vertices);
        LevelGraph graph;
        std::string error;
        if (graph.Read(asBytes(levelFiles[l]), &error))
            DumpLevelGraph(graph, out);
        else
            out += "not a level graph: " + error + "\n";
    }
    std::vector<std::string> crossFiles;
    for (std::uint32_t l = 0; l < levels; ++l)
    {
        const std::string bare = makeCross(levelVertices[l], 20);
        std::string chunked;
        const std::uint32_t shape = next() % 8;
        if (shape != 0)
            chunk(chunked, 0, bare.substr(0, std::min<std::size_t>(bare.size(), shape == 1 ? 40 : 44)));
        if (shape != 2)
            chunk(chunked, 1, bare.size() > 44 ? bare.substr(44) : std::string());
        crossFiles.push_back(chunked);
        for (int form = 0; form < 2; ++form)
        {
            const std::string& file = form == 0 ? bare : chunked;
            CrossTable table;
            std::string error;
            if (table.Read(reinterpret_cast<const std::uint8_t*>(file.data()), file.size(), form == 1, &error))
                out += "cross " + CrossLine(table) + "\n";
            else
                out += "not a cross table: " + error + "\n";
        }
    }
    const std::string gameFile = makeGame(levelVertices);
    {
        GameGraph graph;
        std::string error;
        if (graph.Read(reinterpret_cast<const std::uint8_t*>(gameFile.data()), gameFile.size(), &error))
            DumpGameGraph(graph, out);
        else
            out += "not a game graph: " + error + "\n";
    }

    // The same as a converted game's folder: the game graph in all.spawn's chunk 4, in
    // game.graph or in ai/game.graph (or a broken one before a good one, or none), and the
    // levels' files, some of them missing.
    const fs::path root = ScratchFolder("aigraph-" + seedText);
    static const std::uint32_t places[] = {0, 0, 1, 1, 2, 3, 4, 5};
    const std::uint32_t where = places[next() % 8];
    if (where == 0 || where == 4)
    {
        std::string spawn;
        chunk(spawn, 0, "header");
        chunk(spawn, 4, where == 4 ? std::string("not a graph at all, but long enough to be read as one") : gameFile);
        WriteMadeUp(root / "spawns" / "all.spawn", spawn);
    }
    if (where == 1 || where == 4)
        WriteMadeUp(root / "game.graph", where == 4 && next() % 2 == 0 ? std::string("junk") : gameFile);
    if (where == 2 || where == 4)
        WriteMadeUp(root / "ai" / "game.graph", gameFile);
    if (where == 5)
    {
        std::string spawn;
        chunk(spawn, 0, "header");
        WriteMadeUp(root / "spawns" / "all.spawn", spawn);
    }
    for (std::uint32_t l = 0; l < levels; ++l)
    {
        std::string folder = levelNames[l];
        for (char& c : folder)
            if (c >= 'A' && c <= 'Z')
                c = static_cast<char>(c - 'A' + 'a');
        const std::uint32_t there = next() % 8;
        if (there != 0)
            WriteMadeUp(root / "levels" / folder / "level.ai", levelFiles[l]);
        if (there != 1)
            WriteMadeUp(root / "levels" / folder / "level.gct", crossFiles[l]);
        if (there < 2)
            WriteMadeUp(root / "levels" / folder / "level.spawn", "x");
    }
    out += DumpAiGraphs(PathToUtf8(root) + (next() % 2 == 0 ? "/" : ""));
    std::error_code ec;
    fs::remove_all(root, ec);
    return out;
}

// --- the weather

// --- walking on a level (Game/LevelWalker)

// Ten walks on a level graph: from a vertex to one some links away (or anywhere), by the way
// found and its corners, step by step at a made-up speed.
void DumpWalkOn(const noolith::ai::LevelGraph& graph, const Next& next, std::string& out)
{
    using noolith::game::LevelWalker;
    const std::uint32_t count = graph.VertexCount();
    out += "vertices " + std::to_string(count) + "\n";
    if (count == 0)
        return;
    // A little off a cell's centre.
    const auto offset = [&next, &graph] { return static_cast<float>(static_cast<int>(next() % 9) - 4) * graph.CellSize() / 16.0f; };
    for (int walk = 0; walk < 10; ++walk)
    {
        const std::uint32_t from = next() % count;
        float at[3];
        graph.Position(from, at);
        at[0] += offset();
        at[2] += offset();
        const float heading = static_cast<float>(next() % 64) / 10.0f - 3.2f;
        LevelWalker walker;
        walker.Place(graph, at, heading);
        std::uint32_t to = from;
        if (next() % 5 == 0)
            to = next() % count;
        else
        {
            const std::uint32_t steps = 1 + next() % 120;
            for (std::uint32_t s = 0; s < steps; ++s)
            {
                const std::uint32_t link = graph.Vertices()[to].links[next() % 4];
                if (graph.ValidVertexId(link))
                    to = link;
            }
        }
        float target[3];
        graph.Position(to, target);
        target[0] += offset();
        target[2] += offset();
        const bool given = next() % 2 == 0;
        const bool straight = LevelWalker::Straight(graph, walker.Vertex(), walker.Position(), target);
        const bool found = walker.GoTo(graph, given ? to : noolith::ai::kInvalidVertex, target, 20000);
        out += "walk from " + std::to_string(from) + " (" + std::to_string(walker.Vertex()) + ") to " + std::to_string(to) + (straight ? " straight" : " round")
            + (found ? " found " : " none ") + std::to_string(walker.CornersLeft()) + "\n";
        const float speed = static_cast<float>(1 + next() % 40) / 8.0f;
        const float turn = static_cast<float>(1 + next() % 32) / 4.0f;
        for (int step = 0; step < 40 && walker.Moving(); ++step)
        {
            const float seconds = static_cast<float>(1 + next() % 20) / 20.0f;
            walker.Update(graph, seconds, speed, turn);
            const float* p = walker.Position();
            out += " " + Num(p[0]) + " " + Num(p[1]) + " " + Num(p[2]) + " " + Num(walker.Heading()) + " " + std::to_string(walker.Vertex()) + " "
                + std::to_string(walker.CornersLeft()) + "\n";
        }
        if (next() % 4 == 0)
        {
            walker.Stop();
            walker.Update(graph, 0.5f, speed, turn);
            const float* p = walker.Position();
            out += " stopped " + Num(p[0]) + " " + Num(p[1]) + " " + Num(p[2]) + " " + Num(walker.Heading()) + " " + std::to_string(walker.Vertex()) + (walker.Moving() ? " moving\n" : " still\n");
        }
    }
}

std::string DumpWalk(const std::string& path)
{
    noolith::ai::LevelGraph graph;
    std::string error, out;
    if (!graph.Read(ReadBytes(path), &error))
        return "not a level graph: " + error + "\n";
    std::uint32_t state = 777;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    DumpWalkOn(graph, next, out);
    return out;
}

std::string DumpWalkSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // A level graph (version 10) of a grid of cells: some of them holes, some links missing,
    // the ground at several heights with a step too high here and there.
    const std::uint32_t width = 4 + next() % 7;
    const std::uint32_t depth = 4 + next() % 7;
    const float cell = 0.7f;
    std::vector<int> index(width * depth, -1);
    std::uint32_t count = 0;
    for (int& i : index)
        if (next() % 6 != 0)
            i = static_cast<int>(count++);
    noolith::Bytes file;
    AddU32(file, 10);
    AddU32(file, count);
    AddF32(file, cell);
    AddF32(file, 4.0f);
    for (const float v : {0.0f, 0.0f, 0.0f, static_cast<float>(width - 1) * cell, 4.0f, static_cast<float>(depth - 1) * cell})
        AddF32(file, v);
    file.insert(file.end(), 16, 0);
    const std::uint32_t none = 0x7FFFFFu;
    for (std::uint32_t x = 0; x < width; ++x)
        for (std::uint32_t z = 0; z < depth; ++z)
        {
            if (index[x * depth + z] < 0)
                continue;
            std::uint32_t links[4] = {none, none, none, none};
            static const int around[4][2] = {{-1, 0}, {1, 0}, {0, -1}, {0, 1}};
            for (int slot = 0; slot < 4; ++slot)
            {
                const int lx = static_cast<int>(x) + around[slot][0], lz = static_cast<int>(z) + around[slot][1];
                if (lx < 0 || lz < 0 || lx >= static_cast<int>(width) || lz >= static_cast<int>(depth))
                    continue;
                const int there = index[static_cast<std::size_t>(lx) * depth + static_cast<std::size_t>(lz)];
                if (there >= 0 && next() % 10 != 0)
                    links[slot] = static_cast<std::uint32_t>(there);
            }
            // Four 23-bit links packed into 12 bytes.
            std::uint8_t packed[12] = {};
            for (int l = 0; l < 4; ++l)
                for (int bit = 0; bit < 23; ++bit)
                    if (links[l] & (1u << bit))
                    {
                        const int at = l * 23 + bit;
                        packed[at / 8] = static_cast<std::uint8_t>(packed[at / 8] | (1 << (at % 8)));
                    }
            file.insert(file.end(), packed, packed + 12);
            file.insert(file.end(), 4, 0);   // covers
            file.push_back(126);             // the plane's normal, straight up
            file.push_back(0);
            const std::uint32_t xz = x * depth + z;
            file.push_back(static_cast<std::uint8_t>(xz));
            file.push_back(static_cast<std::uint8_t>(xz >> 8));
            file.push_back(0);
            const std::uint32_t level = next() % 8;
            const std::uint32_t y = level < 5 ? level * 2000 : level == 5 ? 30000 : 0;
            file.push_back(static_cast<std::uint8_t>(y));
            file.push_back(static_cast<std::uint8_t>(y >> 8));
        }
    noolith::ai::LevelGraph graph;
    std::string error, out;
    if (!graph.Read(file, &error))
        return "not a level graph: " + error + "\n";
    DumpWalkOn(graph, next, out);
    return out;
}

// --- anomalies (Game/Anomaly)

// A number with two decimals as a config writes it.
std::string Fixed2(std::uint32_t hundredths)
{
    const std::uint32_t part = hundredths % 100;
    return std::to_string(hundredths / 100) + "." + (part < 10 ? "0" : "") + std::to_string(part);
}

std::string Num3(const float* v)
{
    return Num(v[0]) + " " + Num(v[1]) + " " + Num(v[2]);
}

// A time in ms. One too long to mean anything (above a thousand million: eleven days) prints as
// "huge": a config's whole number that fits no 32 bits is one thing in the C++ built for
// Windows and another built for Linux (docs/RUST_REWRITE.md, "Where C++ left it open"), and
// Clear Sky's minefield has one (accamulate_time 10000000000).
std::string Ms(long long value)
{
    return value > 1000000000 ? "huge" : std::to_string(value);
}

void DumpZoneSettings(const noolith::game::ZoneSettings& s, std::string& out)
{
    const auto Text = [&out](const char* label, const std::string& value) {
        if (value.empty())
            return;
        out += std::string(" ") + label + "=";
        Escape(value, out);
    };
    out += " settings kind " + std::to_string(static_cast<int>(s.kind)) + " hit " + std::to_string(static_cast<int>(s.hitType)) + " disable "
        + Ms(s.disableHitTime) + " " + Ms(s.disableHitTimeSmall) + " " + Ms(s.disableIdleTime) + " scale "
        + Num(s.hitImpulseScale) + " radius " + Num(s.effectiveRadius) + " ignore " + std::to_string(s.ignoreNonAlive) + std::to_string(s.ignoreSmall)
        + std::to_string(s.ignoreArtefacts) + " states " + Ms(s.stateTime[0]) + " " + Ms(s.stateTime[1]) + " "
        + Ms(s.stateTime[2]) + " " + Ms(s.stateTime[3]) + " once " + std::to_string(s.blowoutOnce) + "\n";
    out += " names";
    Text("section", s.section);
    Text("idle", s.idleSound);
    Text("accum", s.accumSound);
    Text("awake", s.awakeSound);
    Text("blowout", s.blowoutSound);
    Text("hit", s.hitSound);
    Text("entrance", s.entranceSound);
    Text("pidle", s.idleParticles);
    Text("pblowout", s.blowoutParticles);
    Text("paccum", s.accumParticles);
    Text("pawake", s.awakeParticles);
    Text("pentrance_s", s.entranceParticlesSmall);
    Text("pentrance_b", s.entranceParticlesBig);
    Text("phit_s", s.hitParticlesSmall);
    Text("phit_b", s.hitParticlesBig);
    Text("pobject_s", s.idleObjectParticlesSmall);
    Text("pobject_b", s.idleObjectParticlesBig);
    Text("pbolt", s.boltEntranceParticles);
    Text("pp", s.postprocess);
    Text("ppe", s.postprocessFile);
    Text("lanim", s.idleLightAnimation);
    Text("partefact", s.artefactSpawnParticles);
    Text("born", s.artefactBornSound);
    Text("ptele_s", s.teleParticlesSmall);
    Text("ptele_b", s.teleParticlesBig);
    Text("ptearing", s.tearingParticles);
    Text("ptorn", s.tornParticles);
    Text("tearing", s.tearingSound);
    Text("pdisabled", s.disabledParticles);
    Text("penabling", s.enablingParticles);
    Text("disabled", s.disabledSound);
    out += "\n";
    out += " blowout " + Ms(s.blowoutParticlesTime) + " " + Ms(s.blowoutLightTime) + " " + Ms(s.blowoutSoundTime) + " "
        + Ms(s.blowoutExplosionTime) + " dontstop " + std::to_string(s.idleObjectParticlesDontStop) + " pp " + Num(s.postprocessRadiusMin) + " "
        + Num(s.postprocessRadiusMax) + " wind " + std::to_string(s.blowoutWind) + " " + Ms(s.windTimeStart) + " "
        + Ms(s.windTimePeak) + " " + Ms(s.windTimeEnd) + " " + Num(s.windPower) + "\n";
    out += " light " + std::to_string(s.blowoutLight) + " " + Num3(s.lightColor) + " " + Num(s.lightRange) + " " + Num(s.lightTime) + " " + Num(s.lightHeight)
        + " idle " + std::to_string(s.idleLight) + " " + Num(s.idleLightRange) + " " + Num(s.idleLightRangeDelta) + " " + Num(s.idleLightHeight) + " "
        + std::to_string(s.idleLightShadow) + std::to_string(s.idleLightVolumetric) + "\n";
    out += " artefacts " + std::to_string(s.spawnArtefacts) + " " + Num(s.artefactSpawnProbability) + " " + Num(s.throwOutPower) + " "
        + Num(s.artefactSpawnHeight);
    for (const auto& [name, probability] : s.artefacts)
    {
        out += " ";
        Escape(name, out);
        out += "=" + Num(probability);
    }
    out += "\n";
    out += " power " + std::to_string(s.secondaryHit) + " " + Num(s.secondaryHitPower) + " " + Num(s.maxStartPower) + " " + Num(s.attenuation) + " gravi "
        + Num(s.throwInImpulse) + " " + Num(s.throwInImpulseAlive) + " " + Num(s.throwInAtten) + " " + Num(s.blowoutRadiusPercent) + " " + Num(s.teleHeight)
        + " " + Ms(s.timeToTele) + " " + Ms(s.telePause) + " " + Num(s.throwOutImpulse) + " " + Num(s.actorBlowoutRadiusPercent)
        + " visual " + Num(s.minSpeedToReact) + " " + Ms(s.attackAnimationStart) + " " + Ms(s.attackAnimationEnd) + " "
        + Num(s.maxVelocityInZone) + "\n";
}

void DumpZoneFrame(const noolith::game::ZoneFrame& f, std::string& out)
{
    using noolith::game::ZoneFrame;
    for (const ZoneFrame::ObjectHit& h : f.hits)
    {
        out += " hit " + std::to_string(h.id) + " " + std::to_string(static_cast<int>(h.hit.type)) + " " + Num(h.hit.power) + " " + Num(h.hit.impulse) + " "
            + Num3(h.hit.direction) + " ";
        Escape(h.hit.bone, out);
    }
    for (const ZoneFrame::Pull& p : f.pulls)
        out += " pull " + std::to_string(p.id) + " " + Num3(p.direction) + " " + Num(p.velocity) + " " + Num(p.impulse);
    for (const ZoneFrame::Lift& l : f.lifts)
        out += " lift " + std::to_string(static_cast<int>(l.kind)) + " " + std::to_string(l.id) + " " + Num3(l.target) + " " + Num(l.strength) + " "
            + std::to_string(l.time) + " " + Num3(l.direction) + " " + Num(l.impulse);
    for (const ZoneFrame::Effect& e : f.effects)
    {
        out += " effect ";
        Escape(e.particles, out);
        out += " ";
        Escape(e.sound, out);
        out += " " + Num3(e.position) + " " + std::to_string(e.object);
    }
    for (const ZoneFrame::ObjectParticles& p : f.objectParticles)
    {
        out += " particles " + std::to_string(p.id) + " ";
        Escape(p.particles, out);
        out += " " + std::to_string(p.start);
    }
    for (const ZoneFrame::Artefact& a : f.artefacts)
    {
        out += " artefact ";
        Escape(a.section, out);
        out += " " + Num3(a.position) + " " + Num3(a.direction) + " " + Num(a.impulse) + " ";
        Escape(a.particles, out);
        out += " ";
        Escape(a.sound, out);
    }
    for (const ZoneFrame::Gravity& g : f.gravity)
        out += " gravity " + std::to_string(g.id) + " " + std::to_string(g.on);
    for (const ZoneFrame::SpeedLimit& l : f.speedLimits)
        out += " limit " + std::to_string(l.id) + " " + Num(l.speed);
    for (std::uint32_t id : f.entered)
        out += " in " + std::to_string(id);
    for (std::uint32_t id : f.left)
        out += " out " + std::to_string(id);
    if (!f.animation.empty())
    {
        out += " animation ";
        Escape(f.animation, out);
    }
    if (f.idleChanged)
        out += " idle";
    if (f.wind != -1.0f)
        out += " wind " + Num(f.wind);
    if (f.windStopped)
        out += " calm";
    if (f.blowoutLightStarted)
        out += " flash";
    if (f.stateChanged)
        out += " switched";
}

// Every zone of a config: its settings, then the zone set up from a made-up spawn and run for
// some frames with made-up objects moving in and out of it, and what the front end asks of it.
void DumpZonesOf(const noolith::Ini& system, const Next& next, bool madeUp, std::string& out)
{
    using namespace noolith::game;
    static const float steps[10] = {0.016f, 0.016f, 0.033f, 0.033f, 0.05f, 0.1f, 0.25f, 0.7f, 0.0f, -1.0f};
    for (const auto& section : system.Sections())
    {
        const std::string* cls = system.ReadString(section->name, "class");
        if (!cls)
            continue;
        ZoneKind kind = ZoneKind::Custom;
        ZoneEntity entity = ZoneEntity::Custom;
        if (!ZoneKindOf(*cls, kind, entity))
        {
            if (madeUp)
            {
                out += "other ";
                Escape(section->name, out);
                out += "\n";
            }
            continue;
        }
        out += "zone ";
        Escape(section->name, out);
        out += " kind " + std::to_string(static_cast<int>(kind)) + " entity " + std::to_string(static_cast<int>(entity)) + "\n";
        ZoneSettings settings;
        const bool loaded = settings.Load(system, section->name, kind);
        out += " loaded " + std::to_string(loaded) + "\n";
        DumpZoneSettings(settings, out);

        // The spawn: a sphere mostly, now and then more shapes or boxes.
        ZoneSpawnState spawn;
        std::uint32_t shapeCount = 1;
        if (next() % 6 == 0)
            shapeCount = 2 + next() % 2;
        if (madeUp && next() % 25 == 0)
            shapeCount = 0;
        for (std::uint32_t i = 0; i < shapeCount; ++i)
        {
            SpawnShape shape;
            const std::uint32_t form = next() % 4;
            float size = static_cast<float>(1 + next() % 12) * 0.5f;
            if (madeUp && next() % 12 == 0)
                size = 0.0f;
            float offset[3] = {0.0f, 0.0f, 0.0f};
            if (i > 0 || next() % 4 == 0)
                for (float& v : offset)
                    v = static_cast<float>(static_cast<int>(next() % 9) - 4) * 0.5f;
            if (form != 0)
            {
                shape.type = SpawnShape::Type::Sphere;
                std::copy(offset, offset + 3, shape.sphere);
                shape.sphere[3] = size;
            }
            else
            {
                shape.type = SpawnShape::Type::Box;
                const float height = static_cast<float>(1 + next() % 6) * 0.5f;
                const float depth = static_cast<float>(1 + next() % 12) * 0.5f;
                const float shear = next() % 3 == 0 ? static_cast<float>(next() % 5) * 0.25f : 0.0f;
                const float axes[12] = {size * 2.0f, 0.0f, shear, 0.0f, height, 0.0f, -shear, 0.0f, depth, offset[0], offset[1], offset[2]};
                std::copy(axes, axes + 12, shape.box);
            }
            spawn.shapes.push_back(shape);
        }
        spawn.maxPower = static_cast<float>(next() % 300) * 0.01f;
        if (next() % 5 == 0)
        {
            spawn.enabledTime = 1 + next() % 3;
            spawn.disabledTime = 1 + next() % 3;
            spawn.startTimeShift = next() % 4;
        }
        spawn.startupAnimation = "idle";
        spawn.attackAnimation = "attack";
        float position[3], angles[3] = {0.0f, 0.0f, 0.0f};
        for (float& v : position)
            v = static_cast<float>(static_cast<int>(next() % 2001) - 1000) * 0.1f;
        if (next() % 3 == 0)
            for (float& v : angles)
                v = static_cast<float>(static_cast<int>(next() % 629) - 314) * 0.01f;

        Zone zone;
        const bool ok = zone.Setup(system, section->name, kind, spawn, position, angles);
        float centre[3];
        zone.Centre(centre);
        out += " setup " + std::to_string(ok) + " shapes " + std::to_string(zone.Shapes().size()) + " radius " + Num(zone.Radius()) + " power "
            + Num(zone.MaxPower()) + " centre " + Num3(centre) + " at " + Num3(zone.Position()) + "\n";
        if (!ok)
            continue;

        std::vector<ZoneObject> objects(1 + next() % 4);
        for (std::size_t i = 0; i < objects.size(); ++i)
        {
            ZoneObject& o = objects[i];
            o.id = static_cast<std::uint32_t>(i + 1);
            const std::uint32_t bits = next();
            if (i == 0 && bits % 4 != 0)
            {
                o.actor = o.creature = o.alive = true;
                o.radius = 0.9f;
                o.mass = 80.0f;
            }
            else
            {
                o.creature = (bits & 1) != 0;
                o.alive = o.creature && (bits & 2) != 0;
                o.artefact = !o.creature && (bits & 4) != 0;
                o.bolt = !o.creature && !o.artefact && (bits & 8) != 0;
                o.physics = (bits & 48) != 0;
                o.radius = static_cast<float>(20 + next() % 100) * 0.01f;
                o.mass = static_cast<float>(1 + next() % 120);
            }
        }
        const float reach = zone.Radius() + 1.0f;
        float camera[3] = {position[0], position[1], position[2]};
        ZoneFrame frame;
        for (int step = 0; step < 90; ++step)
        {
            const float dt = steps[next() % 10];
            std::vector<ZoneObject> nearby;
            for (ZoneObject& o : objects)
            {
                if (step == 0 || next() % 4 == 0)
                {
                    float offset[3];
                    for (float& v : offset)
                        v = static_cast<float>(static_cast<int>(next() % 3001) - 1500) * 0.001f * reach;
                    offset[1] *= 0.3f;
                    for (int k = 0; k < 3; ++k)
                    {
                        o.position[k] = position[k] + offset[k];
                        o.centre[k] = o.position[k];
                    }
                    o.centre[1] += o.radius;
                    o.speed = static_cast<float>(next() % 500) * 0.01f;
                }
                if (o.alive && !o.actor && next() % 40 == 0)
                    o.alive = false;
                if (next() % 8 != 0)
                    nearby.push_back(o);
            }
            if (step == 0 || next() % 8 == 0)
                for (int k = 0; k < 3; ++k)
                    camera[k] = position[k] + static_cast<float>(static_cast<int>(next() % 3001) - 1500) * 0.004f * reach;
            zone.Update(dt, nearby, camera, frame);
            out += " f" + std::to_string(step) + " s" + std::to_string(static_cast<int>(zone.State())) + " " + Num(zone.Time());
            DumpZoneFrame(frame, out);
            out += "\n";

            const std::uint32_t probe = next() % 8;
            if (probe == 0)
            {
                float point[3];
                for (float& v : point)
                    v = static_cast<float>(static_cast<int>(next() % 201) - 100) * 0.1f;
                ZoneFrame shot;
                zone.BulletHit(point, shot);
                out += "  bullet";
                DumpZoneFrame(shot, out);
                out += "\n";
            }
            else if (probe == 1)
            {
                float color[3] = {0.0f, 0.0f, 0.0f}, range = 0.0f;
                const bool lit = zone.BlowoutLight(color, range);
                out += "  flash " + std::to_string(lit);
                if (lit)
                    out += " " + Num3(color) + " " + Num(range);
                out += "\n";
            }
            else if (probe == 2)
            {
                float range = 0.0f, height = 0.0f;
                const bool lit = zone.IdleLight(range, height);
                out += "  light " + std::to_string(lit);
                if (lit)
                    out += " " + Num(range) + " " + Num(height);
                out += "\n";
            }
            else if (probe == 3)
            {
                const float protection = static_cast<float>(next() % 50) * 0.01f;
                out += "  effector " + Num(zone.EffectorFactor(camera, protection)) + "\n";
            }
            else if (probe == 4)
            {
                const float distance = static_cast<float>(next() % 1000) * 0.01f;
                float to = 0.0f, size = 0.0f;
                zone.DistanceTo(camera, to, size);
                zone.Centre(centre);
                out += "  power " + Num(zone.Power(distance, zone.Radius())) + " " + Num(zone.RelativePower(distance, size)) + " to " + Num(to) + " " + Num(size)
                    + " touch " + std::to_string(zone.Contact(objects[0].centre, objects[0].radius)) + std::to_string(zone.Contact(camera, 0.0f)) + " centre "
                    + Num3(centre) + "\n";
            }
            else if (probe == 5 && kind == ZoneKind::Campfire)
            {
                ZoneFrame turned;
                if (zone.IsOn())
                    zone.TurnOff(turned);
                else
                    zone.TurnOn(turned);
                out += "  turned " + std::to_string(zone.IsOn()) + " " + std::to_string(zone.Enabled());
                DumpZoneFrame(turned, out);
                out += "\n";
            }
            else if (probe == 6 && kind == ZoneKind::Campfire)
                out += "  fade " + Num(zone.CampfireFade()) + "\n";
        }
    }
}

std::string DumpZones(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    std::string out;
    DumpZonesOf(system, next, false, out);
    return out;
}

// Made-up zones: sections of every class with most of a zone's lines, their values mostly of
// the line's kind (a time, a number, a switch, a name), now and then of any shape or missing.
std::string DumpZoneSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    struct Line
    {
        const char* name;
        char type;
    };
    static const Line lines[] = {{"disable_time", 'd'}, {"disable_time_small", 'd'}, {"disable_idle_time", 'd'}, {"hit_impulse_scale", 'f'},
        {"effective_radius", 'f'}, {"hit_type", 'h'}, {"ignore_nonalive", 'r'}, {"ignore_small", 'r'}, {"ignore_artefacts", 'b'}, {"awaking_time", 't'},
        {"blowout_time", 't'}, {"accamulate_time", 't'}, {"idle_sound", 's'}, {"accum_sound", 's'}, {"awake_sound", 's'}, {"blowout_sound", 's'},
        {"hit_sound", 's'}, {"entrance_sound", 's'}, {"idle_particles", 's'}, {"blowout_particles", 's'}, {"blowout_once", 'r'}, {"accum_particles", 's'},
        {"awake_particles", 's'}, {"entrance_small_particles", 's'}, {"entrance_big_particles", 's'}, {"hit_small_particles", 's'},
        {"hit_big_particles", 's'}, {"idle_small_particles", 's'}, {"idle_big_particles", 's'}, {"idle_particles_dont_stop", 'b'},
        {"bolt_entrance_particles", 's'}, {"postprocess", 'e'}, {"blowout_particles_time", 't'}, {"blowout_light_time", 't'}, {"blowout_sound_time", 't'},
        {"blowout_explosion_time", 't'}, {"blowout_wind", 'b'}, {"blowout_wind_time_start", '1'}, {"blowout_wind_time_peak", '2'},
        {"blowout_wind_time_end", '3'}, {"blowout_wind_power", 'p'}, {"blowout_light", 'b'}, {"light_color", 'c'}, {"light_range", 'f'}, {"light_time", 'f'},
        {"light_height", 'f'}, {"idle_light", 'b'}, {"idle_light_range", 'f'}, {"idle_light_range_delta", 'p'}, {"idle_light_anim", 's'},
        {"idle_light_height", 'f'}, {"idle_light_volumetric", 'b'}, {"idle_light_shadow", 'b'}, {"spawn_blowout_artefacts", 'b'},
        {"artefact_spawn_probability", 'p'}, {"artefact_spawn_particles", 's'}, {"artefact_born_sound", 's'}, {"throw_out_power", 'f'},
        {"artefact_spawn_height", 'f'}, {"artefacts", 'a'}, {"use_secondary_hit", 'b'}, {"secondary_hit_power", 'p'}, {"max_start_power", 'f'},
        {"attenuation", 'p'}, {"throw_in_impulse", 'F'}, {"throw_in_impulse_alive", 'F'}, {"throw_in_atten", 'f'}, {"blowout_radius_percent", 'p'},
        {"tele_height", 'f'}, {"time_to_tele", 't'}, {"tele_pause", 't'}, {"tele_particles_small", 's'}, {"tele_particles_big", 's'},
        {"tearing_particles", 's'}, {"torn_particles", 's'}, {"body_tearing_sound", 's'}, {"throw_out_impulse", 'F'},
        {"actor_blowout_radius_percent", 'p'}, {"min_speed_to_react", 'f'}, {"attack_animation_start", 't'}, {"attack_animation_end", 't'},
        {"max_velocity_in_zone", 'f'}, {"disabled_particles", 's'}, {"enabling_particles", 's'}, {"disabled_sound", 's'}};
    static const char* const classes[16] = {"Z_ZONE", "Z_MBALD", "ZS_MBALD", "Z_MINCER", "ZS_GALAN", "Z_RADIO", "ZS_RADIO", "Z_BFUZZ", "Z_RUSTYH", "Z_AMEBA",
        "ZS_AMEBA", "Z_TORRID", "Z_NOGRAV", "Z_CFIRE", " zs_mbald ", "O_PHYSIC"};
    static const char* const hits[12] = {"burn", "shock", "strike", "wound", "radiation", "telepatic", "chemical_burn", "explosion", "fire_wound",
        "light_burn", "physic_strike", "nonsense"};
    std::string text;
    const std::uint32_t effectors = next() % 3;
    for (std::uint32_t i = 0; i < effectors; ++i)
    {
        const std::string n = std::to_string(i);
        text += "[pp" + n + "]\n";
        if (next() % 3 != 0)
            text += "pp_eff_name = eff" + n + ".ppe\n";
        else if (next() % 2 == 0)
            text += "ppe_file = old" + n + ".ppe\n";
        text += "radius_min = " + Fixed2(next() % 100) + "\n";
        text += "radius_max = " + Fixed2(50 + next() % 300) + "\n";
    }
    const std::uint32_t zones = 2 + next() % 5;
    for (std::uint32_t i = 0; i < zones; ++i)
    {
        text += "[z" + std::to_string(i) + "]";
        if (i > 0 && next() % 4 == 0)
            text += ":z" + std::to_string(next() % i);
        text += "\n";
        text += std::string("class = ") + classes[next() % 16] + "\n";
        for (const Line& line : lines)
        {
            const std::uint32_t how = next() % 12;
            if (how == 0)
                continue;
            text += line.name;
            if (how == 1)
            {
                text += "\n";
                continue;
            }
            text += " = ";
            if (how == 2)
            {
                // Not the whole numbers that fit no 32 bits: the C++ leaves those to the
                // platform (docs/RUST_REWRITE.md, "Where C++ left it open").
                std::uint32_t v = next() % static_cast<std::uint32_t>(values.size());
                if (v == 16 || v == 17)
                    v = 5;
                text += values[v] + "\n";
                continue;
            }
            const std::uint32_t n = next();
            switch (line.type)
            {
            case 't': text += std::to_string(n % 2000); break;
            case 'd': text += n % 4 == 0 ? std::string("-1") : std::to_string(n % 3000); break;
            case 'f': text += Fixed2(n % 400); break;
            case 'F': text += std::to_string(n % 3000); break;
            case 'p': text += Fixed2(n % 101); break;
            case 'b': text += n % 2 == 0 ? "on" : "off"; break;
            case 'r': text += n % 8 == 0 ? "true" : "false"; break;
            case 's': text += n % 7 == 0 ? "\"q" + std::to_string(n % 3) + "\"" : "fx\\" + std::to_string(n % 3); break;
            case 'h': text += hits[n % 12]; break;
            case 'e': text += "pp" + std::to_string(n % 3); break;
            case '1': text += std::to_string(n % 300); break;
            case '2': text += std::to_string(300 + n % 300); break;
            case '3': text += std::to_string(700 + n % 1500); break;
            case 'c': text += Fixed2(n % 100) + "," + Fixed2((n >> 8) % 100) + ", " + Fixed2((n >> 16) % 100); break;
            case 'a':
            {
                const std::uint32_t count = 1 + n % 3;
                for (std::uint32_t j = 0; j < count; ++j)
                    text += (j ? ", af_" : "af_") + std::to_string(j) + ", " + Fixed2((n >> (4 * (j + 1))) % 100);
                if ((n & 0x100000) != 0)
                    text += ", af_odd";
                break;
            }
            default: break;
            }
            text += "\n";
        }
    }
    noolith::game::SeedGameRandom(seed);
    std::string out;
    DumpZonesOf(ParseMadeUp(text), next, true, out);
    return out;
}

// --- weapons (Game/Weapon)

// A running sum of floats (every not-a-number counted as one), for lists too long to print.
std::uint32_t MixFloat(std::uint32_t h, float value)
{
    std::uint32_t bits = 0x7fc00000u;
    if (!std::isnan(value))
        std::memcpy(&bits, &value, 4);
    return (h ^ bits) * 16777619u;
}

std::string DumpRecoil(const noolith::game::CameraRecoil& r)
{
    return Num(r.dispersion) + " " + Num(r.dispersionInc) + " " + Num(r.dispersionFrac) + " " + Num(r.maxAngleVert) + " " + Num(r.maxAngleHorz) + " "
        + Num(r.stepAngleHorz) + " " + Num(r.relaxSpeed) + " " + Num(r.relaxSpeedAi) + " " + std::to_string(r.returnMode) + std::to_string(r.stopReturn);
}

std::string Num4(const std::array<float, 4>& v)
{
    return Num(v[0]) + " " + Num(v[1]) + " " + Num(v[2]) + " " + Num(v[3]);
}

void DumpWeaponParams(const noolith::game::WeaponParams& p, std::string& out)
{
    out += " class ";
    Escape(p.className, out);
    out += " hud ";
    Escape(p.hudSection, out);
    out += " kinds " + std::to_string(p.knife) + std::to_string(p.magazined) + std::to_string(p.shotgun) + "\n";
    out += " fire " + Num(p.oneShotTime) + " " + Num(p.modeShotTime) + " " + std::to_string(p.cycleDown) + " modes";
    for (int mode : p.fireModes)
        out += " " + std::to_string(mode);
    out += " preferred " + std::to_string(p.preferredFireMode) + " power " + Num4(p.hitPower) + " critical " + Num4(p.hitPowerCritical) + " impulse "
        + Num(p.hitImpulse) + " type " + std::to_string(static_cast<int>(p.hitType)) + " distance " + Num(p.fireDistance) + " speed " + Num(p.bulletSpeed)
        + " air " + Num(p.airResistanceFactor) + " aim " + std::to_string(p.useAimBullet) + " " + Num(p.timeToAim) + "\n";
    out += " spread " + Num(p.fireDispersionBase) + " " + Num(p.conditionDispersionFactor) + " " + Num(p.crosshairInertion) + " "
        + std::to_string(p.baseDispersionedBullets) + " probability " + Num4(p.hitProbability) + " wear " + Num(p.conditionShotDec) + " "
        + Num(p.conditionQueueShotDec) + " misfire " + std::to_string(p.misfireOldFormula) + " " + Num(p.misfireProbability) + " " + Num(p.misfireConditionK)
        + " " + Num(p.misfireStartCondition) + " " + Num(p.misfireEndCondition) + " " + Num(p.misfireStartProbability) + " " + Num(p.misfireEndProbability)
        + "\n";
    out += " recoil " + DumpRecoil(p.recoil) + " zoom " + DumpRecoil(p.zoomRecoil) + " pdm " + Num(p.pdmBase) + " " + Num(p.pdmVel) + " " + Num(p.pdmAccel)
        + " " + Num(p.pdmCrouch) + " " + Num(p.pdmCrouchNoAcc) + "\n";
    out += " magazine " + std::to_string(p.magSize) + " tracers " + std::to_string(p.hasTracers) + " ammo";
    for (const std::string& ammo : p.ammoClasses)
    {
        out += " ";
        Escape(ammo, out);
    }
    out += "\n";
    out += " knife " + Num4(p.hitPower2) + " " + Num(p.hitImpulse2) + " " + std::to_string(static_cast<int>(p.hitType2)) + " " + Num(p.splash1Dist) + " "
        + Num(p.splash2Dist) + " " + Num(p.splash1Radius) + " " + Num(p.splash2Radius) + "\n";
    out += " zoom " + std::to_string(p.zoomEnabled) + " " + Num(p.zoomRotateTime) + " " + Num(p.scopeZoomFactor) + " " + Num(p.ironsightZoomFactor) + " status "
        + std::to_string(p.scopeStatus) + " fov " + Num(p.ZoomFov(0)) + " " + Num(p.ZoomFov(1)) + " attached "
        + std::to_string(p.AttachedScope(0) != nullptr) + std::to_string(p.AttachedScope(1) != nullptr);
    for (const noolith::game::WeaponParams::Scope& scope : p.scopes)
    {
        out += " scope ";
        Escape(scope.item, out);
        out += " ";
        Escape(scope.texture, out);
        out += " " + Num(scope.zoomFactor);
    }
    out += "\n";
    out += " sounds";
    for (const auto& [name, sound] : p.sounds)
    {
        out += " ";
        Escape(name, out);
        out += "=";
        Escape(sound.file, out);
        out += "," + Num(sound.volume) + "," + Num(sound.delay);
    }
    out += "\n";
    out += " shows ";
    Escape(p.flameParticles, out);
    out += " ";
    Escape(p.smokeParticles, out);
    out += " ";
    Escape(p.shellParticles, out);
    out += " ";
    Escape(p.shotParticles, out);
    out += " " + Num3(p.firePoint) + " " + Num3(p.shellPoint) + " light " + std::to_string(p.lightEnabled) + " " + Num3(p.lightColor) + " "
        + Num(p.lightRange) + " " + Num(p.lightVarColor) + " " + Num(p.lightVarRange) + " " + Num(p.lightTime) + "\n";
    out += " misfires";
    for (int k = 0; k <= 10; ++k)
        out += " " + Num(p.MisfireProbability(static_cast<float>(k) * 0.1f));
    out += " factor " + Num(p.ConditionDispersionFactor(0.25f)) + " snd " + std::to_string(p.Sound("snd_shoot") != nullptr)
        + std::to_string(p.Sound("snd_nothing") != nullptr) + "\n";
}

void DumpShot(const noolith::game::Shot& s, std::string& out)
{
    out += " shot " + Num3(s.origin) + " " + Num3(s.direction) + " " + Num(s.speed) + " " + Num(s.power) + " " + Num(s.impulse) + " " + Num(s.maxDistance) + " "
        + Num(s.armorPiercing) + " " + Num(s.pierce) + " " + Num(s.airResistance) + " " + std::to_string(static_cast<int>(s.type)) + " "
        + std::to_string(s.tracer) + std::to_string(s.ricochet) + std::to_string(s.explosive) + std::to_string(s.magneticBeam) + std::to_string(s.aimBullet)
        + " " + Num(s.wallmarkSize) + " " + std::to_string(s.tracerColor) + " " + std::to_string(s.shotNumber) + " " + std::to_string(s.who) + " "
        + std::to_string(s.weapon);
}

// The world's ballistics, the actor's accuracy, every cartridge and every weapon of a config as
// read; then each weapon in hand for some frames (the trigger pressed and let go, fire modes,
// aiming, jams cleared, the magazine filled again) and some of its bullets flown and stopped by
// made-up surfaces.
void DumpWeaponsOf(const noolith::Ini& system, const Next& next, bool madeUp, std::string& out)
{
    using namespace noolith::game;
    static const float steps[5] = {0.016f, 0.033f, 0.05f, 0.1f, 0.25f};
    static const float directions[6][3] = {{0.0f, 0.0f, 1.0f}, {1.0f, 0.0f, 0.0f}, {0.0f, 1.0f, 0.0f}, {0.6f, 0.0f, 0.8f}, {0.0f, -1.0f, 0.0f}, {0.0f, 0.0f, 0.0f}};
    static const float shootFactors[5] = {0.0f, 0.1f, 0.5f, 1.0f, 5.0f};
    BallisticsConfig ballistics;
    ballistics.Load(system);
    out += "ballistics " + Num(ballistics.gravity) + " " + Num(ballistics.airResistanceK) + " " + Num(ballistics.minBulletSpeed) + " "
        + Num(ballistics.collisionEnergyMin) + " " + Num(ballistics.collisionEnergyMax) + " " + Num(ballistics.hitProbabilityMaxDist) + " "
        + Num(ballistics.tracerWidth) + " " + Num(ballistics.tracerLengthMax) + " " + Num(ballistics.tracerLengthMin) + " " + Num(ballistics.timeFactor) + "\n";
    ActorAccuracyParams accuracy;
    accuracy.Load(system);
    out += "accuracy " + Num(accuracy.dispBase) + " " + Num(accuracy.dispAim) + " " + Num(accuracy.dispVelFactor) + " " + Num(accuracy.dispAccelFactor) + " "
        + Num(accuracy.dispCrouchFactor) + " " + Num(accuracy.dispCrouchNoAccelFactor) + "\n";
    const std::string* airLine = system.ReadString("bullet_manager", "air_resistance_k");
    const float defaultAir = airLine ? static_cast<float>(std::atof(airLine->c_str())) : 1.0f;
    ItemCatalogue catalogue(&system);
    for (const auto& section : system.Sections())
    {
        const std::string& name = section->name;
        if (system.LineExist(name, "k_hit") || system.LineExist(name, "k_disp") || system.LineExist(name, "buck_shot") || system.LineExist(name, "k_ap"))
        {
            CartridgeParams c;
            c.Load(system, name, defaultAir);
            out += "cartridge ";
            Escape(c.section, out);
            out += " " + Num(c.kDist) + " " + Num(c.kDisp) + " " + Num(c.kHit) + " " + Num(c.kImpulse) + " " + Num(c.kAP) + " " + Num(c.kAirRes) + " "
                + Num(c.kPierce) + " " + std::to_string(c.buckShot) + " " + Num(c.impair) + " " + Num(c.wallmarkSize) + " " + std::to_string(c.tracerColor) + " "
                + std::to_string(c.tracer) + std::to_string(c.ricochet) + std::to_string(c.explosive) + std::to_string(c.magneticBeam)
                + std::to_string(c.fourToOneTracer) + "\n";
        }
        const WeaponParams* params = WeaponParams::Get(system, name);
        if (!params)
            continue;
        out += "weapon ";
        Escape(name, out);
        out += "\n";
        DumpWeaponParams(*params, out);

        Item item;
        item.section = name;
        item.ammo = params->magSize > 0 && params->magSize < 200 ? params->magSize : 12;
        if (madeUp && item.ammo > 12)
            item.ammo = 12;
        const int magazine = item.ammo;
        item.condition = static_cast<float>(40 + next() % 61) * 0.01f;
        if (!params->ammoClasses.empty())
        {
            item.ammoType = static_cast<int>(next() % (params->ammoClasses.size() + 1));
            if (next() % 8 == 0)
                item.ammoType -= 1;
        }
        Weapon weapon;
        weapon.Bind(&item, params, &catalogue);
        out += " bound " + std::to_string(weapon.FireMode()) + " " + Num(weapon.FireDispersion(0.01f)) + " type " + std::to_string(item.ammoType) + "\n";
        float time = 0.0f;
        bool trigger2 = false;
        for (int step = 0; step < 50; ++step)
        {
            const std::uint32_t what = next() % 16;
            std::string did;
            if (what == 0 || step == 0)
                weapon.SetTrigger(true);
            else if (what == 1)
                weapon.SetTrigger(false);
            else if (what == 2)
                did = " next" + std::to_string(weapon.NextFireMode());
            else if (what == 3)
                did = " prev" + std::to_string(weapon.PrevFireMode());
            else if (what == 4)
                weapon.SetZoomed(!weapon.Zoomed());
            else if (what == 5)
                weapon.ClearMisfire();
            else if (what == 6)
                item.ammo = magazine;
            else if (what == 7)
            {
                trigger2 = !trigger2;
                weapon.SetTrigger2(trigger2);
            }
            ShooterState shooter;
            shooter.velocity = static_cast<float>(next() % 80) * 0.1f;
            shooter.angularVelocity = static_cast<float>(next() % 30) * 0.1f;
            const std::uint32_t pose = next();
            shooter.crouch = (pose & 1) != 0;
            shooter.accelerated = (pose & 2) != 0;
            shooter.aiming = (pose & 12) == 0;
            Weapon::FireContext ctx;
            ctx.origin[1] = 1.6f;
            std::uint32_t way = next() % 24;
            if (way > 5)
                way = way % 4;
            if (way == 5 && !madeUp)
                way = 0;
            std::copy(directions[way], directions[way] + 3, ctx.direction);
            ctx.ownerAccuracy = ActorAccuracy(accuracy, (pose & 16) != 0 ? params : nullptr, shooter);
            ctx.difficulty = static_cast<Difficulty>(next() % 4);
            ctx.actor = next() % 4 != 0;
            ctx.ready = next() % 8 != 0;
            const float dt = steps[next() % 5];
            time += dt;
            ctx.time = time;
            ctx.who = 7;
            ctx.weaponId = 9;
            const Weapon::Frame frame = weapon.Update(dt, ctx);
            out += " f" + std::to_string(step) + did + " s" + std::to_string(static_cast<int>(weapon.GetState())) + " q" + std::to_string(weapon.FireMode()) + " n"
                + std::to_string(weapon.ShotsFired()) + " z" + std::to_string(weapon.Zoomed()) + std::to_string(weapon.TriggerDown())
                + std::to_string(weapon.IsMisfire()) + " ammo " + std::to_string(item.ammo) + " " + Num(item.condition) + " disp " + Num(weapon.CurrentDispersion())
                + " " + Num(ctx.ownerAccuracy) + " recoil " + Num(weapon.Recoil().Pitch()) + " " + Num(weapon.Recoil().Yaw()) + " "
                + Num(weapon.Recoil().DeltaPitch()) + " " + Num(weapon.Recoil().DeltaYaw()) + " " + std::to_string(weapon.Recoil().Active()) + " flags "
                + std::to_string(frame.shotSound) + std::to_string(frame.emptyClick) + std::to_string(frame.misfire) + std::to_string(frame.magazineEmpty)
                + std::to_string(frame.wantReload) + std::to_string(frame.fireModeChanged) + std::to_string(frame.swing) + std::to_string(frame.swingSecond)
                + " shots " + std::to_string(frame.shotCount) + " " + std::to_string(frame.shots.size());
            std::uint32_t sum = 2166136261u;
            for (std::size_t i = 0; i < frame.shots.size(); ++i)
            {
                if (i < 3)
                    DumpShot(frame.shots[i], out);
                for (int k = 0; k < 3; ++k)
                    sum = MixFloat(sum, frame.shots[i].direction[k]);
                sum = MixFloat(sum, frame.shots[i].power);
            }
            if (frame.shots.size() > 3)
                out += " sum " + std::to_string(sum);
            out += "\n";
            if (frame.shots.empty() || next() % 2 != 0)
                continue;
            // One of its bullets flown, and stopped by something on its way.
            ballistics.shadowOfChernobyl = next() % 6 == 0;
            Bullet bullet(frame.shots[0], ballistics);
            const std::uint32_t meets = 1 + next() % 3;
            for (std::uint32_t leg = 0; leg < 6; ++leg)
            {
                float from[3], to[3];
                const bool flying = bullet.Advance(0.05f, from, to);
                out += "  leg " + std::to_string(flying) + " " + Num3(from) + " " + Num3(to) + " " + Num(bullet.Speed()) + " " + Num(bullet.FlyDistance()) + " "
                    + std::to_string(bullet.Done()) + " " + Num3(bullet.Direction()) + "\n";
                if (!flying)
                    break;
                if (leg + 1 != meets && leg != 4)
                    continue;
                float point[3], normal[3];
                for (int k = 0; k < 3; ++k)
                    point[k] = (from[k] + to[k]) * 0.5f;
                for (float& v : normal)
                    v = static_cast<float>(static_cast<int>(next() % 21) - 10) * 0.1f;
                noolith::GameMaterial material;
                material.shootFactor = shootFactors[next() % 5];
                material.densityFactor = next() % 3 == 0 ? 0.5f : 0.0f;
                material.flags = next() % 4 == 0 ? static_cast<std::uint32_t>(noolith::GameMaterial::NoRicochet) : 0u;
                const bool bare = next() % 5 == 0;
                const Bullet::Impact impact = bullet.HitSurface(point, normal, bare ? nullptr : &material);
                const Hit hit = bullet.MakeHit(impact, "bip01_spine");
                const float probability = static_cast<float>(next() % 101) * 0.01f;
                const bool hits = bullet.HitsActor(0.5f, probability, 1.0f, static_cast<float>(next() % 50) * 0.1f);
                out += "  met " + Num(impact.power) + " " + Num(impact.impulse) + " " + std::to_string(impact.stopped) + std::to_string(impact.ricochet)
                    + std::to_string(impact.pierced) + std::to_string(impact.passed) + " hit " + std::to_string(static_cast<int>(hit.type)) + " " + Num(hit.power)
                    + " " + Num(hit.impulse) + " " + Num(hit.armorPiercing) + " " + Num3(hit.direction) + " " + std::to_string(hit.who) + " "
                    + std::to_string(hit.weapon) + " " + std::to_string(hit.aimBullet) + " at " + Num3(bullet.Position()) + " " + std::to_string(hits) + "\n";
            }
            ballistics.shadowOfChernobyl = false;
        }
    }
}

std::string DumpWeapons(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    std::string out;
    DumpWeaponsOf(system, next, false, out);
    return out;
}

// Made-up weapons: the ballistics, the actor, cartridges, scopes and weapons of every class with
// most of a weapon's lines, their values mostly of the line's kind, now and then of any shape.
std::string DumpWeaponSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    struct Line
    {
        const char* name;
        char type;
    };
    // What a line's value is, mostly: f a number with two decimals up to 4, p up to 1, n a whole
    // number up to 60, b a switch, s a name, h a hit type, 4 four numbers, 3 three, m fire
    // modes, a ammo sections, c scope sections, r a rate of fire, v a bullet's speed, k a scope
    // status, w a sound with its volume and delay.
    const auto Typed = [&](char type, std::uint32_t n) -> std::string {
        static const char* const hits[6] = {"fire_wound", "wound", "strike", "explosion", "burn", "nonsense"};
        switch (type)
        {
        case 'f': return Fixed2(n % 400);
        case 'p': return Fixed2(n % 101);
        case 'n': return std::to_string(n % 60);
        case 'b': return n % 2 == 0 ? "on" : "off";
        case 's': return "fx\\" + std::to_string(n % 3);
        case 'h': return hits[n % 6];
        case '4': return Fixed2(n % 100) + ", " + Fixed2((n >> 4) % 100) + (n % 3 == 0 ? "" : ", " + Fixed2((n >> 8) % 100) + ", " + Fixed2((n >> 12) % 100));
        case '3': return Fixed2(n % 100) + ", " + Fixed2((n >> 4) % 100) + ", " + Fixed2((n >> 8) % 100);
        case 'm': return n % 4 == 0 ? "1" : n % 4 == 1 ? "1, -1" : n % 4 == 2 ? "1, 3, -1" : "2, x, -1";
        case 'a': return n % 3 == 0 ? "a0" : n % 3 == 1 ? "a1, a2" : "a3,a0, nothing";
        case 'c': return n % 3 == 0 ? "sc0" : n % 3 == 1 ? "sc1, sc2" : " sc2 ,,nothing";
        case 'r': return std::to_string(60 + n % 1200);
        case 'v': return std::to_string(100 + n % 900);
        case 'k': return std::to_string(n % 3);
        case 'w': return "snd\\" + std::to_string(n % 4) + (n % 3 == 0 ? "" : ", " + Fixed2((n >> 4) % 100) + (n % 3 == 1 ? "" : ", " + Fixed2((n >> 8) % 50)));
        default: return "";
        }
    };
    const auto Lines = [&](const Line* lines, std::size_t count, std::string& text) {
        for (std::size_t i = 0; i < count; ++i)
        {
            const std::uint32_t how = next() % 10;
            if (how == 0)
                continue;
            text += lines[i].name;
            if (how == 1)
            {
                text += "\n";
                continue;
            }
            text += " = ";
            if (how == 2)
            {
                // fire_modes is read with std::atoi: not the whole numbers that fit no 32 bits
                // (docs/RUST_REWRITE.md, "Where C++ left it open").
                std::uint32_t v = next() % static_cast<std::uint32_t>(values.size());
                if (lines[i].type == 'm' && (v == 16 || v == 17))
                    v = 5;
                text += values[v] + "\n";
                continue;
            }
            text += Typed(lines[i].type, next()) + "\n";
        }
    };
    static const Line world[] = {{"gravity_const", 'f'}, {"air_resistance_k", 'p'}, {"min_bullet_speed", 'f'}, {"collision_energy_min", 'p'},
        {"collision_energy_max", 'p'}, {"hit_probability_max_dist", 'f'}, {"tracer_width", 'p'}, {"tracer_length_max", 'n'}, {"tracer_length_min", 'f'},
        {"bullet_velocity_time_factor", 'f'}};
    static const Line actor[] = {{"disp_base", 'f'}, {"disp_aim", 'p'}, {"disp_vel_factor", 'f'}, {"disp_accel_factor", 'f'}, {"disp_crouch_factor", 'p'},
        {"disp_crouch_no_acc_factor", 'p'}};
    static const Line ammo[] = {{"k_dist", 'f'}, {"k_disp", 'f'}, {"k_hit", 'f'}, {"k_impulse", 'f'}, {"k_ap", 'p'}, {"k_pierce", 'p'}, {"tracer_color_ID", 'n'},
        {"k_air_resistance", 'f'}, {"tracer", 'b'}, {"buck_shot", 'k'}, {"impair", 'f'}, {"wm_size", 'p'}, {"allow_ricochet", 'b'},
        {"magnetic_beam_shot", 'b'}, {"4to1_tracer", 'b'}, {"explosive", 'b'}};
    static const Line scope[] = {{"scope_name", 's'}, {"scope_texture", 's'}, {"scope_zoom_factor", 'n'}};
    static const Line gun[] = {{"hud", 's'}, {"rpm_mode_2", 'r'}, {"cycle_down", 'b'}, {"fire_dispersion_base", 'p'}, {"hit_power", '4'},
        {"hit_power_critical", '4'}, {"hit_impulse", 'n'}, {"hit_type", 'h'}, {"fire_distance", 'n'}, {"bullet_speed", 'v'}, {"use_aim_bullet", 'b'},
        {"time_to_aim", 'p'}, {"air_resistance_factor", 'f'}, {"flame_particles", 's'}, {"smoke_particles", 's'}, {"shell_particles", 's'},
        {"shot_particles", 's'}, {"fire_point", '3'}, {"shell_point", '3'}, {"light_disabled", 'b'}, {"light_color", '3'}, {"light_range", 'f'},
        {"light_var_color", 'p'}, {"light_var_range", 'p'}, {"light_time", 'p'}, {"ammo_mag_size", 'n'}, {"ammo_class", 'a'},
        {"fire_dispersion_condition_factor", 'n'}, {"misfire_start_condition", 'p'}, {"misfire_end_condition", 'p'}, {"misfire_start_prob", 'p'},
        {"misfire_end_prob", 'p'}, {"misfire_probability", 'p'}, {"misfire_condition_k", 'p'}, {"condition_shot_dec", 'p'},
        {"condition_queue_shot_dec", 'p'}, {"zoom_enabled", 'b'}, {"zoom_rotate_time", 'p'}, {"scope_zoom_factor", 'n'}, {"ironsight_zoom_factor", 'n'},
        {"scope_status", 'k'}, {"scope_texture", 's'}, {"scopes_sect", 'c'}, {"scope_name", 's'}, {"tracers", 'b'}, {"crosshair_inertion", 'f'},
        {"PDM_disp_base", 'f'}, {"PDM_disp_vel_factor", 'f'}, {"PDM_disp_accel_factor", 'f'}, {"PDM_disp_crouch", 'f'}, {"PDM_disp_crouch_no_acc", 'f'},
        {"hit_probability_gd_novice", 'p'}, {"hit_probability_gd_stalker", 'p'}, {"hit_probability_gd_veteran", 'p'}, {"hit_probability_gd_master", 'p'},
        {"cam_return", 'k'}, {"cam_return_stop", 'k'}, {"cam_relax_speed", 'n'}, {"cam_relax_speed_ai", 'n'}, {"cam_max_angle", 'n'},
        {"cam_max_angle_horz", 'n'}, {"cam_step_angle_horz", 'f'}, {"cam_dispersion_frac", 'p'}, {"cam_dispersion", 'f'}, {"cam_dispersion_inc", 'p'},
        {"zoom_cam_relax_speed", 'n'}, {"zoom_cam_relax_speed_ai", 'n'}, {"zoom_cam_max_angle", 'n'}, {"zoom_cam_max_angle_horz", 'n'},
        {"zoom_cam_step_angle_horz", 'f'}, {"zoom_cam_dispersion_frac", 'p'}, {"zoom_cam_dispersion", 'f'}, {"zoom_cam_dispersion_inc", 'p'},
        {"base_dispersioned_bullets_count", 'k'}, {"fire_modes", 'm'}, {"preffered_fire_mode", 'k'}, {"hit_power_2", '4'}, {"hit_impulse_2", 'n'},
        {"hit_type_2", 'h'}, {"splash1_dist", 'f'}, {"spash1_dist", 'f'}, {"splash2_dist", 'f'}, {"spash2_dist", 'f'}, {"splash1_radius", 'f'},
        {"splash2_radius", 'f'}, {"spash2_radius", 'f'}, {"snd_shoot", 'w'}, {"snd_empty", 'w'}, {"snd_reload", 'w'}, {"snd_draw", 'w'}, {"sound_other", 'w'}};
    static const char* const classes[8] = {"WP_AK74", "WP_AK74", "WP_PM", "WP_KNIFE", "WP_BM16", "WP_SHOTG", "WP_ASHTG", "wp_knife"};
    std::string text;
    if (next() % 6 != 0)
    {
        text += "[bullet_manager]\n";
        Lines(world, std::size(world), text);
    }
    if (next() % 6 != 0)
    {
        text += "[actor]\n";
        Lines(actor, std::size(actor), text);
    }
    for (int i = 0; i < 4; ++i)
    {
        text += "[a" + std::to_string(i) + "]\n";
        Lines(ammo, std::size(ammo), text);
    }
    for (int i = 0; i < 3; ++i)
    {
        text += "[sc" + std::to_string(i) + "]\n";
        Lines(scope, std::size(scope), text);
    }
    const std::uint32_t guns = 2 + next() % 4;
    for (std::uint32_t i = 0; i < guns; ++i)
    {
        text += "[w" + std::to_string(i) + "]";
        if (i > 0 && next() % 4 == 0)
            text += ":w" + std::to_string(next() % i);
        text += "\n";
        if (next() % 10 != 0)
            text += std::string("class = ") + classes[next() % 8] + "\n";
        const std::uint32_t rate = next() % 12;
        if (rate == 0)
            text += "rpm = " + values[next() % values.size()] + "\n";
        else if (rate != 1)
            text += "rpm = " + std::to_string(60 + next() % 1200) + "\n";
        Lines(gun, std::size(gun), text);
    }
    noolith::game::SeedGameRandom(seed);
    std::string out;
    DumpWeaponsOf(ParseMadeUp(text), next, true, out);
    return out;
}

// --- the actor and the world's items (Game/Actor, Game/World)

void DumpInventory(const noolith::game::Actor& actor, std::string& out)
{
    using namespace noolith::game;
    for (const Item* i : actor.inventory.All())
    {
        out += "  item " + std::to_string(i->id) + " ";
        Escape(i->section, out);
        out += " " + std::to_string(static_cast<int>(i->place)) + " " + std::to_string(i->slot) + " " + std::to_string(i->ammo) + " " + std::to_string(i->ammoType)
            + " " + std::to_string(i->portions) + " " + std::to_string(i->addons) + " " + Num(i->condition) + " " + Num(i->Weight()) + " " + Num(i->Cost()) + "\n";
    }
}

void DumpActorState(const noolith::game::Actor& actor, std::string& out)
{
    const noolith::game::ActorCondition& c = actor.condition;
    out += " n" + std::to_string(actor.inventory.Count()) + " belt " + std::to_string(actor.inventory.BeltWidth()) + " "
        + std::to_string(actor.inventory.Belt().size()) + " ruck " + std::to_string(actor.inventory.Ruck().size()) + " w " + Num(actor.inventory.TotalWeight())
        + " " + Num(actor.MaxCarryWeight()) + " hp " + Num(c.health) + " " + Num(c.power) + " " + Num(c.maxPower) + " " + Num(c.radiation) + " "
        + Num(c.satiety) + " " + Num(c.bleeding) + " " + Num(c.psyHealth) + " " + Num(c.alcohol) + " wounds " + std::to_string(c.wounds.List().size())
        + " boosts " + std::to_string(c.boosters.size()) + " " + std::to_string(c.IsDead()) + std::to_string(c.IsCantWalk()) + std::to_string(c.IsCantSprint())
        + std::to_string(c.IsLimping()) + std::to_string(actor.justDied) + std::to_string(actor.Reloading()) + " slot " + std::to_string(actor.activeSlot)
        + " money " + std::to_string(actor.money) + " who " + std::to_string(c.lastHitter) + "\n";
}

// An actor of a config started as a new game, then put through made-up doings (items taken,
// moved, used and dropped, reloading, shooting, hits, time going by, saved and read back).
void DumpActorOf(const noolith::Ini& system, const Next& next, const std::function<bool(const std::string&, std::string&)>& readConfig, std::string& out)
{
    using namespace noolith::game;
    ItemCatalogue catalogue(&system);
    std::vector<std::string> pool, ammoPool;
    for (const auto& section : system.Sections())
        if (const ItemInfo* info = catalogue.Get(section->name))
        {
            pool.push_back(section->name);
            if (info->kind == ItemKind::Ammo)
                ammoPool.push_back(section->name);
        }
    Actor actor;
    std::string events;
    actor.onItemEvent = [&events](const Item& item, const std::string& what) { events += " event " + what + " " + std::to_string(item.id); };
    actor.NewGame(catalogue, readConfig);
    out += "actor ";
    Escape(actor.name, out);
    out += " ";
    Escape(actor.icon, out);
    out += " ";
    Escape(actor.community, out);
    out += " " + std::to_string(actor.rank) + " " + std::to_string(actor.reputation) + " " + std::to_string(actor.money) + " belt "
        + std::to_string(actor.inventory.maxBelt) + " " + Num(actor.inventory.maxWeight) + " difficulty " + std::to_string(static_cast<int>(actor.GetDifficulty()))
        + " " + Num(actor.HitProbability()) + " pool " + std::to_string(pool.size()) + "\n";
    const ActorCondition& c = actor.condition;
    out += " rates " + Num(c.satietyV) + " " + Num(c.radiationV) + " " + Num(c.satietyPowerV) + " " + Num(c.satietyHealthV) + " " + Num(c.satietyCritical) + " "
        + Num(c.radiationHealthV) + " " + Num(c.bleedingV) + " " + Num(c.healthRestoreV) + " " + Num(c.psyHealthV) + " " + Num(c.alcoholV) + " "
        + Num(c.jumpPower) + " " + Num(c.jumpWeightPower) + " " + Num(c.overweightJumpK) + " " + Num(c.standPower) + " " + Num(c.walkPower) + " "
        + Num(c.walkWeightPower) + " " + Num(c.overweightWalkK) + " " + Num(c.accelK) + " " + Num(c.sprintK) + " " + Num(c.powerLeakSpeed) + " "
        + Num(c.limpingBegin) + " " + Num(c.limpingEnd) + " " + Num(c.cantWalkBegin) + " " + Num(c.cantWalkEnd) + " " + Num(c.cantSprintBegin) + " "
        + Num(c.cantSprintEnd) + " " + Num(c.maxWalkWeight) + " " + Num(c.woundIncarnationV) + " " + Num(c.rules.healthHitPart) + " " + Num(c.rules.powerHitPart)
        + " " + Num(c.rules.minWoundSize) + " " + Num(c.killHitThreshold) + " " + Num(c.lastChanceHealth) + " " + Num(c.invulnerableTime) + "\n";
    out += " quick";
    for (const std::string& q : actor.quickSlots)
    {
        out += " ";
        Escape(q, out);
    }
    out += "\n";
    DumpActorState(actor, out);
    DumpInventory(actor, out);
    if (pool.empty())
        return;

    static const char* const bones[4] = {"", "bip01_head", "bip01_spine", "bip01_l_finger0"};
    static const char* const properties[4] = {"health_restore_speed", "burn_immunity", "additional_inventory_weight", "nothing"};
    const float eye[3] = {0.0f, 1.6f, 0.0f}, forward[3] = {0.0f, 0.0f, 1.0f};
    float time = 0.0f;
    for (int step = 0; step < 150; ++step)
    {
        const std::uint32_t what = next() % 22;
        const std::uint32_t pick = next();
        const std::uint32_t r = next();
        const std::vector<Item*> all = actor.inventory.All();
        Item* item = all.empty() ? nullptr : all[pick % all.size()];
        const std::string& section = pool[r % pool.size()];
        out += " op" + std::to_string(what);
        if (actor.condition.IsDead() && pick % 4 == 0)
        {
            // Back on its feet, so the rest of the run has someone to happen to.
            actor.condition.health = 0.5f;
            out += " revived";
        }
        if (what == 0)
        {
            const ItemInfo* info = catalogue.Get(section);
            int same = 0;
            for (const Item* i : all)
                same += i->section == section ? 1 : 0;
            if (info && (info->kind != ItemKind::Ammo || same < 4) && all.size() < 60)
            {
                Item* added = actor.inventory.Add(section, (pick & 1) != 0);
                out += " add " + std::to_string(added ? added->id : 0);
            }
        }
        else if (what == 1)
        {
            if (!ammoPool.empty())
            {
                const std::string& ammo = ammoPool[r % ammoPool.size()];
                int same = 0;
                for (const Item* i : all)
                    same += i->section == ammo ? 1 : 0;
                if (same < 4)
                    actor.inventory.AddAmmo(ammo, static_cast<int>(pick % 40));
                out += " ammo " + std::to_string(actor.inventory.AmmoCount(ammo));
            }
        }
        else if (what == 2)
        {
            const int slot = (r & 3) == 0 ? static_cast<int>(r % 15) - 1 : item && item->info ? item->info->slot : 0;
            out += " can " + std::to_string(actor.inventory.CanPutInSlot(item, slot));
            out += " slot " + std::to_string(actor.inventory.ToSlot(item, slot));
        }
        else if (what == 3)
        {
            out += " can " + std::to_string(actor.inventory.CanPutInBelt(item));
            out += " belt " + std::to_string(actor.inventory.ToBelt(item));
        }
        else if (what == 4)
            out += " ruck " + std::to_string(actor.inventory.ToRuck(item));
        else if (what == 5)
            out += " use " + std::to_string(actor.Use(item));
        else if (what == 6)
        {
            const int index = static_cast<int>(r % 6) - 1;
            const Item* quick = actor.QuickSlotItem(index);
            out += " quick " + std::to_string(quick ? quick->id : 0);
            out += " " + std::to_string(actor.UseQuickSlot(index));
        }
        else if (what == 7)
        {
            if (r % 3 == 0)
                out += " drop " + std::to_string(actor.Drop(item));
        }
        else if (what == 8)
        {
            actor.SelectSlot(static_cast<int>(r % 14));
            const Item* active = actor.ActiveItem();
            out += " select " + std::to_string(active ? active->id : 0);
        }
        else if (what == 9)
            out += " start " + std::to_string(actor.StartReload());
        else if (what == 10)
        {
            actor.FinishReload();
            out += " finish";
        }
        else if (what == 11)
            out += " reload " + std::to_string(actor.Reload(item));
        else if (what == 12)
            out += " unload " + std::to_string(actor.Unload(item));
        else if (what == 13 || what == 20)
        {
            Hit hit;
            hit.type = static_cast<HitType>(pick % 12);
            hit.power = static_cast<float>(r % 40) * 0.01f;
            hit.armorPiercing = static_cast<float>((r >> 8) % 60) * 0.01f;
            hit.bone = bones[(pick >> 4) % 4];
            hit.who = 40 + pick % 3;
            hit.aimBullet = (pick & 64) != 0;
            const HitEffect e = actor.TakeHit(hit);
            out += " hit " + Num(e.health) + " " + Num(e.power) + " " + Num(e.radiation) + " " + Num(e.psyHealth) + " " + Num(e.woundSize);
        }
        else if (what == 14 || what == 21)
        {
            Motion motion;
            motion.moving = (pick & 1) != 0;
            motion.accelerated = (pick & 2) != 0;
            motion.sprinting = (pick & 4) != 0;
            motion.jumped = (pick & 8) != 0;
            const float real = static_cast<float>(r % 300) * 0.01f;
            actor.Update(real * static_cast<float>(1 + (pick >> 4) % 10), real, motion);
            out += " time";
        }
        else if (what == 15)
        {
            if (!actor.ActiveItem())
                actor.SelectSlot(2 + static_cast<int>((r >> 4) % 2));
            actor.weapon.SetTrigger((pick & 1) != 0);
            ShooterState shooter;
            shooter.velocity = static_cast<float>(r % 60) * 0.1f;
            shooter.crouch = (pick & 2) != 0;
            shooter.aiming = (pick & 4) != 0;
            for (int k = 0; k < 3; ++k)
            {
                time += 0.05f;
                const Weapon::Frame frame = actor.UpdateWeapon(0.05f, eye, forward, shooter, (pick & 24) != 0, time);
                out += " shots " + std::to_string(frame.shots.size()) + " " + std::to_string(frame.emptyClick) + std::to_string(frame.misfire)
                    + std::to_string(frame.wantReload) + " s" + std::to_string(static_cast<int>(actor.weapon.GetState()));
                if (!frame.shots.empty())
                    out += " " + Num3(frame.shots[0].direction) + " " + Num(frame.shots[0].power);
            }
        }
        else if (what == 16)
        {
            actor.SetDifficulty(static_cast<Difficulty>(r % 4));
            out += " difficulty " + Num(actor.HitProbability()) + " " + Num(actor.condition.killHitThreshold) + " " + Num(actor.condition.lastChanceHealth) + " "
                + Num(actor.condition.invulnerableTime) + " " + Num(actor.condition.rules.immunities[HitType::FireWound]);
        }
        else if (what == 17)
        {
            if (!ammoPool.empty())
            {
                const std::string& ammo = ammoPool[r % ammoPool.size()];
                out += " take " + std::to_string(actor.inventory.TakeAmmo(ammo, static_cast<int>(pick % 40)));
            }
        }
        else if (what == 18)
        {
            if (item)
                actor.quickSlots[pick % 4] = item->section;
            out += " property " + Num(actor.BeltProperty(properties[r % 4]));
            const Item* found = actor.inventory.FindSection(section);
            out += " " + std::to_string(found ? found->id : 0);
            found = actor.inventory.Find(pick % 40);
            out += " " + std::to_string(found ? found->id : 0);
        }
        else if (what == 19)
        {
            const std::string saved = actor.ToJson();
            Actor copy;
            const bool read = copy.FromJson(saved, catalogue);
            out += " saved " + std::to_string(read) + " " + Crc(saved) + " " + Crc(copy.ToJson()) + " " + std::to_string(copy.FromJson("[1]", catalogue));
            WorldItem lying;
            lying.section = section;
            lying.condition = static_cast<float>(pick % 101) * 0.01f;
            lying.ammo = static_cast<int>(pick % 7) - 1;
            lying.portions = static_cast<int>(r % 4) - 1;
            lying.ammoType = static_cast<int>(r % 3);
            int same = 0;
            for (const Item* i : all)
                same += i->section == section ? 1 : 0;
            if (all.size() < 60 && same < 4)
                out += " lying " + std::to_string(actor.TakeWorldItem(lying));
        }
        out += events + "\n";
        events.clear();
        DumpActorState(actor, out);
        if (step % 10 == 9)
            DumpInventory(actor, out);
    }
    out += actor.ToJson() + "\n";
}

std::string DumpActors(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    const auto readConfig = [&configs](const std::string& path, std::string& text) {
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + path), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    std::string out;
    DumpActorOf(system, next, readConfig, out);
    return out;
}

// A made-up game for the actor: the inventory's limits, the actor's settings by difficulty, food
// and medicine, ammunition, guns, outfits, helmets and artefacts, and a character with supplies.
std::string DumpActorSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string>& values = MadeUpValues();
    struct Line
    {
        const char* name;
        char type;
    };
    // A line's value, mostly: s a small rate (thousandths), f up to 4, p up to 1, n a whole
    // number up to 60, b a switch, t one to three, m a signed part of one.
    const auto Lines = [&](const Line* lines, std::size_t count, std::string& text) {
        for (std::size_t i = 0; i < count; ++i)
        {
            const std::uint32_t how = next() % 10;
            if (how == 0)
                continue;
            text += lines[i].name;
            text += " = ";
            if (how == 1)
            {
                // Not the whole numbers that fit no 32 bits (docs/RUST_REWRITE.md, "Where C++ left it open").
                std::uint32_t v = next() % static_cast<std::uint32_t>(values.size());
                if (v == 16 || v == 17)
                    v = 5;
                text += values[v] + "\n";
                continue;
            }
            const std::uint32_t n = next();
            switch (lines[i].type)
            {
            case 's': text += "0.0" + std::to_string(n % 100); break;
            case 'f': text += Fixed2(n % 400); break;
            case 'p': text += Fixed2(n % 101); break;
            case 'n': text += std::to_string(n % 60); break;
            case 'b': text += n % 2 == 0 ? "true" : "false"; break;
            case 't': text += std::to_string(1 + n % 3); break;
            case 'm': text += (n % 4 == 0 ? "-" : "") + Fixed2((n >> 2) % 60); break;
            default: break;
            }
            text += "\n";
        }
    };
    static const Line condition[] = {{"satiety_v", 's'}, {"radiation_v", 's'}, {"satiety_power_v", 's'}, {"satiety_health_v", 's'}, {"satiety_critical", 'p'},
        {"radiation_health_v", 's'}, {"bleeding_v", 's'}, {"health_restore_v", 's'}, {"psy_health_v", 's'}, {"alcohol_v", 's'}, {"jump_power", 's'},
        {"jump_weight_power", 's'}, {"overweight_jump_k", 'f'}, {"stand_power", 's'}, {"walk_power", 's'}, {"walk_weight_power", 's'},
        {"overweight_walk_k", 'f'}, {"accel_k", 'f'}, {"sprint_k", 'n'}, {"max_power_leak_speed", 's'}, {"limping_power_begin", 'p'},
        {"limping_power_end", 'p'}, {"cant_walk_power_begin", 's'}, {"cant_walk_power_end", 'p'}, {"cant_sprint_power_begin", 'p'},
        {"cant_sprint_power_end", 'p'}, {"max_walk_weight", 'n'}, {"wound_incarnation_v", 's'}, {"health_hit_part", 'p'}, {"power_hit_part", 'p'},
        {"min_wound_size", 's'}};
    static const Line immunities[] = {{"burn_immunity", 'p'}, {"strike_immunity", 'p'}, {"shock_immunity", 'p'}, {"wound_immunity", 'p'},
        {"radiation_immunity", 'p'}, {"telepatic_immunity", 'p'}, {"chemical_burn_immunity", 'p'}, {"explosion_immunity", 'p'}, {"fire_wound_immunity", 'p'}};
    static const Line threshold[] = {{"killing_hit_treshold", 'p'}, {"last_chance_health", 'p'}, {"invulnerable_time", 'n'}};
    static const Line food[] = {{"inv_weight", 'f'}, {"cost", 'n'}, {"eat_portions_num", 't'}, {"eat_health", 'm'}, {"eat_power", 'm'}, {"eat_max_power", 'm'},
        {"eat_satiety", 'm'}, {"eat_radiation", 'm'}, {"eat_alcohol", 'm'}, {"wounds_heal_perc", 'p'}, {"boost_time", 'f'}, {"boost_health_restore", 's'},
        {"boost_power_restore", 's'}, {"boost_radiation_restore", 's'}, {"boost_bleeding_restore", 's'}, {"boost_max_weight", 'n'},
        {"boost_radiation_protection", 'p'}, {"boost_fire_wound_immunity", 'p'}, {"quest_item", 'b'}};
    static const Line ammo[] = {{"inv_weight", 'f'}, {"cost", 'n'}, {"k_hit", 'f'}, {"k_ap", 'p'}, {"impair", 'f'}, {"buck_shot", 't'}};
    static const Line gun[] = {{"inv_weight", 'f'}, {"cost", 'n'}, {"ammo_mag_size", 'n'}, {"ammo_elapsed", 'n'}, {"hit_power", 'p'}, {"hit_impulse", 'n'},
        {"fire_distance", 'n'}, {"fire_dispersion_base", 'p'}, {"misfire_probability", 's'}, {"misfire_condition_k", 'p'}, {"condition_shot_dec", 's'},
        {"cam_dispersion", 'f'}, {"cam_max_angle", 'n'}, {"PDM_disp_base", 'f'}, {"zoom_enabled", 'b'}};
    static const Line outfit[] = {{"inv_weight", 'f'}, {"cost", 'n'}, {"artefact_count", 'n'}, {"additional_inventory_weight", 'n'}, {"default_to_ruck", 'b'},
        {"helmet_avaliable", 'b'}, {"burn_protection", 'p'}, {"strike_protection", 'p'}, {"shock_protection", 'p'}, {"wound_protection", 'p'},
        {"radiation_protection", 'p'}, {"telepatic_protection", 'p'}, {"chemical_burn_protection", 'p'}, {"explosion_protection", 'p'},
        {"fire_wound_protection", 'p'}, {"hit_fraction_actor", 'p'}, {"power_loss", 'p'}};
    static const Line artefact[] = {{"inv_weight", 'f'}, {"cost", 'n'}, {"belt", 'b'}, {"health_restore_speed", 's'}, {"radiation_restore_speed", 's'},
        {"satiety_restore_speed", 's'}, {"power_restore_speed", 's'}, {"bleeding_restore_speed", 's'}, {"additional_inventory_weight", 'n'}};
    static const char* const difficulties[4] = {"gd_novice", "gd_stalker", "gd_veteran", "gd_master"};
    std::string text = "[inventory]\n";
    if (next() % 4 != 0)
        text += "max_belt = " + std::to_string(next() % 7) + "\n";
    if (next() % 4 != 0)
        text += "max_weight = " + std::to_string(20 + next() % 60) + "\n";
    text += "[actor]\nmoney = " + std::to_string(next() % 5000) + "\n";
    if (next() % 4 != 0)
        text += "condition_sect = cond\n";
    if (next() % 4 != 0)
        text += "damage = dmg\n";
    if (next() % 3 == 0)
        text += "immunities_sect = imm_all\n";
    for (const char* difficulty : difficulties)
        if (next() % 3 != 0)
            text += std::string("hit_probability_") + difficulty + " = " + Fixed2(next() % 101) + "\n";
    text += "disp_base = " + Fixed2(next() % 300) + "\n";
    text += "disp_vel_factor = " + Fixed2(next() % 300) + "\n";
    text += "[cond]\n";
    Lines(condition, std::size(condition), text);
    text += "[actor_condition]\n";
    Lines(condition, std::size(condition), text);
    text += "[dmg]\ndefault = 1.0, -1, 1.0\nbip01_head = " + Fixed2(next() % 400);
    text += ", 0, " + Fixed2(next() % 200) + "\n";
    text += "bip01_l_finger0 = 0.0, 4, 0.0\n[imm_all]\n";
    Lines(immunities, std::size(immunities), text);
    for (const char* difficulty : difficulties)
    {
        if (next() % 3 != 0)
        {
            text += std::string("[actor_immunities_") + difficulty + "]\n";
            Lines(immunities, std::size(immunities), text);
        }
        if (next() % 3 != 0)
        {
            text += std::string("[actor_thd_") + difficulty + "]\n";
            Lines(threshold, std::size(threshold), text);
        }
    }
    text += "[bones]\nhit_fraction_actor = 0.1\ndefault = 0, 0.05, 0\nbip01_head = 0, " + Fixed2(next() % 60) + ", 0\n[wear]\n";
    Lines(immunities, std::size(immunities), text);
    for (int i = 0; i < 3; ++i)
    {
        text += "[med" + std::to_string(i) + "]\nclass = " + (next() % 2 == 0 ? "S_FOOD" : "II_MEDKI") + "\ninv_grid_x = 1\n";
        Lines(food, std::size(food), text);
        // Boxes of ten rounds or more, and few boxes of a kind below: which of two boxes as full
        // gives its rounds first is std::sort's business past sixteen of them.
        text += "[ammo" + std::to_string(i) + "]\nclass = AMMO_S\ninv_grid_x = 2\n";
        text += "box_size = " + std::to_string(10 + next() % 50) + "\n";
        Lines(ammo, std::size(ammo), text);
        text += "[gun" + std::to_string(i) + "]\nclass = " + (next() % 2 == 0 ? "WP_PM" : "WP_AK74") + "\ninv_grid_x = 3\n";
        text += "slot = " + std::to_string(1 + next() % 2) + "\n";
        text += "rpm = " + std::to_string(60 + next() % 900) + "\n";
        const std::uint32_t takes = next() % 4;
        if (takes != 0)
            text += std::string("ammo_class = ammo") + std::to_string(next() % 3) + (takes == 2 ? ", ammo0" : takes == 3 ? ", nothing, ammo2" : "") + "\n";
        if (next() % 2 == 0)
            text += "fire_modes = 1, -1\n";
        Lines(gun, std::size(gun), text);
        text += "[suit" + std::to_string(i) + "]\nclass = E_STLK\ninv_grid_x = 4\nslot = 6\n";
        if (next() % 2 == 0)
            text += "bones_koeff_protection = bones\n";
        if (next() % 2 == 0)
            text += "immunities_sect = wear\n";
        Lines(outfit, std::size(outfit), text);
        text += "[af" + std::to_string(i) + "]\nclass = ARTEFACT\ninv_grid_x = 5\n";
        if (next() % 2 == 0)
            text += "hit_absorbation_sect = imm_all\n";
        Lines(artefact, std::size(artefact), text);
    }
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 6\nslot = 11\n";
    Lines(outfit, std::size(outfit), text);
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 7\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";

    // The character: the actor's among others, its supplies as the games write them.
    std::string xml = "<xml>\n<specific_character id=\"stalker\"><name>other</name><supplies>[spawn] \\n knife</supplies></specific_character>\n";
    const std::uint32_t who = next() % 8;
    if (who != 0)
    {
        xml += "<specific_character id=\"actor\" team_default=\"1\">\n";
        if (next() % 3 != 0)
            xml += "<name>st_name_" + std::to_string(next() % 9) + "</name>\n";
        if (next() % 3 != 0)
            xml += "<icon>ui_actor_" + std::to_string(next() % 9) + "</icon>\n";
        if (next() % 3 != 0)
            xml += "<community>actor_dolg</community>\n";
        if (next() % 2 == 0)
            xml += "<rank>" + std::to_string(next() % 900) + "</rank>\n";
        if (next() % 2 == 0)
            xml += "<reputation>-" + std::to_string(next() % 90) + "</reputation>\n";
        if (next() % 2 == 0)
            xml += "<money min=\"" + std::to_string(next() % 9000) + "\" max=\"1\" infinitive=\"0\"/>\n";
        if (who != 1)
        {
            static const char* const names[8] = {"med", "ammo", "gun", "suit", "af", "med", "gun", "nothing"};
            xml += "<supplies>\n[spawn] \\n\n";
            const std::uint32_t lines = next() % 12;
            for (std::uint32_t i = 0; i < lines; ++i)
            {
                const std::uint32_t n = next();
                xml += std::string(" ") + names[n % 8] + (n % 8 == 7 ? "" : std::to_string((n >> 3) % 3));
                const std::uint32_t form = (n >> 8) % 6;
                if (form == 1)
                    xml += " = " + std::to_string((n >> 12) % 4);
                else if (form == 2)
                    xml += " = " + std::to_string(1 + (n >> 12) % 3) + ", cond=" + Fixed2((n >> 16) % 101);
                else if (form == 3)
                    xml += " = cond=0.5, x, 2 ; a comment";
                else if (form == 4)
                    xml += "=";
                xml += " \\n\n";
            }
            xml += " helm \\n knife = 1</supplies>\n";
        }
        xml += "</specific_character>\n";
    }
    xml += "</xml>\n";
    const bool general = next() % 6 != 0;
    const auto readConfig = [&](const std::string& path, std::string& out) {
        if (path != (general ? "gameplay/character_desc_general.xml" : "gameplay/character_desc_escape.xml"))
            return false;
        out = xml;
        return true;
    };
    noolith::game::SeedGameRandom(seed);
    std::string out;
    DumpActorOf(ParseMadeUp(text), next, readConfig, out);
    return out;
}

// A world's items through made-up doings: levels entered and left, the level's own items and
// dropped ones, taken, moved, looked for, saved and read back.
std::string DumpWorldSeed(const std::string& seedText)
{
    using namespace noolith::game;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const levels[4] = {"zaton", "jupiter", "", "l01 \"escape\""};
    static const char* const sections[4] = {"medkit", "wpn_pm", "ammo_9x18", "af \\ odd"};
    World world;
    std::string out;
    for (int step = 0; step < 80; ++step)
    {
        const std::uint32_t what = next() % 10;
        const std::uint32_t a = next();
        const std::uint32_t b = next();
        float place[3];
        for (float& v : place)
            v = static_cast<float>(static_cast<int>(next() % 61) - 30) * 0.1f;
        out += "op" + std::to_string(what);
        if (what == 0)
            world.SetLevel(levels[a % 4]);
        else if (what == 1 || what == 2)
        {
            WorldItem item;
            item.section = sections[a % 4];
            std::copy(place, place + 3, item.position);
            item.condition = static_cast<float>(b % 101) * 0.01f;
            item.ammo = static_cast<int>(b % 9) - 1;
            item.ammoType = static_cast<int>((b >> 4) % 3);
            item.portions = static_cast<int>((b >> 8) % 4) - 1;
            if ((a >> 4) % 4 != 0)
                item.spawnKey = world.Level() + ":" + std::to_string((a >> 8) % 6);
            out += " spawned " + std::to_string(world.AddSpawned(item));
        }
        else if (what == 3)
        {
            Item item;
            item.section = sections[a % 4];
            item.condition = static_cast<float>(b % 101) * 0.01f;
            item.ammo = static_cast<int>(b % 30);
            item.ammoType = static_cast<int>((b >> 5) % 3);
            item.portions = static_cast<int>((b >> 8) % 4);
            out += " dropped " + std::to_string(world.AddDropped(item, place));
        }
        else if (what == 4)
            out += " new " + std::to_string(world.AddNew(sections[a % 4], place));
        else if (what == 5)
            out += " take " + std::to_string(world.Take(a % 40));
        else if (what == 6)
        {
            world.Move(a % 40, place);
            const WorldItem* found = world.Find(a % 40);
            out += " moved " + std::to_string(found ? found->id : 0);
        }
        else if (what == 7 || what == 8)
        {
            const float actor[3] = {0.0f, 0.0f, 0.0f}, eye[3] = {0.0f, 1.6f, 0.0f};
            float direction[3] = {place[0], place[1] - 1.6f, place[2]};
            const float length = std::sqrt(direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]);
            if (length > 0.0f)
                for (float& v : direction)
                    v /= length;
            out += " pick " + std::to_string(world.PickupCandidate(actor, eye, direction, nullptr));
            out += " " + std::to_string(world.PickupCandidate(actor, eye, direction, [&](const WorldItem& w) { return (w.id + a) % 2 == 0; }));
        }
        else
        {
            const std::string saved = world.ToJson();
            World copy;
            const bool read = copy.FromJson(saved);
            copy.SetLevel(world.Level());
            out += " saved " + std::to_string(read) + " " + std::to_string(copy.Items().size()) + " " + std::to_string(copy.FromJson("7")) + "\n" + saved;
            if (a % 4 == 0)
            {
                world = copy;
                out += "\n restored";
            }
        }
        out += "\n level ";
        Escape(world.Level(), out);
        for (const WorldItem& w : world.Items())
        {
            out += " [" + std::to_string(w.id) + " ";
            Escape(w.section, out);
            out += " " + Num3(w.position) + " " + Num(w.condition) + " " + std::to_string(w.ammo) + " " + std::to_string(w.ammoType) + " "
                + std::to_string(w.portions) + " ";
            Escape(w.spawnKey, out);
            out += "]";
        }
        out += "\n";
    }
    return out;
}

// --- grenades (Game/Grenade)

// Every grenade of a config as read, its throw wound up and let go, its blast on made-up things
// around it and its fragments.
void DumpGrenadesOf(const noolith::Ini& system, const Next& next, std::string& out)
{
    using namespace noolith::game;
    for (const auto& section : system.Sections())
    {
        GrenadeParams p;
        p.blast = 77.0f; // what a section that is no grenade leaves alone
        const bool loaded = GrenadeParams::Load(system, section->name, p);
        if (!loaded)
        {
            if (p.blast != 77.0f)
                out += "changed\n";
            continue;
        }
        out += "grenade ";
        Escape(section->name, out);
        out += " " + Num(p.forceMin) + " " + Num(p.forceConst) + " " + Num(p.forceMax) + " " + Num(p.forceGrowSpeed) + " " + std::to_string(p.destroyTimeMs)
            + " blast " + Num(p.blast) + " " + Num(p.blastRadius) + " " + Num(p.blastImpulse) + " " + std::to_string(static_cast<int>(p.blastType)) + " "
            + Num(p.upThrowFactor) + " frags " + std::to_string(p.frags) + " " + Num(p.fragsRadius) + " " + Num(p.fragHit) + " " + Num(p.fragImpulse) + " "
            + Num(p.fragmentSpeed) + " " + std::to_string(static_cast<int>(p.fragType)) + " shows ";
        Escape(p.explodeParticles, out);
        out += " ";
        Escape(p.explodeSound, out);
        out += " " + Num3(p.lightColor) + " " + Num(p.lightRange) + " " + Num(p.lightTime) + " " + Num(p.wallmarkSize) + "\n";

        GrenadeThrow hand(p);
        for (int step = 0; step < 16; ++step)
        {
            const std::uint32_t what = next() % 4;
            const std::uint32_t n = next();
            out += " hand" + std::to_string(what);
            if (what == 0)
                out += " start " + std::to_string(hand.Start((n & 1) != 0));
            else if (what == 1 || what == 2)
                hand.Hold(static_cast<float>(n % 100) * 0.01f);
            else
            {
                const float force = hand.Release();
                float direction[3], thrower[3], velocity[3];
                for (float& v : direction)
                    v = static_cast<float>(static_cast<int>(next() % 21) - 10) * 0.1f;
                for (float& v : thrower)
                    v = static_cast<float>(static_cast<int>(next() % 11) - 5);
                GrenadeVelocity(direction, force, (n & 1) != 0 ? thrower : nullptr, velocity);
                out += " thrown " + Num(force) + " " + Num3(velocity);
            }
            out += " " + std::to_string(hand.Active()) + " " + Num(hand.Factor()) + "\n";
        }
        float centre[3];
        for (float& v : centre)
            v = static_cast<float>(static_cast<int>(next() % 201) - 100) * 0.1f;
        for (int k = 0; k < 12; ++k)
        {
            float target[3];
            const float reach = k == 0 ? 0.0f : static_cast<float>(1 + next() % 30) * 0.01f * (p.blastRadius + 1.0f) * 0.05f * static_cast<float>(k);
            for (int i = 0; i < 3; ++i)
                target[i] = centre[i] + static_cast<float>(static_cast<int>(next() % 21) - 10) * 0.1f * reach;
            const float cover = static_cast<float>(static_cast<int>(next() % 16) - 2) * 0.1f;
            const BlastHit hit = k % 3 == 0 ? GrenadeBlast(p, centre, target) : GrenadeBlast(p, centre, target, cover);
            out += " blast " + Num(hit.power) + " " + Num(hit.impulse) + " " + Num3(hit.direction) + " " + std::to_string(static_cast<int>(hit.type)) + " "
                + std::to_string(hit.Any()) + "\n";
        }
        GrenadeParams few = p;
        if (few.frags > 40)
            few.frags = 40;
        const std::vector<Shot> frags = GrenadeFragments(few, centre, 3, 11);
        out += " fragments " + std::to_string(frags.size());
        std::uint32_t sum = 2166136261u;
        for (std::size_t i = 0; i < frags.size(); ++i)
        {
            if (i < 2)
                DumpShot(frags[i], out);
            for (int k = 0; k < 3; ++k)
                sum = MixFloat(sum, frags[i].direction[k]);
        }
        out += " sum " + std::to_string(sum) + "\n";
    }
}

std::string DumpGrenades(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    std::string out;
    DumpGrenadesOf(system, next, out);
    return out;
}

std::string DumpGrenadeSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const std::vector<std::string> lines = {"force_min", "force_const", "force_max", "force_grow_speed", "destroy_time", "blast", "blast_r",
        "blast_impulse", "frags", "frags_r", "frag_hit", "frag_hit_impulse", "fragment_speed", "hit_type_blast", "hit_type_frag", "up_throw_factor",
        "wm_size", "explode_particles", "snd_explode", "light_range", "light_time"};
    // The light's colour as sscanf takes it: numbers and commas, cut short, spaced, or words.
    static const char* const colours[8] = {"1.9,1.4,0.5", "1, 2,3", "0.5", "1 ,2,3", "abc", "", "0.25,0.5,x", " 1e1,-2,.5 rest"};
    const std::uint32_t count = 3 + next() % 6;
    std::string text = MadeUpSections(next, "g", count, lines, 2);
    for (std::uint32_t i = 0; i < count; ++i)
    {
        text += "[t" + std::to_string(i) + "]:g" + std::to_string(i) + "\n";
        if (next() % 5 != 0)
            text += "force_min = " + std::to_string(next() % 20) + "\n";
        if (next() % 5 != 0)
            text += "destroy_time = " + std::to_string(next() % 5000) + "\n";
        if (next() % 2 == 0)
            text += "force_max = " + std::to_string(10 + next() % 40) + "\n";
        if (next() % 2 == 0)
            text += "blast_r = " + std::to_string(1 + next() % 12) + "\n";
        if (next() % 2 == 0)
            text += "frags = " + std::to_string(next() % 30) + "\n";
        if (next() % 2 == 0)
            text += std::string("light_color = ") + colours[next() % 8] + "\n";
    }
    noolith::game::SeedGameRandom(seed);
    std::string out;
    DumpGrenadesOf(ParseMadeUp(text), next, out);
    return out;
}

// --- the player's hands (Game/PlayerHud)

void DumpHudDesc(const noolith::game::HudItemDesc& d, std::string& out)
{
    Escape(d.section, out);
    out += " ";
    Escape(d.visual, out);
    // (An anchor's number that fits no 32 bits is the platform's business: see Ms.)
    out += " " + std::to_string(d.monolithic) + " " + (d.attachPlace < -1000000 ? std::string("huge") : Ms(d.attachPlace));
    for (const noolith::game::HudMeasures& m : d.measures)
        out += " | " + Num3(m.handsPosition) + " " + Num3(m.handsOrientation) + " " + Num3(m.itemPosition) + " " + Num3(m.itemOrientation);
    out += " fire ";
    Escape(d.fireBone, out);
    out += " " + Num3(d.firePoint) + " shell ";
    Escape(d.shellBone, out);
    out += " " + Num3(d.shellPoint);
    for (const auto& [key, name] : d.anims)
    {
        out += " ";
        Escape(key, out);
        out += "=";
        Escape(name, out);
    }
    out += "\n";
}

void DumpHudState(const noolith::game::PlayerHud& hud, std::string& out)
{
    out += " s" + std::to_string(static_cast<int>(hud.GetState())) + " ";
    Escape(hud.Motion(), out);
    out += " " + std::to_string(hud.MotionSerial()) + " " + std::to_string(hud.Ready()) + std::to_string(hud.Visible()) + std::to_string(hud.MotionLoops()) + " ";
    Escape(hud.Current() ? hud.Current()->section : std::string("-"), out);
    out += "\n";
}

// The hands of a config: their model and anchors, every item's hud section described, then the
// hands through made-up doings (items taken in hand and put away, reloads, shots, the clock,
// the walk) on their own and following an actor.
void DumpHudsOf(const noolith::Ini& system, const Next& next, std::string& out)
{
    using namespace noolith::game;
    ItemCatalogue catalogue(&system);
    PlayerHud hud(&system);
    out += "hands ";
    Escape(hud.HandsVisual(), out);
    for (const std::string& anchor : hud.Anchors())
    {
        out += " ";
        Escape(anchor, out);
    }
    out += "\n";
    std::vector<std::string> pool;
    for (const auto& section : system.Sections())
    {
        if (const HudItemDesc* d = hud.DescribeItem(section->name))
        {
            out += "item ";
            Escape(section->name, out);
            out += " ";
            DumpHudDesc(*d, out);
            if (hud.DescribeItem(section->name) != d)
                out += "read twice\n";
        }
        else if (section->name.find("hud") != std::string::npos)
        {
            if (const HudItemDesc* plain = hud.Describe(section->name))
            {
                out += "hud ";
                DumpHudDesc(*plain, out);
            }
        }
        if (catalogue.Get(section->name) && pool.size() < 400)
            pool.push_back(section->name);
    }
    const HudMeasures& none = hud.Measures(true);
    out += "none " + Num3(none.handsPosition) + " " + std::to_string(PlayerHud::MotionVariants("a_b").size()) + " " + PlayerHud::MotionVariants("a_b")[8] + "\n";
    if (pool.empty())
        return;

    DumpHudState(hud, out);
    for (int step = 0; step < 200; ++step)
    {
        const std::uint32_t what = next() % 12;
        const std::uint32_t n = next();
        out += " op" + std::to_string(what);
        if (what == 0 || what == 1)
            hud.SetItem(catalogue.Get(pool[n % pool.size()]));
        else if (what == 2)
            hud.SetItem(nullptr);
        else if (what == 3)
            hud.Reload();
        else if (what == 4)
            hud.Shoot((n & 1) != 0);
        else if (what == 5 || what == 6)
            hud.SetMotionLength(static_cast<float>(n % 30) * 0.1f - 0.2f);
        else if (what == 7)
        {
            const HudMeasures& m = hud.Measures((n & 1) != 0);
            out += " measures " + Num3(m.handsPosition) + " " + Num3(m.itemOrientation);
        }
        else
            hud.Update(static_cast<float>(n % 20) * 0.1f, (n & 32) != 0, (n & 64) != 0);
        DumpHudState(hud, out);
    }

    // Following an actor with what the config's items give it.
    Actor actor;
    actor.NewGame(catalogue, nullptr);
    for (std::size_t i = 0; i < pool.size() && actor.inventory.Count() < 12; ++i)
    {
        const ItemInfo* info = catalogue.Get(pool[(i * 7) % pool.size()]);
        if (!info || info->slot == NO_SLOT || info->kind == ItemKind::Ammo)
            continue;
        actor.inventory.Add(info->section);
        if (!info->ammoClasses.empty())
            actor.inventory.AddAmmo(info->ammoClasses[0], 40);
    }
    PlayerHud hands(&system);
    for (int step = 0; step < 150; ++step)
    {
        const std::uint32_t what = next() % 8;
        const std::uint32_t n = next();
        Weapon::Frame frame;
        out += " follow" + std::to_string(what);
        if (what == 0)
            actor.SelectSlot(static_cast<int>(n % 14));
        else if (what == 1)
            out += " start " + std::to_string(actor.StartReload());
        else if (what == 2)
            frame.shotCount = static_cast<int>(n % 3);
        else if (what == 3)
        {
            frame.swing = true;
            frame.swingSecond = (n & 1) != 0;
        }
        else if (what == 4)
        {
            if (Item* active = actor.ActiveItem())
                active->ammo = static_cast<int>(n % 5);
        }
        hands.Follow(actor, frame);
        if (what >= 5)
        {
            hands.SetMotionLength(static_cast<float>(n % 12) * 0.1f);
            hands.Update(static_cast<float>((n >> 4) % 15) * 0.1f, (n & 256) != 0, (n & 512) != 0);
        }
        const Item* active = actor.ActiveItem();
        out += " slot " + std::to_string(actor.activeSlot) + " " + std::to_string(actor.Reloading()) + " " + std::to_string(active ? active->ammo : -1);
        DumpHudState(hands, out);
    }
}

std::string DumpHuds(const std::string& folder)
{
    const noolith::Ini system = noolith::LoadIniFile(ConfigFolderOf(folder) + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    DumpHudsOf(system, next, out);
    return out;
}

std::string DumpHudSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const std::vector<std::string> lines = {"attach_place_idx", "hands_position", "hands_orientation", "item_position", "item_orientation",
        "hands_position_16x9", "hands_orientation_16x9", "position", "orientation", "fire_bone", "fire_point", "shell_bone", "shell_point"};
    static const char* const anims[10] = {"anm_show", "anm_hide", "anm_idle", "anm_idle_moving", "anm_idle_sprint", "anm_reload", "anm_shots", "anm_attack",
        "anm_attack2", "anm_bore"};
    static const char* const classes[5] = {"WP_AK74", "WP_PM", "WP_KNIFE", "S_FOOD", "G_F1"};
    std::string text;
    if (next() % 5 != 0)
    {
        text += "[actor_hud]\n";
        if (next() % 4 != 0)
            text += std::string("visual = hands\\model") + (next() % 2 == 0 ? ".ogf" : "") + "\n";
        const std::uint32_t anchors = next() % 4;
        for (std::uint32_t i = 0; i < anchors; ++i)
            text += "ancor_" + std::to_string(next() % 5 == 0 ? i + 1 : i) + " = bone" + std::to_string(i) + " ; which\n";
    }
    const std::uint32_t count = 3 + next() % 5;
    text += MadeUpSections(next, "h", count, lines, 2);
    for (std::uint32_t i = 0; i < count; ++i)
    {
        text += "[k" + std::to_string(i) + "_hud]:h" + std::to_string(i) + "\n";
        const std::uint32_t model = next() % 5;
        if (model < 3)
            text += std::string("item_visual = dynamics\\w.") + std::to_string(i) + "\\model" + (model == 0 ? ".ogf" : model == 1 ? "" : ".x\\y") + "\n";
        else if (model == 3)
            text += "visual = whole" + std::to_string(i) + ".ogf\n";
        for (const char* anim : anims)
        {
            const std::uint32_t how = next() % 5;
            if (how == 0)
                text += std::string(anim) + " = m" + std::to_string(i) + "_" + (anim + 4) + ", extra\n";
            else if (how < 3)
                text += std::string(anim) + " = m" + std::to_string(i) + "_" + (anim + 4) + "\n";
        }
        text += "[item" + std::to_string(i) + "]\ninv_grid_x = 1\n";
        text += std::string("class = ") + classes[next() % 5] + "\n";
        text += "slot = " + std::to_string(next() % 4) + "\nrpm = 600\nammo_mag_size = 10\nammo_class = rounds\n";
        const std::uint32_t link = next() % 6;
        if (link < 4)
            text += "hud = k" + std::to_string(next() % count) + "_hud\n";
        else if (link == 4)
            text += "hud = nothing_hud\n";
    }
    text += "[rounds]\nclass = AMMO_S\ninv_grid_x = 2\nbox_size = 30\n[inventory]\nmax_belt = 3\n";
    std::string out;
    DumpHudsOf(ParseMadeUp(text), next, out);
    return out;
}

// --- characters (Game/Characters)

using ReadConfig = std::function<bool(const std::string&, std::string&)>;

// The characters and profiles the config's [profiles] files hold, each as the library has it,
// who a profile's choice falls on, and the communities with their relations.
void DumpCharactersOf(const noolith::Ini& system, const Next& next, const ReadConfig& read, std::string& out)
{
    using namespace noolith::game;
    CharacterLibrary library;
    const bool loaded = library.Load(system, read);
    out += "characters " + std::to_string(loaded) + " " + std::to_string(library.Count()) + "\n";
    // Their ids, from the files themselves (the library is asked by id).
    std::vector<std::string> ids;
    const noolith::ui::XmlReadFileFn xmlRead = [&](const std::string& path, std::string& text) {
        return read(path.rfind("configs/", 0) == 0 ? path.substr(8) : path, text);
    };
    for (const char* line : {"specific_characters_files", "files"})
        if (const std::string* names = system.ReadString("profiles", line))
            for (std::uint32_t i = 0, n = noolith::ItemCount(*names); i < n; ++i)
            {
                noolith::ui::XmlReader xml;
                if (!xml.Load(xmlRead, "gameplay", noolith::GetItem(*names, i), false) || !xml.Root())
                    continue;
                for (const auto& node : xml.Root()->children)
                    if (const std::string* id = node->Attribute("id"))
                        ids.push_back(*id);
            }
    ids.push_back("nobody at all");
    for (const std::string& id : ids)
    {
        if (const SpecificCharacter* c = library.Find(id))
        {
            out += "character ";
            Escape(c->id, out);
            out += " ";
            Escape(c->name, out);
            out += " ";
            Escape(c->icon, out);
            out += " ";
            Escape(c->community, out);
            out += " " + std::to_string(c->rank) + " " + std::to_string(c->reputation) + " ";
            Escape(c->visual, out);
            out += " money " + std::to_string(c->moneyMin) + " " + std::to_string(c->moneyMax) + " " + std::to_string(c->moneyInfinite)
                + std::to_string(c->noRandom) + std::to_string(c->defaultForCommunity) + " bio " + Crc(c->bio) + " supplies " + Crc(c->supplies) + " ";
            Escape(c->startDialog, out);
            out += " ";
            Escape(c->terrainSection, out);
            out += " ";
            Escape(c->soundConfig, out);
            out += " ";
            Escape(c->npcConfig, out);
            out += " classes";
            for (const std::string& name : c->classes)
            {
                out += " ";
                Escape(name, out);
            }
            out += " dialogs";
            for (const std::string& name : c->actorDialogs)
            {
                out += " ";
                Escape(name, out);
            }
            out += "\n";
        }
        if (const CharacterProfile* p = library.Profile(id))
        {
            out += "profile ";
            Escape(p->id, out);
            out += " ";
            Escape(p->specificCharacter, out);
            out += " ";
            Escape(p->characterClass, out);
            out += " " + std::to_string(p->rank) + " " + std::to_string(p->reputation) + "\n";
        }
        const std::uint32_t salt = next();
        out += " pick ";
        Escape(library.Pick(id, nullptr, nullptr), out);
        out += " ";
        Escape(library.Pick(id, [&](const std::string& who) { return (who.size() + salt) % 3 == 0; }, [&](int n) { return static_cast<int>(salt % 7) - 1 + n * 0; }), out);
        out += " ";
        Escape(library.Pick(id, [&](const std::string& who) { return (who.size() + salt) % 2 == 0; }, [&](int n) { return static_cast<int>(salt % static_cast<std::uint32_t>(n)); }), out);
        out += "\n";
    }
    Communities communities;
    out += "communities " + std::to_string(communities.Load(system)) + "\n";
    for (int i = -1; i < 40; ++i)
    {
        const std::string& name = communities.Name(i);
        if (name.empty())
            continue;
        out += " community " + std::to_string(i) + " ";
        Escape(name, out);
        out += " " + std::to_string(communities.Index(name)) + " " + std::to_string(communities.Index(" " + name));
        for (int j = -1; j < 40; ++j)
            if (communities.Relation(i, j) != 0)
                out += " " + std::to_string(j) + ":" + std::to_string(communities.Relation(i, j));
        out += "\n";
    }
    communities.SetRelation(3, 4, 77);
    out += " set " + std::to_string(communities.Relation(3, 4)) + " " + std::to_string(communities.Relation(4, 3)) + "\n";
}

std::string DumpCharacters(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const ReadConfig read = [&configs](const std::string& path, std::string& text) {
        std::string name = path;
        std::replace(name.begin(), name.end(), '\\', '/');
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + name), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    std::string out;
    DumpCharactersOf(system, next, read, out);
    return out;
}

std::string DumpCharacterSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const classes[4] = {"sim_novice", "Sim_Veteran", "trader", ""};
    static const char* const numbers[8] = {"0", "5", "12", "40", "-20", "x", "", " 7 "};
    static const char* const communities[5] = {"stalker", "Bandit", "dolg", "monolith", "army "};
    std::map<std::string, std::string> files;
    // Two files of characters, one of profiles; a name in the lists that is no file.
    for (int f = 0; f < 2; ++f)
    {
        std::string xml = "<xml>\n";
        const std::uint32_t count = next() % 9;
        for (std::uint32_t i = 0; i < count; ++i)
        {
            const std::uint32_t n = next();
            xml += n % 11 == 0 ? "<other" : "<specific_character";
            if (n % 13 != 0)
                xml += " id=\"c" + std::to_string((n >> 4) % 12) + "\"";
            if ((n >> 8) % 5 == 0)
                xml += " no_random=\"1\"";
            if ((n >> 11) % 4 == 0)
                xml += std::string(" team_default=\"") + ((n >> 13) % 4 == 0 ? "2" : "1") + "\"";
            xml += ">";
            const std::uint32_t parts = next();
            const std::uint32_t more = next();
            for (std::uint32_t k = 0; k < parts % 3; ++k)
                xml += std::string("<class>") + classes[(parts >> (4 + 2 * k)) % 4] + "</class>";
            if ((parts >> 10) % 3 != 0)
                xml += std::string("<rank>") + numbers[(parts >> 12) % 8] + "</rank>";
            if ((parts >> 15) % 3 != 0)
                xml += std::string("<reputation>") + numbers[(parts >> 17) % 8] + "</reputation>";
            if ((parts >> 20) % 3 != 0)
                xml += std::string("<community>") + communities[(parts >> 21) % 5] + "</community>";
            if (more % 2 == 0)
                xml += "<name>st_" + std::to_string(more % 50) + "</name>";
            if ((more >> 1) % 3 == 0)
                xml += "<icon>ui_" + std::to_string(more % 9) + "</icon>";
            if ((more >> 3) % 3 == 0)
                xml += "<visual>actors\\v" + std::to_string(more % 9) + "</visual><bio>born &amp; raised</bio>";
            if ((more >> 5) % 3 == 0)
                xml += "<supplies>[spawn] \\n med = 2 \\\\n odd \\n</supplies>";
            if ((more >> 7) % 3 == 0)
                xml += std::string("<money min=\"") + numbers[(more >> 9) % 8] + "\" max=\"" + numbers[(more >> 12) % 8] + "\" infinitive=\""
                    + ((more >> 15) % 2 == 0 ? "0" : "1") + "\"/>";
            if ((more >> 16) % 3 == 0)
                xml += "<start_dialog>hello</start_dialog><actor_dialog>a</actor_dialog><actor_dialog>b</actor_dialog>";
            if ((more >> 18) % 4 == 0)
                xml += "<terrain_sect>t</terrain_sect><snd_config>s</snd_config><npc_config>n</npc_config>";
            xml += n % 11 == 0 ? "</other>\n" : "</specific_character>\n";
        }
        xml += "</xml>";
        files["gameplay/chars" + std::to_string(f) + ".xml"] = xml;
    }
    std::string profiles = "<xml>\n";
    const std::uint32_t count = next() % 8;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const std::uint32_t n = next();
        profiles += "<character";
        if (n % 9 != 0)
            profiles += " id=\"p" + std::to_string((n >> 4) % 6) + "\"";
        profiles += ">";
        if ((n >> 8) % 4 == 0)
            profiles += "<specific_character>c" + std::to_string((n >> 10) % 12) + "</specific_character>";
        if ((n >> 14) % 3 != 0)
            profiles += std::string("<class>") + classes[(n >> 16) % 4] + "</class>";
        if ((n >> 18) % 2 == 0)
            profiles += std::string("<rank>") + numbers[(n >> 19) % 8] + "</rank>";
        if ((n >> 22) % 2 == 0)
            profiles += std::string("<reputation>") + numbers[(n >> 20) % 8] + "</reputation>";
        profiles += "</character>\n";
    }
    files["gameplay/profiles.xml"] = profiles + "</xml>";
    std::string text;
    if (next() % 8 != 0)
    {
        text += "[profiles]\n";
        if (next() % 8 != 0)
            text += next() % 3 == 0 ? "specific_characters_files = chars0\n" : "specific_characters_files = chars0, missing , chars1.xml, chars0\n";
        if (next() % 8 != 0)
            text += "files = profiles\n";
    }
    if (next() % 6 != 0)
    {
        text += "[game_relations]\n";
        const std::uint32_t shape = next() % 5;
        text += shape == 0 ? "communities\n" : shape == 1 ? "communities = stalker, 0, bandit, 1, dolg\n"
              : shape == 2 ? "communities = Stalker , 5, bandit, 2, dolg, x, army, 2\n" : "communities = stalker, 0, bandit, 1, dolg, 2, monolith, 3\n";
        text += "[communities_relations]\n";
        for (const char* name : {"stalker", "bandit", "dolg", "monolith", "army"})
        {
            if (next() % 4 == 0)
                continue;
            text += std::string(name) + " =";
            const std::uint32_t entries = next() % 6;
            for (std::uint32_t k = 0; k < entries; ++k)
                text += std::string(k ? ", " : " ") + std::to_string(static_cast<int>(next() % 4001) - 2000);
            text += "\n";
        }
    }
    const ReadConfig read = [&](const std::string& path, std::string& out) {
        auto it = files.find(path);
        if (it == files.end())
            return false;
        out = it->second;
        return true;
    };
    std::string out;
    DumpCharactersOf(ParseMadeUp(text), next, read, out);
    return out;
}

// --- info portions, dialogs and the talk (Game/Dialog)

std::uint32_t CrcNumber(const std::string& text)
{
    return noolith::Crc32(reinterpret_cast<const std::uint8_t*>(text.data()), text.size());
}

void DumpNames(const char* label, const std::vector<std::string>& names, std::string& out)
{
    if (names.empty())
        return;
    out += std::string(" ") + label;
    for (const std::string& name : names)
    {
        out += " ";
        Escape(name, out);
    }
}

void DumpDialogScript(const noolith::game::DialogScript& s, std::string& out)
{
    DumpNames("pre", s.preconditions, out);
    DumpNames("act", s.actions, out);
    DumpNames("has", s.hasInfo, out);
    DumpNames("hasnt", s.dontHasInfo, out);
    DumpNames("give", s.giveInfo, out);
    DumpNames("take", s.disableInfo, out);
    if (!s.scriptText.empty())
    {
        out += " text ";
        Escape(s.scriptText, out);
    }
}

// The game and its scripts as a dialog sees them, answering by what they are asked (and by the
// made-up numbers), and writing down every call.
struct DumpDialogHost : noolith::game::DialogHost
{
    const Next& next;
    const noolith::game::InfoPortionLibrary& portions;
    std::string log;
    std::set<std::string> known;
    noolith::game::Talk* talk = nullptr;
    std::uint32_t salt = 0;

    DumpDialogHost(const Next& n, const noolith::game::InfoPortionLibrary& p) : next(n), portions(p) {}

    bool HasInfo(const std::string& info) override { return known.count(info) != 0; }
    void TransferInfo(const std::string& info, bool give) override
    {
        log += std::string(give ? " +" : " -");
        Escape(info, log);
        if (give)
            known.insert(info);
        else
            known.erase(info);
    }
    bool Precondition(const std::string& function, std::uint16_t speaker1, std::uint16_t speaker2, const std::string& dialog, const std::string& phrase,
        const std::string& nextPhrase) override
    {
        const bool holds = (CrcNumber(function + phrase + nextPhrase) + salt) % 4 != 0;
        log += " pre(";
        Escape(function, log);
        log += "," + std::to_string(speaker1) + "," + std::to_string(speaker2) + ",";
        Escape(dialog, log);
        log += ",";
        Escape(phrase, log);
        log += ",";
        Escape(nextPhrase, log);
        log += ")=" + std::to_string(holds);
        return holds;
    }
    void Action(const std::string& function, std::uint16_t speaker1, std::uint16_t speaker2, const std::string& dialog, const std::string& phrase) override
    {
        log += " act(";
        Escape(function, log);
        log += "," + std::to_string(speaker1) + "," + std::to_string(speaker2) + ",";
        Escape(dialog, log);
        log += ",";
        Escape(phrase, log);
        log += ")";
        if (!talk)
            return;
        const std::uint32_t what = (CrcNumber(function) + salt) % 12;
        if (what == 0)
        {
            log += " stops";
            talk->Stop();
        }
        else if (what == 1)
        {
            const float rect[4] = {1.0f, 2.0f, 3.0f, 4.0f};
            talk->AddIconedMessage("given", function, "ui_icon", salt % 2 == 0 ? rect : nullptr, salt % 3 == 0 ? "" : "own_template");
        }
        else if (what == 2)
            talk->NeedUpdateQuestions();
    }
    std::string PhraseText(const std::string& function, std::uint16_t speaker, const std::string& dialog, const std::string& phrase) override
    {
        if ((CrcNumber(function) + salt) % 9 == 0)
            return std::string();
        return function + ":" + std::to_string(speaker) + ":" + dialog + ":" + phrase;
    }
    std::string ScriptText(const std::string& function, std::uint16_t speaker1, std::uint16_t speaker2, const std::string&, const std::string& phrase) override
    {
        return function + "/" + std::to_string(speaker1) + "/" + std::to_string(speaker2) + "/" + phrase;
    }
    void InitDialog(const std::string& function, noolith::game::DialogData& dialog) override
    {
        using namespace noolith::game;
        log += " init(";
        Escape(function, log);
        log += ")";
        const std::uint32_t shape = CrcNumber(function);
        if (shape % 7 == 0)
            return; // a function that adds nothing
        dialog.AddPhrase("init_0", "0", "", kNoGoodwill);
        if (Phrase* answer = dialog.AddPhrase("", "1", "0", static_cast<int>(shape % 5) * 10))
        {
            answer->GetPhraseScript()->AddGiveInfo("init_told");
            answer->GetPhraseScript()->SetScriptText(shape % 3 == 0 ? "scripts.text" : nullptr);
        }
        if (Phrase* other = dialog.AddPhrase("init_2", "2", "0", 5))
            other->GetPhraseScript()->AddDontHasInfo("init_told");
        dialog.AddPhrase("again", "1", "2", 99);
        if (Phrase* last = dialog.AddPhrase("init_3", "3", "1", kNoGoodwill))
        {
            last->finalizer = true;
            last->GetPhraseScript()->AddAction("scripts.bye");
            last->GetPhraseScript()->AddPrecondition(shape % 2 == 0 ? "scripts.may" : "");
            last->GetPhraseScript()->AddHasInfo("init_told");
            last->GetPhraseScript()->AddDisableInfo("init_told");
        }
        dialog.AddPhrase("nowhere", "4", "9", 1);
    }
    std::vector<std::string> ActorInfoDialogs() override
    {
        std::vector<std::string> out;
        for (const std::string& info : known)
            if (const noolith::game::InfoPortion* p = portions.Find(info))
                out.insert(out.end(), p->dialogs.begin(), p->dialogs.end());
        return out;
    }
    int Attitude(std::uint16_t from, std::uint16_t to) override { return static_cast<int>((salt + from + to) % 60) - 20; }
    int Random(int n) override { return static_cast<int>(next() % 5) - 1 + n * 0; }
    void Error(const std::string& message) override
    {
        log += " error(";
        Escape(message, log);
        log += ")";
    }
};

// The info portions and dialogs the config's files hold, each as read (its phrases from the
// file or from its init function), then made-up talks: who opens, what the actor may ask, what
// is answered, what the scripts are asked on the way.
void DumpDialogsOf(const noolith::Ini& system, const Next& next, const ReadConfig& read, std::string& out)
{
    using namespace noolith::game;
    InfoPortionLibrary portions;
    const bool loaded = portions.Load(system, read);
    out += "portions " + std::to_string(loaded) + " " + std::to_string(portions.Count()) + "\n";
    std::vector<std::string> infos;
    const noolith::ui::XmlReadFileFn xmlRead = [&](const std::string& path, std::string& text) {
        return read(path.rfind("configs/", 0) == 0 ? path.substr(8) : path, text);
    };
    if (const std::string* names = system.ReadString("info_portions", "files"))
        for (std::uint32_t i = 0, n = noolith::ItemCount(*names); i < n; ++i)
        {
            noolith::ui::XmlReader xml;
            if (!xml.Load(xmlRead, "gameplay", noolith::GetItem(*names, i), false) || !xml.Root())
                continue;
            for (const auto& node : xml.Root()->children)
                if (const std::string* id = node->Attribute("id"))
                    infos.push_back(*id);
        }
    infos.push_back("never written");
    for (const std::string& id : infos)
        if (const InfoPortion* p = portions.Find(id))
        {
            if (p->dialogs.empty() && p->disables.empty() && p->tasks.empty() && p->articles.empty() && p->articlesDisable.empty() && p->actions.empty())
                continue;
            out += "portion ";
            Escape(p->id, out);
            DumpNames("dialogs", p->dialogs, out);
            DumpNames("disables", p->disables, out);
            DumpNames("tasks", p->tasks, out);
            DumpNames("articles", p->articles, out);
            DumpNames("articles_off", p->articlesDisable, out);
            DumpNames("actions", p->actions, out);
            out += "\n";
        }

    DumpDialogHost host(next, portions);
    DialogLibrary library;
    const bool dialogsLoaded = library.Load(system, read);
    const std::vector<std::string> ids = library.Ids();
    out += "dialogs " + std::to_string(dialogsLoaded) + " " + std::to_string(library.Count()) + " " + std::to_string(ids.size()) + " "
        + std::to_string(library.Has("hello_dialog")) + std::to_string(library.Has("no such dialog")) + "\n";
    for (const std::string& id : ids)
    {
        const std::shared_ptr<DialogData> data = library.Get(id, host);
        out += "dialog ";
        Escape(id, out);
        if (!data)
        {
            out += " none\n";
            continue;
        }
        out += " ";
        Escape(data->caption, out);
        out += " " + std::to_string(data->priority) + " phrases " + std::to_string(data->PhraseCount());
        DumpDialogScript(data->script, out);
        out += " |" + host.log + "\n";
        host.log.clear();
        for (std::size_t i = 0; i < data->PhraseCount(); ++i)
        {
            const Phrase& p = data->PhraseAt(i);
            out += " phrase ";
            Escape(p.id, out);
            out += " ";
            Escape(p.text, out);
            out += " ";
            Escape(p.scriptTextId, out);
            out += " " + std::to_string(p.goodwill) + " " + std::to_string(p.finalizer) + std::to_string(p.IsDummy());
            DumpDialogScript(p.script, out);
            DumpNames("next", p.next, out);
            out += "\n";
        }
        if (library.Get(id, host) != data)
            out += " built twice\n";
    }
    out += "missing " + std::to_string(library.Get("no such dialog", host) != nullptr) + "\n";
    if (ids.empty())
        return;

    const std::size_t talks = std::min<std::size_t>(ids.size(), 80);
    for (std::size_t t = 0; t < talks; ++t)
    {
        host.salt = next();
        host.known.clear();
        const std::uint32_t knows = next() % 6;
        for (std::uint32_t k = 0; k < knows; ++k)
            host.known.insert(infos[next() % infos.size()]);
        const std::uint32_t starts = next();
        const std::string start = starts % 4 == 0 ? std::string() : starts % 4 == 1 ? std::string("no such dialog") : ids[(starts >> 2) % ids.size()];
        std::vector<std::string> own;
        const std::uint32_t owns = next() % 5;
        for (std::uint32_t k = 0; k < owns; ++k)
            own.push_back(ids[next() % ids.size()]);
        own.push_back(ids[t % ids.size()]);
        if (starts % 16 == 5)
            library.Reset();
        Talk talk(library, host);
        host.talk = &talk;
        const std::uint16_t actor = 0, partner = static_cast<std::uint16_t>(100 + t);
        talk.Start(actor, partner, start, own);
        out += "talk " + std::to_string(t) + " ";
        Escape(start, out);
        out += " |" + host.log + "\n";
        host.log.clear();
        std::size_t said = 0;
        for (int step = 0; step < 14; ++step)
        {
            const PhraseDialog* current = talk.Current();
            out += " state " + std::to_string(talk.Active()) + std::to_string(talk.TopicMode()) + " ";
            Escape(current ? current->Id() : std::string("-"), out);
            if (current)
            {
                out += " " + std::to_string(current->FirstSpeaker()) + " " + std::to_string(current->SecondSpeaker()) + " "
                    + std::to_string(current->CurrentSpeaker()) + " " + std::to_string(current->IsFinished()) + std::to_string(current->IsInited()) + " ";
                Escape(current->LastPhrase(), out);
            }
            out += "\n";
            for (; said < talk.Answers().size(); ++said)
            {
                const Talk::Answer& a = talk.Answers()[said];
                out += "  said " + std::to_string(a.speaker) + " " + std::to_string(a.actor) + std::to_string(a.iconed) + " ";
                Escape(a.text, out);
                if (a.iconed)
                {
                    out += " ";
                    Escape(a.caption, out);
                    out += " ";
                    Escape(a.texture, out);
                    out += " ";
                    Escape(a.templateName, out);
                    out += " " + Num(a.textureRect[0]) + " " + Num(a.textureRect[3]);
                }
                out += "\n";
            }
            for (const Talk::Question& q : talk.Questions())
            {
                out += "  ask ";
                Escape(q.id, out);
                out += " ";
                Escape(q.text, out);
                out += " " + std::to_string(q.number) + " " + std::to_string(q.finalizer) + "\n";
            }
            if (!talk.Active() || talk.Questions().empty())
                break;
            const std::uint32_t pick = next();
            const std::string question = pick % 11 == 0 ? std::string("not offered") : talk.Questions()[(pick >> 4) % talk.Questions().size()].id;
            if (pick % 13 == 0)
                talk.NeedUpdateQuestions();
            const bool asked = talk.Ask(question);
            out += " asked ";
            Escape(question, out);
            out += " " + std::to_string(asked) + " |" + host.log + "\n";
            host.log.clear();
            if (pick % 7 == 0 && talk.Active())
            {
                const float rect[4] = {0.5f, 0.0f, 0.0f, 9.0f};
                talk.AddIconedMessage("", "money", "ui_money", rect, "");
            }
            talk.Update();
            out += " updated |" + host.log + "\n";
            host.log.clear();
        }
        host.talk = nullptr;
    }
}

std::string DumpDialogs(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const ReadConfig read = [&configs](const std::string& path, std::string& text) {
        std::string name = path;
        std::replace(name.begin(), name.end(), '\\', '/');
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + name), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    std::string out;
    DumpDialogsOf(system, next, read, out);
    return out;
}

// --- the talk window (Ui/UiTalk)

// (The window dumps' helpers, further down.)
void DumpTreeOf(noolith::ui::Window* w, int depth, std::string& text);
std::uint32_t HashQuads(const noolith::ui::DrawList& draw);
noolith::ui::FileSystem DumpGameFiles(const std::string& folder);
std::string DumpControlTextures();
noolith::ui::FileSystem DumpWindowFiles(const std::map<std::string, std::string>& more);

void DumpCollectNamed(noolith::ui::Window* w, const std::string& name, std::vector<noolith::ui::Window*>& found)
{
    if (w->WindowName() == name)
        found.push_back(w);
    for (noolith::ui::Window* child : w->GetChildWndList())
        DumpCollectNamed(child, name, found);
}

// The talk window made from the context's talk.xml, over talks of the game's dialogs: phrases
// clicked and picked by number, the exit and trade buttons, Escape, messages with icons.
void DumpTalkWndOf(noolith::ui::Context& ctx, const noolith::Ini& system, const Next& next, const ReadConfig& read, std::string& out)
{
    using namespace noolith::game;
    using noolith::ui::TalkWnd;
    InfoPortionLibrary portions;
    portions.Load(system, read);
    static const char* const infos[7] = {"i0", "i1", "i2", "i3", "init_told", "i5", "never written"};
    DumpDialogHost host(next, portions);
    DialogLibrary library;
    const bool loaded = library.Load(system, read);
    const std::vector<std::string> ids = library.Ids();
    TalkWnd* wnd = new TalkWnd();
    const bool ok = wnd->Init();
    std::string tree;
    DumpTreeOf(wnd, 0, tree);
    out += "init " + std::to_string(ok) + " dialogs " + std::to_string(loaded) + " " + std::to_string(ids.size()) + "\n" + tree;
    bool stopped = false;
    wnd->onStop = [&] {
        out += "  stop\n";
        stopped = true;
    };
    wnd->onTrade = [&] { out += "  trade\n"; };
    wnd->onPhrase = [&](const std::string& id, bool actor) {
        out += "  phrase ";
        Escape(id, out);
        out += " " + std::to_string(actor) + "\n";
    };
    const auto report = [&] {
        ctx.timeMs += 100;
        wnd->Update();
        ctx.draw.Clear();
        wnd->Draw();
        tree.clear();
        DumpTreeOf(wnd, 0, tree);
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + " questions " + std::to_string(wnd->QuestionCount()) + " answers " +
               std::to_string(wnd->AnswerCount()) + " |" + host.log + "\n";
        host.log.clear();
    };
    const std::size_t talks = std::min<std::size_t>(ids.size(), 30);
    for (std::size_t t = 0; t < talks; ++t)
    {
        host.salt = next();
        host.known.clear();
        const std::uint32_t knows = next() % 6;
        for (std::uint32_t k = 0; k < knows; ++k)
            host.known.insert(infos[next() % 7]);
        const std::uint32_t starts = next();
        const std::string start = starts % 4 == 0 ? std::string() : starts % 4 == 1 ? std::string("no such dialog") : ids[(starts >> 2) % ids.size()];
        std::vector<std::string> own;
        const std::uint32_t owns = next() % 5;
        for (std::uint32_t k = 0; k < owns; ++k)
            own.push_back(ids[next() % ids.size()]);
        own.push_back(ids[t % ids.size()]);
        Talk talk(library, host);
        host.talk = &talk;
        talk.Start(0, static_cast<std::uint16_t>(100 + t), start, own);
        out += "talk " + std::to_string(t) + " ";
        Escape(start, out);
        out += " |" + host.log + "\n";
        host.log.clear();
        stopped = false;
        wnd->SetTalk(&talk, "Me", "Them", (starts >> 8) % 4 == 0, (starts >> 10) % 2 == 0);
        report();
        for (int step = 0; step < 10 && !stopped; ++step)
        {
            const std::uint32_t pick = next();
            const std::uint32_t what = pick % 8;
            out += " step " + std::to_string(step) + " " + std::to_string(what) + "\n";
            if (what < 3)
            {
                // A phrase clicked.
                std::vector<noolith::ui::Window*> buttons;
                DumpCollectNamed(wnd, "question_item:content_text", buttons);
                if (!buttons.empty())
                    wnd->SendMessage(buttons[(pick >> 4) % buttons.size()], noolith::ui::BUTTON_CLICKED);
            }
            else if (what == 3)
                out += "  key " + std::to_string(wnd->OnKeyboardAction(2 + static_cast<int>((pick >> 4) % 10), noolith::ui::WINDOW_KEY_PRESSED)) + "\n";
            else if (what == 4)
            {
                if ((pick >> 4) % 3 == 0)
                    out += "  escape " + std::to_string(wnd->OnKeyboardAction(1, (pick >> 6) % 2 != 0 ? noolith::ui::WINDOW_KEY_PRESSED : noolith::ui::WINDOW_KEY_RELEASED)) + "\n";
            }
            else if (what == 5)
            {
                if (noolith::ui::Window* button = wnd->FindChild((pick >> 4) % 2 == 0 ? "button" : "button_exit"))
                    wnd->SendMessage(button, noolith::ui::BUTTON_CLICKED);
            }
            else if (what == 6)
            {
                if (talk.Active())
                {
                    const float rect[4] = {0.5f, 0.0f, 0.0f, (pick >> 8) % 2 == 0 ? 9.0f : 0.0f};
                    talk.AddIconedMessage((pick >> 4) % 2 == 0 ? "" : "st_ok", "money", (pick >> 7) % 2 == 0 ? "ui_money" : "",
                        rect, (pick >> 5) % 3 == 0 ? "iconed_answer_item" : (pick >> 5) % 3 == 1 ? "" : "no_such_template");
                }
            }
            else
                talk.NeedUpdateQuestions();
            report();
        }
        wnd->SetTalk(nullptr, "", "", false, false);
        host.talk = nullptr;
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete wnd;
}

std::string DumpTalkWnds(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const ReadConfig read = [&configs](const std::string& path, std::string& text) {
        std::string name = path;
        std::replace(name.begin(), name.end(), '\\', '/');
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + name), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpTalkWndOf(ctx, system, next, read, out);
    return out;
}

// The talk window over a made-up game's dialogs (DumpDialogSeedWith's) and a made-up talk.xml.
std::string DumpTalkWndMadeUp(const noolith::Ini& system, const Next& next, const ReadConfig& read)
{
    std::map<std::string, std::string> more;
    const std::uint32_t tb = next();
    const std::uint32_t tw = next();
    std::string layout = "<w>";
    if ((tb >> 0) % 4 != 0)
        layout += "<main x=\"100\" y=\"50\" width=\"800\" height=\"650\"/>";
    if ((tb >> 2) % 4 != 0)
        layout += "<top_background x=\"0\" y=\"0\" width=\"800\" height=\"400\"><texture>box</texture></top_background>";
    if ((tb >> 4) % 4 != 0)
        layout += "<frame_top x=\"10\" y=\"10\" width=\"780\" height=\"380\"/>";
    if ((tb >> 6) % 4 != 0)
        layout += "<frame_bottom x=\"10\" y=\"400\" width=\"780\" height=\"200\"/>";
    if ((tb >> 8) % 4 != 0)
        layout += "<frame_line_window x=\"12\" y=\"12\" width=\"776\" height=\"376\" vertical=\"1\"><texture>ln</texture></frame_line_window><frame_line_window x=\"12\" y=\"402\" width=\"776\" height=\"196\" vertical=\"1\"><texture>ln</texture></frame_line_window>";
    if ((tb >> 10) % 4 != 0)
        layout += "<answers_list x=\"5\" y=\"5\" width=\"760\" height=\"360\" always_show_scroll=\"1\" vert_interval=\"2\"/>";
    if ((tb >> 12) % 4 != 0)
        layout += "<questions_list x=\"5\" y=\"5\" width=\"760\" height=\"180\" always_show_scroll=\"0\"/>";
    if ((tb >> 14) % 4 != 0)
        layout += "<button x=\"600\" y=\"610\" width=\"80\" height=\"20\"><texture>btn</texture><text>st_ok</text></button>";
    if ((tb >> 16) % 4 != 0)
        layout += "<button_exit x=\"700\" y=\"610\" width=\"80\" height=\"20\"><texture>btn</texture></button_exit>";
    if ((tb >> 18) % 4 != 0)
        layout += "<actor_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\" min_height=\"18\" bottom_footer=\"4\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"><text font=\"letterica16\" color=\"green\"/></name_caption><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></actor_answer_item>";
    if ((tb >> 20) % 4 != 0)
        layout += "<other_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><content_text x=\"110\" y=\"2\" width=\"400\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></other_answer_item>";
    if ((tb >> 22) % 4 != 0)
        layout += "<iconed_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"40\" min_height=\"40\"><msg_icon x=\"0\" y=\"0\" width=\"40\" height=\"40\"/><name_caption x=\"50\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"50\" y=\"0\" width=\"300\" height=\"16\" complex_mode=\"1\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></iconed_answer_item>";
    if (tw % 6 != 0)
        layout += "<question_item x=\"0\" y=\"0\" width=\"700\" height=\"20\" min_height=\"16\"><num_text x=\"0\" y=\"0\" width=\"20\" height=\"16\"><text font=\"letterica16\"/></num_text><content_text x=\"25\" y=\"0\" width=\"" + std::to_string(60 + (tw >> 3) % 400) + "\" height=\"16\"><text font=\"letterica16\" complex_mode=\"1\"/></content_text></question_item>";
    layout += "</w>";
    if (next() % 13 != 0)
        more["configs/ui/talk.xml"] = layout;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(layout) + "\n";
    DumpTalkWndOf(ctx, system, next, read, out);
    return out;
}

std::string DumpDialogSeedWith(const std::string& seedText, bool talkWindow)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const infoNames[6] = {"i0", "i1", "i2", "i3", "init_told", "i5"};
    static const char* const functions[5] = {"scripts.a", "scripts.b", "dialogs.c", "", "x.y.z"};
    std::map<std::string, std::string> files;
    std::string infos = "<xml>\n";
    const std::uint32_t portionCount = next() % 8;
    for (std::uint32_t i = 0; i < portionCount; ++i)
    {
        const std::uint32_t n = next();
        infos += n % 9 == 0 ? "<info_portion>" : std::string("<info_portion id=\"") + infoNames[(n >> 4) % 6] + "\">";
        for (std::uint32_t k = 0; k < (n >> 8) % 3; ++k)
            infos += "<dialog>d" + std::to_string((n >> (10 + 3 * k)) % 7) + "</dialog>";
        if ((n >> 17) % 3 == 0)
            infos += "<disable>i1</disable><task>t</task><article>a</article><article_disable>b</article_disable><action>scripts.got</action>";
        infos += "</info_portion>\n";
    }
    files["gameplay/infos.xml"] = infos + "</xml>";
    std::string talks = "<xml>\n";
    const std::uint32_t dialogCount = 1 + next() % 8;
    for (std::uint32_t i = 0; i < dialogCount; ++i)
    {
        const std::uint32_t n = next();
        const std::string id = n % 6 == 0 ? std::string("hello_dialog") : "d" + std::to_string((n >> 3) % 7);
        talks += n % 17 == 1 ? "<dialog" : "<dialog id=\"" + id + "\"";
        if ((n >> 6) % 3 == 0)
            talks += " priority=\"" + std::to_string(static_cast<int>((n >> 8) % 9) - 3) + "\"";
        talks += ">";
        if ((n >> 12) % 4 == 0)
            talks += "<caption>cap_" + std::to_string(i) + "</caption>";
        if ((n >> 14) % 4 == 0)
            talks += std::string("<has_info>") + infoNames[(n >> 16) % 6] + "</has_info>";
        if ((n >> 19) % 5 == 0)
            talks += std::string("<precondition>") + functions[(n >> 21) % 5] + "</precondition>";
        const std::uint32_t shape = next() % 10;
        if (shape == 0)
            talks += "<init_func>scripts.init" + std::to_string(next() % 9) + "</init_func>";
        else if (shape > 1)
        {
            talks += "<phrase_list>";
            const std::uint32_t phrases = 1 + next() % 7;
            for (std::uint32_t p = 0; p < phrases; ++p)
            {
                const std::uint32_t a = next();
                const std::uint32_t b = next();
                const std::uint32_t pid = p == 0 && a % 12 != 0 ? 0 : a % 8;
                talks += a % 19 == 3 ? "<phrase>" : "<phrase id=\"" + std::to_string(pid) + "\">";
                if ((a >> 5) % 4 != 0)
                    talks += "<text>t_" + std::to_string(i) + "_" + std::to_string(p) + "</text>";
                if ((a >> 7) % 6 == 0)
                    talks += std::string("<script_text>") + functions[(a >> 9) % 5] + "</script_text>";
                if ((a >> 12) % 3 == 0)
                    talks += "<goodwill>" + std::to_string(static_cast<int>((a >> 14) % 9) * 10 - 30) + "</goodwill>";
                if ((a >> 18) % 5 == 0)
                    talks += "<is_final>1</is_final>";
                for (std::uint32_t k = 0; k < b % 4; ++k)
                    talks += std::string("<next>") + (k == 2 ? " " : "") + std::to_string((b >> (2 + 3 * k)) % 8) + "</next>";
                if ((b >> 12) % 4 == 0)
                    talks += std::string("<has_info>") + infoNames[(b >> 14) % 6] + "</has_info>";
                if ((b >> 17) % 5 == 0)
                    talks += std::string("<dont_has_info>") + infoNames[(b >> 19) % 6] + "</dont_has_info>";
                if ((b >> 22) % 2 == 0)
                    talks += std::string("<give_info>") + infoNames[(a >> 20) % 6] + "</give_info>";
                if ((a >> 23) % 2 == 0)
                    talks += std::string("<disable_info>") + infoNames[(b >> 9) % 6] + "</disable_info>";
                const std::uint32_t c = next();
                if (c % 3 == 0)
                    talks += std::string("<precondition>") + functions[(c >> 2) % 5] + "</precondition>";
                if ((c >> 5) % 3 == 0)
                    talks += std::string("<action>") + functions[(c >> 7) % 5] + std::to_string((c >> 10) % 12) + "</action>";
                talks += "</phrase>";
            }
            talks += "</phrase_list>";
        }
        talks += "</dialog>\n";
    }
    files["gameplay/talks.xml"] = talks + "</xml>";
    std::string text;
    if (next() % 10 != 0)
        text += "[dialogs]\nfiles = talks, missing\n";
    if (next() % 6 != 0)
        text += "[info_portions]\nfiles = infos\n";
    const ReadConfig read = [&](const std::string& path, std::string& out) {
        auto it = files.find(path);
        if (it == files.end())
            return false;
        out = it->second;
        return true;
    };
    if (talkWindow)
        return DumpTalkWndMadeUp(ParseMadeUp(text), next, read);
    std::string out;
    DumpDialogsOf(ParseMadeUp(text), next, read, out);
    return out;
}

std::string DumpDialogSeed(const std::string& seedText) { return DumpDialogSeedWith(seedText, false); }

// --- tasks (Game/Tasks)

struct DumpTaskHost : noolith::game::TaskHost
{
    std::uint64_t time = 1000;
    std::set<std::string> known, holding;
    std::string* out = nullptr;
    std::uint64_t GameTime() override { return time; }
    bool HasInfo(const std::string& info) override
    {
        const bool has = known.count(info) != 0;
        *out += "  has ";
        Escape(info, *out);
        *out += has ? " 1\n" : " 0\n";
        return has;
    }
    void GiveInfo(const std::string& info) override
    {
        known.insert(info);
        *out += "  give ";
        Escape(info, *out);
        *out += "\n";
    }
    bool Check(const std::string& function, const std::string& taskId) override
    {
        const bool holds = holding.count(function) != 0;
        *out += "  check ";
        Escape(function, *out);
        *out += " ";
        Escape(taskId, *out);
        *out += holds ? " 1\n" : " 0\n";
        return holds;
    }
    void Call(const std::string& function, const std::string& taskId) override
    {
        *out += "  call ";
        Escape(function, *out);
        *out += " ";
        Escape(taskId, *out);
        *out += "\n";
    }
    void AddMapLocation(const std::string& type, std::uint16_t objectId, const std::string& hint, const std::string& taskId) override
    {
        *out += "  location ";
        Escape(type, *out);
        *out += " " + std::to_string(objectId) + " ";
        Escape(hint, *out);
        *out += " ";
        Escape(taskId, *out);
        *out += "\n";
    }
    void RemoveMapLocation(const std::string& type, std::uint16_t objectId) override
    {
        *out += "  location off ";
        Escape(type, *out);
        *out += " " + std::to_string(objectId) + "\n";
    }
    void StateChanged(noolith::game::GameTask& task, noolith::game::TaskObjective* objective, noolith::game::TaskState state) override
    {
        *out += "  state ";
        Escape(task.id, *out);
        *out += " " + (objective ? std::to_string(objective->idx) + "/" + std::to_string(static_cast<std::uint32_t>(objective->state)) : std::string("-")) + " " +
                std::to_string(static_cast<std::uint32_t>(state)) + " objectives " + std::to_string(task.ObjectiveCount()) + "\n";
    }
    std::uint16_t StoryObject(const std::string& storyName) override
    {
        std::uint32_t sum = 0;
        for (const char c : storyName)
            sum = sum * 31u + static_cast<unsigned char>(c);
        return sum % 7u == 0 ? noolith::game::kNoTaskObject : static_cast<std::uint16_t>(sum % 500u);
    }
    void Error(const std::string& message) override
    {
        *out += "  error ";
        Escape(message, *out);
        *out += "\n";
    }
};

void DumpTaskList(const char* name, const std::vector<std::string>& list, std::string& out)
{
    if (list.empty())
        return;
    out += std::string("    ") + name;
    for (const std::string& s : list)
    {
        out += " [";
        Escape(s, out);
        out += "]";
    }
    out += "\n";
}

void DumpTaskObjective(const noolith::game::TaskObjective& o, std::string& out)
{
    out += "   objective " + std::to_string(o.idx) + " state " + std::to_string(static_cast<std::uint32_t>(o.state)) + " type " +
           std::to_string(static_cast<std::uint32_t>(o.type)) + " title [";
    Escape(o.title, out);
    out += "] text [";
    Escape(o.description, out);
    out += "] article [";
    Escape(o.articleId, out);
    out += "] key [";
    Escape(o.articleKey, out);
    out += "] icon [";
    Escape(o.iconTexture, out);
    out += "] " + Num(o.iconRect[0]) + " " + Num(o.iconRect[1]) + " " + Num(o.iconRect[2]) + " " + Num(o.iconRect[3]) + " hint [";
    Escape(o.mapHint, out);
    out += "] location [";
    Escape(o.mapLocation, out);
    out += "] on " + std::to_string(o.mapObjectId) + " shown " + std::to_string(o.defLocationEnabled) + " " + std::to_string(o.onMap) + " times " +
           std::to_string(o.receiveTime) + " " + std::to_string(o.finishTime) + " " + std::to_string(o.timeToComplete) + " " + std::to_string(o.timerFinish) + "\n";
    DumpTaskList("complete", o.completeInfos, out);
    DumpTaskList("fail", o.failInfos, out);
    DumpTaskList("on complete", o.infosOnComplete, out);
    DumpTaskList("on fail", o.infosOnFail, out);
    DumpTaskList("complete if", o.completeFunctions, out);
    DumpTaskList("fail if", o.failFunctions, out);
    DumpTaskList("call on complete", o.functionsOnComplete, out);
    DumpTaskList("call on fail", o.functionsOnFail, out);
}

void DumpTask(const noolith::game::GameTask& task, std::string& out)
{
    out += "  task [";
    Escape(task.id, out);
    out += "] prio " + std::to_string(task.priority) + " read " + std::to_string(task.read) + " active " + std::to_string(task.ActiveObjective()) + " linked " +
           std::to_string(task.LinkedObjective().idx) + " in progress " + std::to_string(task.HasObjectiveInProgress()) + "\n";
    for (std::uint16_t i = 0; i < task.ObjectiveCount(); ++i)
        DumpTaskObjective(task.Objective(i), out);
}

void TaskNames(const noolith::game::TaskObjective& o, std::set<std::string>& infos, std::set<std::string>& functions)
{
    infos.insert(o.completeInfos.begin(), o.completeInfos.end());
    infos.insert(o.failInfos.begin(), o.failInfos.end());
    functions.insert(o.completeFunctions.begin(), o.completeFunctions.end());
    functions.insert(o.failFunctions.begin(), o.failFunctions.end());
}

void DumpTasksOf(const Next& next, const ReadConfig& read, std::string& out)
{
    using namespace noolith::game;
    DumpTaskHost host;
    host.out = &out;
    TaskManager manager(host);
    const bool loaded = manager.LoadDefinitions(read);
    const std::vector<std::string> ids = manager.DefinitionIds();
    out += "definitions " + std::to_string(loaded) + " " + std::to_string(ids.size()) + "\n";
    std::set<std::string> infoSet = {"i0", "i1", "i2"}, functionSet = {"scripts.a", "scripts.b"};
    for (const std::string& id : ids)
    {
        GameTask task;
        const bool ok = manager.LoadTask(task, id);
        out += " definition " + std::to_string(ok) + " " + std::to_string(manager.HasDefinition(id)) + "\n";
        DumpTask(task, out);
        for (std::uint16_t i = 0; i < task.ObjectiveCount(); ++i)
            TaskNames(task.Objective(i), infoSet, functionSet);
    }
    {
        GameTask task;
        task.SetTitle("kept");
        const bool ok = manager.LoadTask(task, "no_such_task");
        out += " definition " + std::to_string(ok) + " " + std::to_string(manager.HasDefinition("no_such_task")) + "\n";
        DumpTask(task, out);
    }
    const std::vector<std::string> infoPool(infoSet.begin(), infoSet.end()), functionPool(functionSet.begin(), functionSet.end());

    const std::uint32_t slots = next();
    manager.AllowMultipleTasks(slots % 2 == 0);
    out += "slots " + std::to_string(slots % 2 == 0 ? 2 : 1) + "\n";
    // The tasks the scripts build.
    std::vector<std::shared_ptr<GameTask>> built;
    const std::uint32_t builtCount = next() % 5;
    for (std::uint32_t i = 0; i < builtCount; ++i)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        auto task = std::make_shared<GameTask>();
        task->SetId(("built" + std::to_string(n % 3)).c_str());
        task->SetPriority(static_cast<int>((n >> 2) % 7) - 1);
        if ((n >> 5) % 3 != 0)
            task->SetType(static_cast<int>((n >> 7) % 5));
        task->SetTitle(("title" + std::to_string(i)).c_str());
        if ((n >> 10) % 2 == 0)
            task->AddCompleteInfo(infoPool[(n >> 11) % infoPool.size()].c_str());
        if ((n >> 14) % 3 == 0)
            task->AddFailInfo(infoPool[(n >> 16) % infoPool.size()].c_str());
        if ((n >> 19) % 3 == 0)
            task->AddCompleteFunc(functionPool[(n >> 21) % functionPool.size()].c_str());
        if (m % 3 == 0)
            task->AddFailFunc(functionPool[(m >> 2) % functionPool.size()].c_str());
        if ((m >> 5) % 2 == 0)
            task->AddOnCompleteInfo("i1");
        if ((m >> 6) % 2 == 0)
            task->AddOnFailInfo("i2");
        if ((m >> 7) % 2 == 0)
            task->AddOnCompleteFunc((m >> 8) % 4 == 0 ? "" : "scripts.done");
        if ((m >> 10) % 2 == 0)
            task->AddOnFailFunc("scripts.failed");
        if ((m >> 11) % 2 == 0)
            task->SetMapLocation("built_location");
        if ((m >> 12) % 3 != 0)
            task->SetMapObjectId(static_cast<int>((m >> 14) % 4 == 0 ? 0xFFFFu : (m >> 16) % 90));
        task->SetMapHint("built_hint");
        const std::uint32_t objectives = (m >> 23) % 4;
        for (std::uint32_t k = 0; k < objectives; ++k)
        {
            const std::uint32_t q = next();
            TaskObjective objective(task.get(), static_cast<int>(q % 5 == 0 ? q % 7 : k + 1));
            objective.SetDescription(("part" + std::to_string(k)).c_str());
            if ((q >> 3) % 2 == 0)
                objective.AddCompleteInfo(infoPool[(q >> 4) % infoPool.size()].c_str());
            if ((q >> 8) % 4 == 0)
                objective.AddFailFunc(functionPool[(q >> 10) % functionPool.size()].c_str());
            if ((q >> 13) % 2 == 0)
            {
                objective.SetMapLocation("part_location");
                objective.SetMapObjectId(static_cast<int>((q >> 14) % 50));
                objective.defLocationEnabled = (q >> 20) % 3 != 0;
            }
            if ((q >> 22) % 2 == 0)
                objective.AddOnCompleteInfo("i0");
            task->AddObjective(objective);
        }
        built.push_back(task);
    }

    const auto status = [&] {
        out += " pda " + std::to_string(manager.TakePdaChanged()) + " active";
        for (std::uint32_t t = 0; t < 4; ++t)
        {
            const GameTask* active = manager.ActiveTask(static_cast<TaskType>(t));
            out += " [";
            if (active)
                Escape(active->id, out);
            out += active ? "]" : "-]";
        }
        out += " tasks";
        for (const std::shared_ptr<GameTask>& task : manager.Tasks())
        {
            out += " ";
            Escape(task->id, out);
            out += ":" + std::to_string(static_cast<std::uint32_t>(task->state)) + ":" + std::to_string(task->ActiveObjective()) + ":" + std::to_string(task->read) + ":";
            for (std::uint16_t i = 1; i < task->ObjectiveCount(); ++i)
                out += std::to_string(static_cast<std::uint32_t>(task->Objective(i).state) % 10u);
        }
        out += "\n";
    };

    const std::uint32_t steps = 30 + static_cast<std::uint32_t>(ids.size()) * 3;
    for (std::uint32_t step = 0; step < steps; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 12;
        out += "step " + std::to_string(step) + " " + std::to_string(what) + "\n";
        if (what < 3 && !ids.empty())
        {
            const std::string& id = ids[(n >> 4) % ids.size()];
            GameTask* given = manager.Give(id, (m % 3 == 0) ? (m >> 2) % 40 : 0, (m >> 8) % 5 != 0, (m >> 11) % 20);
            out += " give ";
            Escape(id, out);
            out += given ? " given\n" : " not\n";
        }
        else if (what == 3 && !built.empty())
        {
            const std::shared_ptr<GameTask>& task = built[(n >> 4) % built.size()];
            GameTask* given = manager.Give(task, (m % 2 == 0) ? (m >> 2) % 40 : 0, (m >> 11) % 20);
            out += " give built ";
            Escape(task->id, out);
            out += given ? " given\n" : " not\n";
        }
        else if (what == 5)
        {
            const std::uint32_t pick = (n >> 4) % (static_cast<std::uint32_t>(ids.size()) + 4);
            const std::string id = pick < ids.size() ? ids[pick] : pick == ids.size() ? std::string("nope") : "built" + std::to_string(pick % 3);
            manager.SetState(id, static_cast<TaskState>(m % 3), static_cast<std::uint16_t>((m >> 2) % 3 == 0 ? (m >> 4) % 5 : 0));
        }
        else if (what == 6 && !manager.Tasks().empty())
        {
            const std::shared_ptr<GameTask> task = manager.Tasks()[(n >> 4) % manager.Tasks().size()];
            if (m % 2 == 0)
                manager.SetActiveTask(task.get());
            else
                manager.SetActiveTask(task.get(), static_cast<std::uint16_t>((m >> 1) % 5));
        }
        else if (what == 7 && !manager.Tasks().empty())
        {
            const std::shared_ptr<GameTask> task = manager.Tasks()[(n >> 4) % manager.Tasks().size()];
            const std::uint16_t objective = static_cast<std::uint16_t>(m % 5);
            if ((m >> 3) % 3 == 0)
                task->Objective(objective).ChangeMapLocation(host, (m >> 5) % 4 == 0 ? nullptr : "moved_location", static_cast<std::uint16_t>((m >> 7) % 4 == 0 ? 0xFFFFu : (m >> 9) % 60));
            else if ((m >> 3) % 3 == 1)
                task->Objective(objective).RemoveMapLocations(host, (m >> 5) % 2 == 0);
            else
                task->Objective(objective).CreateMapLocation(host, (m >> 5) % 2 == 0);
        }
        else if (what == 8 && !manager.Tasks().empty())
        {
            const std::shared_ptr<GameTask> task = manager.Tasks()[(n >> 4) % manager.Tasks().size()];
            manager.SetState(task.get(), static_cast<TaskState>(m % 3), static_cast<std::uint16_t>((m >> 2) % 6));
        }
        else if (what == 9)
        {
            const std::string& info = infoPool[(n >> 4) % infoPool.size()];
            if (m % 4 == 0)
                host.known.erase(info);
            else
                host.known.insert(info);
            const std::string& function = functionPool[(m >> 2) % functionPool.size()];
            if ((m >> 12) % 3 == 0)
                host.holding.erase(function);
            else
                host.holding.insert(function);
        }
        else if (what == 10)
            host.time += (m % 4 == 0) ? 30000u : m % 3000u;
        manager.Update();
        status();
    }
    out += "at the end\n";
    for (const std::shared_ptr<GameTask>& task : manager.Tasks())
        DumpTask(*task, out);
    out += "built\n";
    for (const std::shared_ptr<GameTask>& task : built)
        DumpTask(*task, out);
}

std::string DumpTasks(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const ReadConfig read = [&configs](const std::string& path, std::string& text) {
        std::string name = path;
        std::replace(name.begin(), name.end(), '\\', '/');
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + name), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    std::string out;
    DumpTasksOf(next, read, out);
    return out;
}

std::string DumpTaskSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const infoNames[5] = {"i0", "i1", "i2", "i3", "i4"};
    static const char* const functions[5] = {"scripts.a", "scripts.b", "tasks.c", "", "x.y.z"};
    static const char* const icons[4] = {"ui\\ui_icons_task", "UI\\Ui_Icons_Task", "ui_icon_other", "ui\\ui_icons_task2"};
    static const char* const prios[6] = {"0", "3", "-1", "7 ", "abc", "2000000000"};
    static const char* const sequences[8] = {"infoportion_complete", "infoportion_fail", "infoportion_set_complete", "infoportion_set_fail",
        "function_complete", "function_fail", "function_call_complete", "function_call_fail"};
    std::string xml = "<xml>\n";
    const std::uint32_t taskCount = next() % 7;
    for (std::uint32_t i = 0; i < taskCount; ++i)
    {
        const std::uint32_t n = next();
        xml += n % 11 == 0 ? "<game_task" : "<game_task id=\"t" + std::to_string((n >> 4) % 5) + "\"";
        if ((n >> 7) % 4 != 0)
            xml += std::string(" prio=\"") + prios[(n >> 9) % 6] + "\"";
        xml += ">";
        if ((n >> 12) % 5 != 0)
            xml += "<title>title_" + std::to_string(i) + "</title>";
        const std::uint32_t objectives = (n >> 15) % 5;
        for (std::uint32_t k = 0; k < objectives; ++k)
        {
            const std::uint32_t a = next();
            const std::uint32_t b = next();
            xml += a % 5 == 0 ? "<objective key=\"key_" + std::to_string(k) + "\">" : std::string("<objective>");
            if ((a >> 3) % 6 != 0)
                xml += "<text>text_" + std::to_string(i) + "_" + std::to_string(k) + "</text>";
            if ((a >> 6) % 4 == 0)
                xml += "<article>article_" + std::to_string(k) + "</article>";
            if ((a >> 8) % 3 != 0)
            {
                xml += (a >> 10) % 3 == 0 ? std::string("<icon>") : "<icon x=\"" + std::to_string((a >> 12) % 400) + "\" y=\"1.5e1\" width=\"50\" height=\"x\">";
                xml += std::string(icons[(a >> 21) % 4]) + "</icon>";
            }
            if (b % 3 != 0)
            {
                xml += (b >> 2) % 3 == 0 ? std::string("<map_location_type>") : "<map_location_type hint=\"hint_" + std::to_string(k) + "\">";
                xml += (b >> 4) % 5 == 0 ? std::string("</map_location_type>") : "spot" + std::to_string((b >> 7) % 3) + "</map_location_type>";
            }
            if ((b >> 9) % 3 != 0)
                xml += "<object_story_id>story" + std::to_string((b >> 11) % 9) + "</object_story_id>";
            if ((b >> 15) % 4 == 0)
                xml += std::string("<map_location_hidden>") + ((b >> 17) % 3 == 0 ? "0" : (b >> 17) % 3 == 1 ? "1" : "x") + "</map_location_hidden>";
            const std::uint32_t lists = (b >> 19) % 5;
            for (std::uint32_t s = 0; s < lists; ++s)
            {
                const std::uint32_t c = next();
                const char* tag = sequences[c % 8];
                const char* value = c % 8 < 4 ? infoNames[(c >> 3) % 5] : functions[(c >> 3) % 5];
                xml += std::string("<") + tag + ">" + value + "</" + tag + ">";
            }
            xml += "</objective>";
        }
        xml += "</game_task>\n";
    }
    xml += "</xml>";
    const bool there = next() % 8 != 0;
    const ReadConfig read = [&](const std::string& path, std::string& out) {
        if (!there || path != "gameplay/game_tasks.xml")
            return false;
        out = xml;
        return true;
    };
    std::string out;
    DumpTasksOf(next, read, out);
    return out;
}

// --- the UI core (Ui/UiCore)

std::string RectText(const noolith::ui::Rect& r)
{
    return Num(r.x1) + " " + Num(r.y1) + " " + Num(r.x2) + " " + Num(r.y2);
}

void CollectXmlIds(const noolith::ui::XmlNode& node, const char* tag, const char* attribute, std::vector<std::string>& ids)
{
    if (node.name == tag)
        if (const std::string* id = node.Attribute(attribute))
            ids.push_back(*id);
    for (const auto& child : node.children)
        CollectXmlIds(*child, tag, attribute, ids);
}

std::vector<std::string> XmlIdsOf(const noolith::ui::FileSystem& fs, const std::string& folder, const char* tag, const char* attribute)
{
    std::vector<std::string> ids;
    for (const std::string& name : fs.list(folder, "*.xml"))
    {
        std::string text;
        if (!fs.read(folder + "/" + name, text))
            continue;
        if (const std::unique_ptr<noolith::ui::XmlNode> root = noolith::ui::ParseXml(text))
            CollectXmlIds(*root, tag, attribute, ids);
    }
    std::sort(ids.begin(), ids.end());
    ids.erase(std::unique(ids.begin(), ids.end()), ids.end());
    return ids;
}

void DumpUiCoreOf(const noolith::ui::FileSystem& fs, const Next& next, const float sizes[3][2], std::string& out)
{
    using namespace noolith::ui;
    static const char* const fontNames[13] = {"medium", "di", "arial_14", "graffiti19", "graffiti22", "letterica16", "letterica18", "graffiti32",
        "graffiti50", "letterica25", "small", "nope", ""};
    static const char* const texts[4] = {"Hello, world", "\xD0\x9F\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82 \xE2\x82\xAC", "a\xFF\xC3", ""};
    for (int size = 0; size < 3; ++size)
    {
        Context ctx;
        ctx.Load(fs, sizes[size][0], sizes[size][1]);
        out += "screen " + Num(sizes[size][0]) + " " + Num(sizes[size][1]) + " wide " + std::to_string(ctx.widescreen) + "\n";
        for (const char* name : fontNames)
        {
            const Font* font = ctx.fonts.Get(name);
            out += std::string(" font [") + name + "]";
            if (!font)
            {
                out += " none\n";
                continue;
            }
            std::uint32_t h = 2166136261u;
            for (const Font::Glyph& g : font->glyphs)
            {
                h = MixFloat(h, g.x);
                h = MixFloat(h, g.y);
                h = MixFloat(h, g.width);
            }
            out += " [";
            Escape(font->name, out);
            out += "] [";
            Escape(font->texture, out);
            out += "] " + Num(font->height) + " " + Num(font->scale) + " " + Num(font->interval) + " " + Num(font->Height()) + " mb " + std::to_string(font->multibyte) +
                   " glyphs " + std::to_string(font->glyphs.size()) + " " + std::to_string(h) + " widths";
            for (const char* text : texts)
                out += " " + Num(font->Width(text)) + "/" + std::to_string(font->Codes(text).size());
            const Font::Glyph* a = font->GetGlyph('A');
            out += a ? " A " + Num(a->x) + " " + Num(a->y) + " " + Num(a->width) : std::string(" no A");
            out += font->GetGlyph(70000) ? " far\n" : "\n";
        }
        const Font* fallback = ctx.fonts.Default();
        out += " default [" + (fallback ? fallback->name : std::string("-")) + "]";
        for (const char* name : {"", "nope", "graffiti22", "nope", "other"})
        {
            const Font* font = ctx.FontByName(name);
            out += " [" + (font ? font->name : std::string("-")) + "]";
        }
        out += "\n";
        for (const std::string& w : ctx.Warnings())
        {
            out += " warning ";
            Escape(w, out);
            out += "\n";
        }
        XmlReader xml;
        const bool menu = ctx.LoadXml(xml, "ui_mm_main.xml");
        out += " menu " + std::to_string(menu) + " [";
        Escape(xml.FileName(), out);
        out += "] " + std::to_string(xml.Root() ? xml.Root()->children.size() : 0) + "\n";
        if (size != 0)
            continue;

        out += " textures " + std::to_string(ctx.textures.Count()) + "\n";
        std::vector<std::string> ids = XmlIdsOf(fs, "configs/ui/textures_descr", "texture", "id");
        const std::vector<std::string> more = XmlIdsOf(fs, "configs/ui", "texture", "id");
        ids.insert(ids.end(), more.begin(), more.end());
        std::sort(ids.begin(), ids.end());
        ids.erase(std::unique(ids.begin(), ids.end()), ids.end());
        ids.push_back("no such texture");
        for (const std::string& id : ids)
        {
            out += "  ";
            Escape(id, out);
            if (const TextureInfo* info = ctx.textures.Find(id))
            {
                out += " [";
                Escape(info->file, out);
                out += "] " + RectText(info->rect) + " " + Num(info->rect.Width()) + " " + Num(info->rect.Height()) + "\n";
            }
            else
                out += " none\n";
        }

        ctx.strings.actionKey = [](const std::string& action) { return action.size() % 3 == 0 ? std::string() : "<" + action + ">"; };
        out += " strings [";
        Escape(ctx.strings.Language(), out);
        out += "] " + std::to_string(ctx.strings.Count()) + "\n";
        std::vector<std::string> stringIds = XmlIdsOf(fs, "configs/text/" + ctx.strings.Language(), "string", "id");
        stringIds.push_back("no such string");
        for (const std::string& id : stringIds)
        {
            const std::string text = ctx.strings.Translate(id);
            out += "  ";
            Escape(id, out);
            out += " " + std::to_string(ctx.strings.Has(id)) + " " + std::to_string(text.size()) + " " + Crc(text) + "\n";
        }
        for (const char* language : {"rus", "eng", "nowhere"})
        {
            StringTable table;
            table.Load(fs, language);
            out += std::string(" language ") + language + " [" + table.Language() + "] " + std::to_string(table.Count()) + " " + Crc(table.Translate("ui_mm_newgame")) + "\n";
        }

        std::vector<std::string> colors = XmlIdsOf(fs, "configs/ui", "color", "name");
        colors.push_back("no such colour");
        for (const std::string& name : colors)
        {
            Color color = 7;
            const bool found = ctx.colors.Find(name, color);
            out += " colour ";
            Escape(name, out);
            out += " " + std::to_string(found) + " " + std::to_string(color) + " " + std::to_string(ColorA(color)) + " " + std::to_string(ColorR(color)) + " " +
                   std::to_string(ColorG(color)) + " " + std::to_string(ColorB(color)) + "\n";
        }

        // Scissors and quads.
        const auto coordinate = [&next] {
            const std::uint32_t n = next();
            return n % 23 == 0 ? std::numeric_limits<float>::quiet_NaN() : n % 29 == 0 ? 1.0e9f : static_cast<float>(n % 1500) - 200.0f + static_cast<float>((n >> 12) % 4) * 0.25f;
        };
        for (int op = 0; op < 60; ++op)
        {
            const std::uint32_t n = next();
            const float x1 = coordinate();
            const float y1 = coordinate();
            const float x2 = coordinate();
            const float y2 = coordinate();
            if (n % 5 == 0)
                ctx.PushScissor(Rect(x1, y1, x2, y2));
            else if (n % 5 == 1)
                ctx.PopScissor();
            else
            {
                DrawQuad quad;
                quad.texture = "t" + std::to_string(op);
                quad.screen.set(x1, y1, x2, y2);
                quad.color = n;
                ctx.AddQuad(quad);
            }
            Rect current;
            const bool clipped = ctx.CurrentScissor(current);
            out += " op " + std::to_string(n % 5) + " " + std::to_string(clipped) + " " + (clipped ? RectText(current) : std::string("-")) + " quads " +
                   std::to_string(ctx.draw.quads.size()) + " in " + std::to_string(current.In(x1, y1)) + std::to_string(current.In(Vec2(x2, y2))) + "\n";
        }
        for (const DrawQuad& quad : ctx.draw.quads)
            out += " quad " + quad.texture + " " + RectText(quad.screen) + " " + std::to_string(quad.color) + " " + std::to_string(quad.clipped) + " " + RectText(quad.scissor) + "\n";
    }
}

std::string DumpUiCores(const std::string& folder)
{
    // The converted data of Shadow of Chernobyl keeps its configs in "config".
    const std::string configs = ConfigFolderOf(folder);
    const std::string configName = configs.size() > folder.size() ? configs.substr(folder.size() + 1) : std::string("configs");
    const noolith::ui::FileSystem disk = noolith::ui::DiskFileSystem(folder);
    const auto place = [configName](const std::string& path) { return path.rfind("configs/", 0) == 0 ? configName + path.substr(7) : path; };
    noolith::ui::FileSystem fs;
    fs.read = [disk, place](const std::string& path, std::string& text) { return disk.read(place(path), text); };
    fs.list = [disk, place](const std::string& path, const std::string& mask) { return disk.list(place(path), mask); };
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const float sizes[3][2] = {{1024.0f, 768.0f}, {1920.0f, 1080.0f}, {800.0f, 600.0f}};
    std::string out;
    out += "names";
    for (const std::string& name : disk.list(configName + "/ui", "UI_MM*.X?L"))
        out += " " + name;
    out += " / " + std::to_string(disk.list(configName, "*").size()) + " " + std::to_string(disk.list("no such folder", "*").size()) + "\n";
    DumpUiCoreOf(fs, next, sizes, out);
    return out;
}

std::string DumpUiCoreSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const sections[12] = {"hud_font_medium", "hud_font_di", "ui_font_arial_14", "ui_font_graffiti19_russian", "ui_font_graffiti22_russian",
        "ui_font_letterica16_russian", "ui_font_letterica18_russian", "ui_font_graff_32", "ui_font_graff_50", "ui_font_letter_25", "stat_font", "not_a_font"};
    static const char* const keys[3] = {"texture800", "texture", "texture1600"};
    static const char* const numbers[10] = {"0", "8", "16", "12.5", "-3", "x", "1e2", " 20 ", "300", "65"};
    auto files = std::make_shared<std::map<std::string, std::string>>();
    const std::uint32_t loc = next();
    static const char* const languages[4] = {"eng", "rus", "ger", ""};
    static const char* const prefixes[3] = {"", "_cent", "_west"};
    if (loc % 7 != 0)
        (*files)["configs/localization.ltx"] = std::string("[string_table]\nlanguage = ") + languages[(loc >> 3) % 4] + "\nfont_prefix = " + prefixes[(loc >> 5) % 3] + "\n";
    std::string fonts;
    for (int s = 0; s < 12; ++s)
    {
        const std::uint32_t n = next();
        if (n % 3 == 0)
            continue;
        fonts += std::string("[") + sections[s] + "]\n";
        for (int k = 0; k < 3; ++k)
            if ((n >> (2 + k)) % 2 == 0)
                fonts += std::string(keys[k]) + " = ui\\font" + std::to_string((n >> (6 + 2 * k)) % 4) + "\n";
        if ((n >> 14) % 4 == 0)
            fonts += std::string("size = ") + numbers[(n >> 16) % 10] + "\n";
    }
    if (next() % 9 != 0)
        (*files)["configs/fonts.ltx"] = fonts;
    for (int f = 0; f < 4; ++f)
        for (int p = 0; p < 2; ++p)
        {
            const std::uint32_t n = next();
            const std::uint32_t form = n % 7;
            if (form == 0)
                continue;
            std::string ini;
            if (form == 1 || form == 2)
            {
                ini = form == 1 ? "[symbol_coords]\n" : "[mb_symbol_coords]\n";
                if ((n >> 3) % 4 != 0)
                    ini += std::string("height = ") + numbers[(n >> 5) % 10] + "\n";
                const std::uint32_t count = (n >> 9) % 40;
                for (std::uint32_t g = 0; g < count; ++g)
                {
                    const std::uint32_t a = next();
                    const std::uint32_t code = a % 11 == 0 ? a % 70000 : a % 11 == 1 ? 1040 + a % 64 : 32 + a % 96;
                    ini += (a >> 20) % 13 == 0 ? std::string("-5") : (a >> 20) % 13 == 1 ? "0" + std::to_string(code) + "x" : std::to_string(code);
                    if ((a >> 24) % 17 == 0)
                    {
                        ini += "\n";
                        continue;
                    }
                    ini += " = " + std::to_string((a >> 7) % 500) + ((a >> 16) % 5 == 0 ? " ,\t" : ",") + std::to_string((a >> 9) % 60);
                    if ((a >> 18) % 9 != 0)
                        ini += ", " + std::to_string((a >> 7) % 500 + (a >> 3) % 20) + ((a >> 19) % 2 == 0 ? ", 16" : "");
                    ini += "\n";
                }
            }
            else if (form == 3 || form == 4)
            {
                ini = "[font_size]\n";
                if ((n >> 3) % 5 != 0)
                    ini += std::string("width = ") + numbers[(n >> 5) % 10] + "\n";
                if ((n >> 9) % 3 != 0)
                    ini += std::string("height = ") + numbers[(n >> 11) % 10] + "\n";
                if ((n >> 15) % 3 != 0)
                    ini += std::string("cpl = ") + numbers[(n >> 17) % 10] + "\n";
                if ((n >> 21) % 3 == 0)
                    ini += "interval = 0.75\n";
            }
            else if (form == 5)
            {
                ini = "[char widths]\n";
                if ((n >> 3) % 4 != 0)
                    ini += std::string("height = ") + numbers[(n >> 5) % 10] + "\n";
                const std::uint32_t count = (n >> 9) % 60;
                for (std::uint32_t g = 0; g < count; ++g)
                {
                    const std::uint32_t a = next();
                    ini += std::to_string(a % 300) + " = " + numbers[(a >> 9) % 10] + "\n";
                }
            }
            else
                ini = "[other]\nheight = 3\n";
            (*files)["textures/ui/font" + std::to_string(f) + (p == 0 ? "" : prefixes[(loc >> 5) % 3]) + ".ini"] = ini;
        }
    // Texture descriptions: the folder's form or Shadow of Chernobyl's.
    const std::uint32_t descr = next();
    for (std::uint32_t f = 0; f < descr % 4; ++f)
    {
        const std::uint32_t n = next();
        const bool folderForm = (descr >> 4) % 3 != 0;
        std::string xml = "<w>";
        const std::uint32_t parts = folderForm ? 1 + n % 3 : 1;
        for (std::uint32_t part = 0; part < parts; ++part)
        {
            if (folderForm)
                xml += (n >> (3 + part)) % 5 == 0 ? std::string("<file>") : "<file name=\"ui\\atlas" + std::to_string(f) + "_" + std::to_string(part) + "\">";
            else if ((n >> 3) % 5 != 0)
                xml += (n >> 6) % 4 == 0 ? std::string("<file_name>  </file_name>") : "<file_name> ui\\sheet" + std::to_string(f) + "\n</file_name>";
            const std::uint32_t count = (n >> (9 + 2 * part)) % 6;
            for (std::uint32_t t = 0; t < count; ++t)
            {
                const std::uint32_t a = next();
                xml += a % 9 == 0 ? std::string("<texture") : "<texture id=\"tex" + std::to_string((a >> 4) % 12) + "\"";
                if ((a >> 8) % 6 != 0)
                    xml += std::string(" x=\"") + numbers[(a >> 10) % 10] + "\" y=\"" + std::to_string((a >> 14) % 300) + "\"";
                if ((a >> 20) % 6 != 0)
                    xml += " width=\"" + std::to_string((a >> 22) % 90) + ".5\" height=\"40\"";
                xml += "/>";
            }
            if (folderForm)
                xml += "</file>";
        }
        xml += (n >> 20) % 11 == 0 ? std::string("<broken") : std::string("</w>");
        (*files)[std::string(folderForm ? "configs/ui/textures_descr/d" : "configs/ui/sheet") + std::to_string(f) + ".xml"] = xml;
    }
    // Strings.
    for (int l = 0; l < 2; ++l)
    {
        const std::uint32_t n = next();
        for (std::uint32_t f = 0; f < n % 3; ++f)
        {
            std::string xml = "<string_table>";
            const std::uint32_t count = 1 + (n >> (3 + 4 * f)) % 9;
            for (std::uint32_t s = 0; s < count; ++s)
            {
                const std::uint32_t a = next();
                xml += a % 13 == 0 ? std::string("<string>") : "<string id=\"" + std::string(a % 7 == 0 ? "ui_mm_newgame" : "st" + std::to_string((a >> 4) % 9)) + "\">";
                if ((a >> 8) % 11 != 0)
                {
                    xml += "<text>text " + std::to_string(l) + std::to_string(f) + std::to_string(s);
                    if ((a >> 12) % 3 == 0)
                        xml += " $$ACTION_use$$";
                    if ((a >> 14) % 4 == 0)
                        xml += " $$ACTION_a$$ and $$ACTION_abc$$";
                    if ((a >> 16) % 5 == 0)
                        xml += " $$ACTION_open";
                    if ((a >> 19) % 6 == 0)
                        xml += " $$";
                    xml += "</text>";
                }
                xml += "</string>";
            }
            (*files)[std::string("configs/text/") + (l == 0 ? "eng" : "rus") + "/s" + std::to_string(f) + ".xml"] = xml + "</string_table>";
        }
    }
    // Colours.
    const std::uint32_t col = next();
    if (col % 5 != 0)
    {
        std::string xml = "<colors>";
        for (std::uint32_t c = 0; c < (col >> 3) % 7; ++c)
        {
            const std::uint32_t a = next();
            xml += a % 9 == 0 ? std::string("<color") : "<color name=\"c" + std::to_string((a >> 4) % 5) + "\"";
            static const char* const channels[4] = {"a", "r", "g", "b"};
            for (int ch = 0; ch < 4; ++ch)
                if ((a >> (8 + ch)) % 2 == 0)
                    xml += std::string(" ") + channels[ch] + "=\"" + ((a >> (12 + 3 * ch)) % 8 == 0 ? std::string("-1") : (a >> (12 + 3 * ch)) % 8 == 1 ? std::string("300") : std::to_string((a >> (20 + ch)) % 256)) + "\"";
            xml += "/>";
        }
        (*files)["configs/ui/color_defs.xml"] = xml + "</colors>";
    }
    if (next() % 3 != 0)
        (*files)["configs/ui/ui_mm_main.xml"] = "<w><a/><b/></w>";
    if (next() % 3 == 0)
        (*files)["configs/ui/ui_mm_main_16.xml"] = "<w><a/></w>";

    noolith::ui::FileSystem fs;
    fs.read = [files](const std::string& path, std::string& text) {
        const auto it = files->find(path);
        if (it == files->end())
            return false;
        text = it->second;
        return true;
    };
    fs.list = [files](const std::string& folder, const std::string& mask) {
        // "*.xml" and "*.ltx" are all the masks there are.
        const std::string ending = mask.substr(1);
        std::vector<std::string> names;
        for (const auto& [path, text] : *files)
            if (path.size() > folder.size() + 1 && path.compare(0, folder.size(), folder) == 0 && path[folder.size()] == '/' &&
                path.find('/', folder.size() + 1) == std::string::npos && path.size() >= ending.size() &&
                path.compare(path.size() - ending.size(), ending.size(), ending) == 0)
                names.push_back(path.substr(folder.size() + 1));
        return names;
    };
    const std::uint32_t screen = next();
    const float sizes[3][2] = {{1024.0f, 768.0f}, {static_cast<float>(640 + screen % 2000), static_cast<float>((screen >> 11) % 1400)}, {1280.0f, 1024.0f}};
    std::string out;
    DumpUiCoreOf(fs, next, sizes, out);
    return out;
}

// --- keys and their bindings (Ui/UiInput)

void DumpBindingsOf(const noolith::ui::FileSystem& fs, const Next& next, std::string& out)
{
    using namespace noolith::ui;
    for (const auto& [name, code] : AllKeys())
    {
        const std::string lower = noolith::Ini::Lower(name);
        out += "key " + name + " " + std::to_string(code) + " [" + KeyDisplayName(code) + "] " + std::to_string(KeyCodeFromName(name)) + " " +
               std::to_string(KeyCodeFromName(lower)) + " " + std::to_string(KeyCodeFromName("k" + name.substr(4))) + " " +
               std::to_string(KeyCodeFromName(name.substr(4))) + " " + std::to_string(KeyCodeFromName(name.substr(5))) + " [" + KeyNameFromCode(code + 1) + "]\n";
    }
    const std::vector<std::string> binds = KeyBindings::ActionBindNames();
    for (std::size_t i = 0; i < binds.size(); ++i)
    {
        const std::string name = KeyBindings::ActionName(static_cast<int>(i));
        out += "action " + binds[i] + " " + name + " " + std::to_string(KeyBindings::ActionId(binds[i])) + " " + std::to_string(KeyBindings::ActionId(name)) + " " +
               std::to_string(KeyBindings::ActionId("k" + binds[i])) + " " + std::to_string(KeyBindings::ActionId(noolith::Ini::Lower(name))) + "\n";
    }
    out += "no action [" + KeyBindings::ActionName(-1) + "] [" + KeyBindings::ActionName(static_cast<int>(binds.size())) + "]\n";

    KeyBindings keys;
    const auto state = [&] {
        for (const std::string& bind : binds)
        {
            const int first = keys.Key(bind, 0);
            const int second = keys.Key(bind, 1);
            if (first != 0 || second != 0)
                out += " " + bind + " " + std::to_string(first) + " " + std::to_string(second) + " " + std::to_string(keys.KeyOfAction(bind)) + " " +
                       std::to_string(keys.Key(bind, 2)) + std::to_string(keys.Key(bind, -1)) + std::to_string(keys.IsBinded(bind, first)) +
                       std::to_string(keys.IsBinded(bind, second)) + std::to_string(keys.IsBinded(bind, 0x58)) + "\n";
        }
        for (const auto& [name, code] : AllKeys())
        {
            const std::string bind = keys.BindOfKey(code);
            if (!bind.empty())
                out += " " + name + " -> " + bind + " " + keys.ActionOfKey(code) + "\n";
        }
        out += " none [" + keys.BindOfKey(0) + keys.ActionOfKey(0) + keys.BindOfKey(0x999) + "]\n";
    };
    keys.Load(fs);
    out += "loaded\n";
    Escape(keys.SaveText(), out);
    out += "\n";
    state();

    static const char* const verbs[8] = {"bind", "bind_sec", "unbind", "unbind_sec", "unbindall", "say", "", "BIND"};
    static const char* const odd[8] = {"kFooBar", "kx", "Kq", "k", "my_action", "kQUIT", "QUIT", "kFWD"};
    static const char* const oddKeys[6] = {"nokey", "k", "dik_w", "W", "kmouse1", "DIK_"};
    static const char* const gaps[4] = {" ", "\t", "  ", " \r"};
    const std::vector<std::pair<std::string, int>>& all = AllKeys();
    for (int step = 0; step < 120; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t verb = n % 23 == 0 ? 4 : n % 23 == 1 ? 5 + (n >> 5) % 3 : n % 8 < 5 ? n % 2 : 2 + n % 2;
        std::string command = (n >> 9) % 7 == 0 ? gaps[(n >> 12) % 4] : "";
        command += verbs[verb];
        if ((m >> 2) % 11 != 0)
        {
            const std::uint32_t a = (m >> 6) % (static_cast<std::uint32_t>(binds.size()) + 8);
            command += gaps[(m >> 14) % 4];
            command += a < binds.size() ? ((m >> 16) % 2 == 0 ? binds[a] : KeyBindings::ActionName(static_cast<int>(a))) : std::string(odd[a - binds.size()]);
            if ((m >> 17) % 9 != 0)
            {
                const std::uint32_t k = (n >> 14) % (static_cast<std::uint32_t>(all.size()) + 6);
                command += gaps[(m >> 20) % 4];
                command += k < all.size() ? ((m >> 22) % 3 == 0 ? all[k].first : "k" + all[k].first.substr(4)) : std::string(oddKeys[k - all.size()]);
                if ((m >> 24) % 5 == 0)
                    command += " extra";
            }
        }
        const bool done = keys.Execute(command);
        out += "step " + std::to_string(step) + " [";
        Escape(command, out);
        out += "] " + std::to_string(done) + " " + Crc(keys.SaveText()) + "\n";
        if (step % 20 == 19)
            state();
        if (step == 60)
        {
            keys.Unbind(binds[m % binds.size()], -1);
            keys.Unbind("forward", 5);
            keys.Bind("forward", 0x11, 2);
            keys.Bind("forward", 0, 0);
            keys.Bind("kFWD", 0x11, 1);
        }
    }
    Escape(keys.SaveText(), out);
    out += "\n";
    keys.UnbindAll();
    state();
}

std::string DumpBindings(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::ui::FileSystem fs = noolith::ui::DiskFileSystem(configs);
    const noolith::ui::FileSystem disk = fs;
    fs.read = [disk](const std::string& path, std::string& text) { return disk.read(path.rfind("configs/", 0) == 0 ? path.substr(8) : path, text); };
    std::string out;
    DumpBindingsOf(fs, next, out);
    return out;
}

std::string DumpBindingSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string> binds = noolith::ui::KeyBindings::ActionBindNames();
    const std::vector<std::pair<std::string, int>>& all = noolith::ui::AllKeys();
    std::string text;
    const std::uint32_t lines = next() % 40;
    for (std::uint32_t i = 0; i < lines; ++i)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        if (n % 13 == 0)
            text += "; ";
        text += n % 5 == 0 ? "bind_sec" : n % 5 == 1 ? "binds" : "bind";
        text += (n >> 4) % 6 == 0 ? "\t" : " ";
        text += binds[(n >> 7) % binds.size()];
        if ((m >> 3) % 10 != 0)
            text += " k" + all[m % all.size()].first.substr(4);
        if ((m >> 9) % 6 == 0)
            text += " ; a note";
        if ((m >> 13) % 7 == 0)
            text += ";bind quit kF1";
        text += (m >> 17) % 5 == 0 ? "\r\n" : "\n";
    }
    const bool there = next() % 9 != 0;
    noolith::ui::FileSystem fs;
    fs.read = [&](const std::string& path, std::string& out) {
        if (!there || path != "configs/default_controls.ltx")
            return false;
        out = text;
        return true;
    };
    fs.list = [](const std::string&, const std::string&) { return std::vector<std::string>(); };
    std::string out;
    DumpBindingsOf(fs, next, out);
    return out;
}

// --- the window tree (Ui/UiWindow)

struct DumpLogWindow : noolith::ui::Window
{
    std::string* out = nullptr;
    noolith::ui::WndCallback callbacks;
    explicit DumpLogWindow(const char* name) : noolith::ui::Window(name) {}
    void SendMessage(noolith::ui::Window* sender, int msg, void* data) override
    {
        *out += "  msg " + (sender ? sender->WindowName() : std::string("-")) + " " + std::to_string(msg) + "\n";
        if (callbacks.OnEvent(sender, msg, data))
            *out += "  handled\n";
        noolith::ui::Window::SendMessage(sender, msg, data);
    }
};

// The files every window dump has: two fonts, some texture descriptions, strings and colours.
noolith::ui::FileSystem DumpWindowFiles(const std::map<std::string, std::string>& more = {})
{
    auto files = std::make_shared<std::map<std::string, std::string>>();
    (*files)["configs/fonts.ltx"] = "[ui_font_letterica16_russian]\ntexture = ui\\font_a\n[ui_font_graffiti22_russian]\ntexture = ui\\font_b\n";
    std::string table = "[symbol_coords]\nheight = 16\n";
    for (int c = 32; c < 128; ++c)
        table += std::to_string(c) + " = " + std::to_string((c - 32) * 12) + ", 0, " + std::to_string((c - 32) * 12 + 5 + c % 7) + ", 16\n";
    (*files)["textures/ui/font_a.ini"] = table;
    (*files)["textures/ui/font_b.ini"] = "[font_size]\nheight = 22\nwidth = 14\ncpl = 16\ninterval = 0.75\n";
    (*files)["configs/ui/textures_descr/ui.xml"] =
        "<w><file name=\"ui\\atlas\"><texture id=\"btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"btn_h\" x=\"40\" y=\"0\" width=\"40\" height=\"20\"/>"
        "<texture id=\"btn_t\" x=\"80\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"chk_e\" x=\"0\" y=\"20\" width=\"16\" height=\"16\"/>"
        "<texture id=\"chk_t\" x=\"16\" y=\"20\" width=\"16\" height=\"16\"/><texture id=\"box\" x=\"0\" y=\"100\" width=\"200\" height=\"100\"/>"
        "<texture id=\"slider\" x=\"10\" y=\"40\" width=\"100\" height=\"30\"/></file></w>";
    (*files)["configs/text/eng/st.xml"] = "<string_table><string id=\"st_ok\"><text>OK</text></string>"
        "<string id=\"st_long\"><text>A longer text that has to wrap over several lines of a narrow window</text></string></string_table>";
    (*files)["configs/ui/color_defs.xml"] = "<colors><color name=\"red\" r=\"255\" g=\"0\" b=\"0\"/><color name=\"green\" a=\"128\" r=\"0\" g=\"255\" b=\"0\"/></colors>";
    for (const auto& [path, text] : more)
        (*files)[path] = text;
    noolith::ui::FileSystem fs;
    fs.read = [files](const std::string& path, std::string& text) {
        const auto it = files->find(path);
        if (it == files->end())
            return false;
        text = it->second;
        return true;
    };
    fs.list = [files](const std::string& folder, const std::string& mask) {
        const std::string ending = mask.substr(1);
        std::vector<std::string> names;
        for (const auto& [path, text] : *files)
            if (path.size() > folder.size() + 1 && path.compare(0, folder.size(), folder) == 0 && path[folder.size()] == '/' &&
                path.find('/', folder.size() + 1) == std::string::npos && path.size() >= ending.size() &&
                path.compare(path.size() - ending.size(), ending.size(), ending) == 0)
                names.push_back(path.substr(folder.size() + 1));
        return names;
    };
    return fs;
}

std::uint32_t HashQuads(const noolith::ui::DrawList& draw)
{
    std::uint32_t h = 2166136261u;
    for (const noolith::ui::DrawQuad& q : draw.quads)
    {
        for (const float v : {q.screen.x1, q.screen.y1, q.screen.x2, q.screen.y2, q.texels.x1, q.texels.y1, q.texels.x2, q.texels.y2})
            h = MixFloat(h, v);
        h = (h ^ q.color) * 16777619u;
        h = (h ^ noolith::Crc32(reinterpret_cast<const std::uint8_t*>(q.texture.data()), q.texture.size())) * 16777619u;
        h = (h ^ (q.additive ? 2u : 0u) ^ (q.clipped ? 1u : 0u)) * 16777619u;
    }
    return h;
}

std::string DumpWindowSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    Context ctx;
    ctx.Load(DumpWindowFiles(), 1024.0f, 768.0f);
    noolith::Console console;
    console.RegisterBool("opt_a", true);
    console.RegisterBool("opt_b", false);
    ctx.console = &console;
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    ctx.textureSize = [](const std::string& texture) { return texture.rfind("ui\\raw", 0) == 0 ? Vec2(64.0f, 32.0f) : Vec2(0.0f, 0.0f); };

    static const char* const textures[6] = {"", "box", "ui\\raw_tex", "slider", "nothing", "btn_e"};
    static const char* const texts[8] = {"", "Hello", "st_ok", "two\\nlines", "%c[red]red %c[default]plain %c[255,0,0,255]blue", "st_long",
        "%c[green]a %c[1,2,3]b %c[oops", "many words to wrap in a window that is narrow\nand a second line"};
    static const char* const fonts[3] = {"letterica16", "graffiti22", "nope"};

    DumpLogWindow* root = new DumpLogWindow("root");
    root->out = &out;
    root->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    std::vector<Window*> all = {root};
    std::vector<int> kinds = {0};
    const std::uint32_t count = 6 + next() % 10;
    for (std::uint32_t i = 1; i <= count; ++i)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t q = next();
        const int kind = static_cast<int>(n % 6);
        const std::string name = (n >> 3) % 9 == 0 ? std::string("dup") : "w" + std::to_string(i);
        Window* w = nullptr;
        switch (kind)
        {
        case 0: w = new Window(name.c_str()); break;
        case 2: w = new Button(name.c_str()); break;
        case 3: w = new Button3t(name.c_str()); break;
        case 4: w = new CheckButton(name.c_str()); break;
        default: w = new Static(name.c_str()); break;
        }
        w->SetWndPos(Vec2(static_cast<float>((n >> 7) % 520) - 20.0f, static_cast<float>((n >> 16) % 420) - 20.0f));
        w->SetWndSize(Vec2(20.0f + static_cast<float>(m % 280), 10.0f + static_cast<float>((m >> 9) % 190)));
        if ((m >> 17) % 7 == 0)
            w->SetAlignment(static_cast<Alignment>((m >> 20) % 6));
        if (kind != 0)
        {
            Static* s = static_cast<Static*>(w);
            const std::uint32_t texture = q % 6;
            if (texture != 0)
                s->InitTexture(textures[texture]);
            s->SetStretchTexture((q >> 3) % 2 == 0);
            if ((q >> 4) % 5 == 0)
                s->SetTextureOffset(3.0f, -2.0f);
            if ((q >> 7) % 4 == 0)
                s->SetTextureColor(0x80FF8040u);
            const std::uint32_t text = (q >> 9) % 8;
            if (text != 0)
            {
                if (text == 2 || text == 5)
                    s->SetTextST(texts[text]);
                else
                    s->SetText(texts[text]);
                if ((q >> 12) % 3 == 0)
                    s->SetFont(ctx.FontByName(fonts[(q >> 14) % 3]));
                if ((q >> 16) % 3 == 0)
                    s->SetTextAlignment(static_cast<TextAlign>((q >> 18) % 3));
                if ((q >> 20) % 3 == 0)
                    s->SetVTextAlignment(static_cast<VTextAlign>((q >> 22) % 3));
                if (kind == 5 || (q >> 22) % 4 == 0)
                    s->SetTextComplexMode(true);
                if ((n >> 19) % 5 == 0)
                    s->SetTextColor(0xFF102030u);
                if ((n >> 21) % 6 == 0)
                    s->TextItemControl()->SetPasswordMode(true);
            }
        }
        if (kind >= 2 && kind <= 4)
        {
            Button* b = static_cast<Button*>(w);
            b->AddAccelerator((m >> 19) % 3 == 0 ? 0x1C : (m >> 19) % 3 == 1 ? 0x39 : 0);
            if (kind != 4 && (m >> 21) % 4 == 0)
                b->SetSwitch(true);
        }
        if (kind == 3)
        {
            Button3t* b = static_cast<Button3t*>(w);
            if ((n >> 5) % 3 != 0)
                b->InitTexture("btn");
            else
                b->InitStateTexture(Button3t::S_Highlighted, "btn_h");
            if ((n >> 12) % 3 == 0)
                b->SetStateTextColor(Button3t::S_Highlighted, 0xFF00FF00u);
            if ((n >> 14) % 2 == 0)
                b->soundHover = "ui\\hover";
            if ((n >> 15) % 2 == 0)
                b->soundClick = "ui\\click";
        }
        if (kind == 4)
        {
            CheckButton* c = static_cast<CheckButton*>(w);
            c->InitCheckButton("chk");
            c->AssignOptionProps((n >> 12) % 2 == 0 ? "opt_a" : (n >> 12) % 2 == 1 && (n >> 13) % 2 == 0 ? "opt_b" : "opt_none", "grp");
            if ((n >> 14) % 2 == 0)
                c->SetDependControl(all[(m >> 13) % all.size()]);
        }
        Window* parent = all[((q >> 10) + (m >> 5)) % all.size()];
        parent->AttachChild(w);
        if ((q >> 5) % 4 != 0)
            w->SetMessageTarget(root);
        all.push_back(w);
        kinds.push_back(kind);
    }
    root->callbacks.AddCallback(all[1], BUTTON_CLICKED, [&out](Window* sender, void*) { out += "  clicked " + sender->WindowName() + "\n"; });
    root->callbacks.AddCallbackStr("dup", WINDOW_FOCUS_RECEIVED, [&out](Window*, void*) { out += "  dup focused\n"; });
    root->callbacks.AddCallback(all[2], WINDOW_FOCUS_LOST, nullptr);

    const auto report = [&] {
        root->Update();
        ctx.draw.Clear();
        root->Draw();
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + "\n";
        for (std::size_t i = 0; i < all.size(); ++i)
        {
            Window* w = all[i];
            out += " " + w->WindowName() + " " + RectText(w->GetAbsoluteRect()) + " " + std::to_string(w->IsShown()) + std::to_string(w->IsEnabled()) +
                   std::to_string(w->CursorOverWindow()) + std::to_string(w->GetParent() != nullptr) + " " + std::to_string(w->GetChildWndList().size());
            if (kinds[i] != 0)
                out += " " + std::to_string(static_cast<Static*>(w)->GetTextColor());
            if (kinds[i] >= 2 && kinds[i] <= 4)
                out += " " + std::to_string(static_cast<int>(static_cast<Button*>(w)->GetButtonState()));
            out += "\n";
        }
    };
    report();
    for (int step = 0; step < 150; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 16;
        Window* w = all[(n >> 5) % all.size()];
        const int kind = kinds[(n >> 5) % all.size()];
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " " + w->WindowName() + "\n";
        if (what < 5)
        {
            float x = static_cast<float>(m % 700);
            float y = static_cast<float>((m >> 11) % 500);
            if (what < 3)
            {
                const Rect r = w->GetAbsoluteRect();
                x = (r.x1 + r.x2) / 2.0f;
                y = (r.y1 + r.y2) / 2.0f;
            }
            ctx.cursor.set(x, y);
            const bool handled = root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
            out += " move " + Num(x) + " " + Num(y) + " " + std::to_string(handled) + "\n";
        }
        else if (what < 8)
        {
            static const int actions[6] = {WINDOW_LBUTTON_DOWN, WINDOW_LBUTTON_UP, WINDOW_RBUTTON_DOWN, WINDOW_MOUSE_WHEEL_UP, WINDOW_MOUSE_WHEEL_DOWN, WINDOW_CBUTTON_DOWN};
            const int action = what == 5 ? WINDOW_LBUTTON_DOWN : what == 6 ? WINDOW_LBUTTON_UP : actions[2 + m % 4];
            if (action == WINDOW_LBUTTON_DOWN)
                ctx.mouseDown[0] = true;
            if (action == WINDOW_LBUTTON_UP)
                ctx.mouseDown[0] = false;
            const bool handled = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, action);
            out += " mouse " + std::to_string(action) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 8)
        {
            const int dik = m % 3 == 0 ? 0x1C : m % 3 == 1 ? 0x39 : 0x11;
            const bool handled = root->OnKeyboardAction(dik, (m >> 2) % 4 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED);
            const bool typed = root->OnTextInput("a");
            out += " key " + std::to_string(dik) + " " + std::to_string(handled) + std::to_string(typed) + "\n";
        }
        else if (what == 9)
            ctx.timeMs += m % 400;
        else if (what == 10)
        {
            if (m % 3 == 0)
                w->Show(!w->IsShown());
            else if (m % 3 == 1)
                w->Enable(!w->IsEnabled());
            else
                w->ShowChildren((m >> 2) % 2 == 0);
            if (w == root)
                w->Show(true);
        }
        else if (what == 11)
        {
            if (Window* parent = w->GetParent())
            {
                if (m % 2 == 0)
                    parent->SetCapture(w, (m >> 1) % 3 != 0);
                else
                    parent->SetKeyboardCapture(w, (m >> 1) % 3 != 0);
            }
            else if (m % 5 == 0)
                root->ResetAll();
        }
        else if (what == 12)
        {
            switch (m % 6)
            {
            case 0: ctx.options.SetCurrentValues("grp"); break;
            case 1: ctx.options.SaveBackupValues("grp"); break;
            case 2: ctx.options.SaveValues("grp"); break;
            case 3: ctx.options.UndoGroup("grp"); break;
            case 4: console.Execute((m >> 3) % 2 == 0 ? "opt_a 0" : "opt_b 1"); break;
            default: ctx.options.SendMessage2Group("grp", "hello"); break;
            }
            out += " options " + std::to_string(ctx.options.IsGroupChanged("grp")) + std::to_string(ctx.options.IsGroupChanged("none")) +
                   std::to_string(console.GetBool("opt_a")) + std::to_string(console.GetBool("opt_b")) + "\n";
        }
        else if (what == 13)
        {
            switch (m % 7)
            {
            case 0: w->SetWndPos(Vec2(static_cast<float>((m >> 3) % 500), static_cast<float>((m >> 12) % 400))); break;
            case 1: w->SetWidth(static_cast<float>((m >> 3) % 300)); break;
            case 2: w->SetHeight(static_cast<float>((m >> 3) % 200)); break;
            case 3:
                if (w != root)
                    w->SetWndRect(Rect(10.0f, 20.0f, static_cast<float>((m >> 3) % 300), static_cast<float>((m >> 12) % 300)));
                break;
            case 4:
                if (kind != 0)
                    static_cast<Static*>(w)->AdjustHeightToText();
                break;
            case 5:
                if (kind != 0)
                    static_cast<Static*>(w)->AdjustWidthToText();
                break;
            default:
                if (kind != 0)
                    static_cast<Static*>(w)->SetText(texts[(m >> 3) % 8]);
                break;
            }
            if (kind != 0)
            {
                Static* s = static_cast<Static*>(w);
                out += " text [";
                Escape(s->GetText(), out);
                out += "] " + std::to_string(s->GetFont() != nullptr) + " " + RectText(s->GetTextureRect()) + "\n";
            }
        }
        else if (what == 14)
        {
            // A leaf moves to another parent.
            if (w != root && w->GetChildWndList().empty())
            {
                Window* target = all[(m >> 4) % all.size()];
                if (target != w)
                {
                    if (Window* parent = w->GetParent())
                        parent->DetachChild(w);
                    if (m % 5 != 0)
                        target->AttachChild(w);
                    if (m % 3 == 0)
                        target->AttachChild(w);
                    out += " moved under " + target->WindowName() + " " + std::to_string(target->IsChild(w)) + "\n";
                }
            }
        }
        else
        {
            Window* handler = root->GetCurrentMouseHandler();
            out += " handler " + handler->WindowName();
            for (const char* name : {"dup", "w3", "nope", "root"})
            {
                Window* found = root->FindChild(name);
                out += std::string(" ") + (found ? std::to_string(found->GetChildWndList().size()) : std::string("-"));
            }
            const Vec2 cursor = w->GetCursorPos();
            Window* target = w->GetMessageTarget();
            out += " " + Num(cursor.x) + " " + Num(cursor.y) + " " + (target ? target->WindowName() : std::string("-")) + "\n";
            if (kind == 4)
            {
                CheckButton* c = static_cast<CheckButton*>(w);
                float low = 5.0f, high = 5.0f;
                int least = 5, most = 5;
                const float f = c->GetOptFloatValue(low, high);
                const int v = c->GetOptIntegerValue(least, most);
                out += " check " + std::to_string(c->GetCheck()) + std::to_string(c->GetOptBoolValue()) + " " + Num(f) + Num(low) + Num(high) + " " + std::to_string(v) +
                       std::to_string(least) + std::to_string(most) + " [" + c->GetOptTokenValue() + "]\n";
                if (m % 3 == 0)
                    c->SetCheck(!c->GetCheck());
            }
        }
        report();
    }
    for (std::size_t i = all.size(); i-- > 0;)
        delete all[i];
    return out;
}

// --- the controls and their XML (Ui/UiControls, Ui/UiXmlInit)

// The whole tree under a window, a line a window: what a layout came to.
void DumpTreeOf(noolith::ui::Window* w, int depth, std::string& text)
{
    text += std::to_string(depth) + " " + w->WindowName() + " " + RectText(w->GetAbsoluteRect()) + " " + std::to_string(w->IsShown()) + std::to_string(w->IsEnabled()) +
            std::to_string(w->IsAutoDelete()) + std::to_string(static_cast<int>(w->GetAlignment())) + "\n";
    for (noolith::ui::Window* child : w->GetChildWndList())
        DumpTreeOf(child, depth + 1, text);
}

// More texture descriptions for the controls' pieces.
std::string DumpControlTextures()
{
    std::string xml = "<w><file name=\"ui\\controls\">";
    static const char* const frame[9] = {"_lt", "_t", "_rt", "_l", "_back", "_r", "_lb", "_b", "_rb"};
    for (int i = 0; i < 9; ++i)
        xml += std::string("<texture id=\"frm") + frame[i] + "\" x=\"" + std::to_string(i * 10) + "\" y=\"0\" width=\"" + std::to_string(6 + i % 3) + "\" height=\"" + std::to_string(5 + i / 3) + "\"/>";
    static const char* const others[18][2] = {{"ln_b", "6"}, {"ln_back", "4"}, {"ln_e", "7"}, {"ui_slider_e", "50"}, {"ui_slider_d", "50"}, {"ui_slider_button_e", "12"},
        {"ui_slider_button_d", "12"}, {"ui_cb_listline_b", "4"}, {"ui_cb_listline_back", "4"}, {"ui_cb_listline_e", "4"}, {"ui_cb_linetext_e", "30"}, {"ui_listline_e", "20"},
        {"ui_listline_h", "20"}, {"ui_scroll_btn_up_e", "15"}, {"ui_scroll_btn_down_e", "15"}, {"ui_scroll_back", "15"}, {"ui_scroll_box", "15"}, {"ui_checker_e", "14"}};
    for (int i = 0; i < 18; ++i)
        xml += std::string("<texture id=\"") + others[i][0] + "\" x=\"" + std::to_string(i * 20) + "\" y=\"40\" width=\"" + others[i][1] + "\" height=\"18\"/>";
    return xml + "</file></w>";
}

std::string DumpControlSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const auto pick = [&next](std::uint32_t count) { return next() % count; };
    const auto flag = [&next](const char* name, std::uint32_t oneIn) {
        const std::uint32_t n = next();
        return n % oneIn == 0 ? std::string(" ") + name + "=\"" + ((n >> 5) % 4 == 0 ? "0" : "1") + "\"" : std::string();
    };
    const auto place = [&next](int row) {
        const std::uint32_t n = next();
        return " x=\"" + std::to_string(10 + (n % 3) * 330 + (n >> 4) % 20) + "\" y=\"" + std::to_string(10 + row * 150 + (n >> 9) % 20) + "\" width=\"" + std::to_string(60 + (n >> 13) % 240) +
               "\" height=\"" + std::to_string(16 + (n >> 18) % 110) + "\"";
    };
    static const char* const fonts[4] = {"letterica16", "graffiti22", "nope", ""};
    static const char* const colors[5] = {" color=\"red\"", " r=\"10\" g=\"200\"", " a=\"128\"", " color=\"nope\" b=\"7\"", ""};
    const auto text = [&](const char* tag) {
        const std::uint32_t n = next();
        static const char* const texts[5] = {"st_ok", "st_long", "Hello there", "%c[red]two\\nlines", ""};
        static const char* const aligns[4] = {"", " align=\"c\"", " align=\"r\" vert_align=\"b\"", " vert_align=\"c\" align=\"x\""};
        return std::string("<") + tag + aligns[n % 4] + (fonts[(n >> 2) % 4][0] ? std::string(" font=\"") + fonts[(n >> 2) % 4] + "\"" : std::string()) + colors[(n >> 4) % 5] +
               ((n >> 7) % 3 == 0 ? " complex_mode=\"1\"" : "") + ((n >> 9) % 4 == 0 ? " x=\"3\" y=\"-2\"" : "") + ">" + texts[(n >> 11) % 5] + "</" + tag + ">";
    };
    const auto stateColors = [&] {
        const std::uint32_t n = next();
        if (n % 3 == 0)
            return std::string();
        return std::string("<text_color><e") + colors[(n >> 2) % 5] + "/>" + ((n >> 5) % 2 == 0 ? std::string("<h") + colors[(n >> 6) % 5] + "/>" : std::string()) +
               ((n >> 9) % 2 == 0 ? std::string("<d") + colors[(n >> 10) % 5] + "/><t r=\"1\"/>" : std::string()) + "</text_color>";
    };
    static const char* const kCOLORS[5] = {" color=\"red\"", " r=\"10\" g=\"200\"", " a=\"128\"", " color=\"nope\" b=\"7\"", ""};
    static const char* const kTEXTURES[7] = {"box", "frm", "ln", "slider", "ui\\raw_tex", "btn", ""};
    static const char* const kMODES[8] = {"", "horz", "back", "down", "from_center", "vert_from_center", "vert", "odd"};
    static const char* const kIDS[4] = {"st_ok", "tok_b", "tok_c", "tok_b"};
    static const char* const kTABTEX[3] = {"<texture>btn</texture>", "<texture_e>btn_e</texture_e><texture_h>btn_h</texture_h><texture_t>nothing</texture_t><texture_d></texture_d>", ""};
    static const char* const kFONTS[4] = {"letterica16", "graffiti22", "nope", ""};
    static const char* const kOPTS[2] = {"opt_f", "opt_i"};
    static const char* const kFORMATS[6] = {"", " format=\"%.2f\"", " format=\"%5.1f|\"", " format=\"v=%+.3f%%\"", " format=\"%-7.1fx\"", " format=\"%08.2f\""};
    static const char* const kCHECKTEX[4] = {"<texture>chk</texture>", "<texture></texture>", "", ""};
    static const char* const kMIRRORS[5] = {"", " mirror=\"h\"", " mirror=\"v\"", " mirror=\"b\"", " mirror=\"x\""};
    static const char* const kALIGNMENTS[7] = {"", " alignment=\"c\"", " alignment=\"r\"", " alignment=\"t\"", " alignment=\"b\"", " alignment=\"l\"", " alignment=\"q\""};
    static const char* const kTEXRECT[4] = {" x=\"2\" y=\"3\" width=\"20\" height=\"10\"", " width=\"5\"", "", ""};
    std::string xml;
    xml += "<w>\n";
    xml += "<view";
    xml += place(0);
    xml += flag("right_ident", 3);
    xml += flag("left_ident", 3);
    xml += flag("top_indent", 3);
    xml += flag("bottom_indent", 3);
    xml += " vert_interval=\"";
    xml += std::to_string(0u + pick(5));
    xml += "\"";
    xml += flag("inverse_dir", 5);
    xml += flag("flip_vert", 4);
    xml += flag("always_show_scroll", 2);
    xml += flag("can_select", 2);
    if (pick(3) == 0)
    {
        xml += " scroll_profile=\"other\"";
    }
    xml += ">";
    for (std::uint32_t i1 = 0, count1 = pick(4); i1 < count1; ++i1)
    {
        xml += text("text");
    }
    xml += "</view>\n";
    xml += "<frame";
    xml += place(0);
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<texture";
        xml += kCOLORS[pick(5)];
        xml += ">";
        xml += kTEXTURES[pick(6)];
        xml += "</texture>";
    }
    xml += "</frame>\n";
    xml += "<line";
    xml += place(0);
    xml += flag("vertical", 3);
    xml += flag("stretch", 2);
    xml += ">";
    if (pick(5) != 0)
    {
        xml += "<texture";
        xml += kCOLORS[pick(5)];
        xml += ">";
        xml += kTEXTURES[pick(6)];
        xml += "</texture>";
    }
    if (pick(2) == 0)
    {
        xml += "<title x=\"2\" y=\"1\" width=\"50\" height=\"14\">";
        xml += text("text");
        xml += "</title>";
    }
    xml += "</line>\n";
    xml += "<bar";
    xml += place(1);
    if (pick(4) == 0)
    {
        xml += " horz=\"1\"";
    }
    xml += " mode=\"";
    xml += kMODES[pick(8)];
    xml += "\" min=\"";
    xml += std::to_string(0u + pick(3));
    xml += "\" max=\"";
    xml += std::to_string(0u + pick(12));
    xml += "\" pos=\"";
    xml += std::to_string(0u + pick(10));
    xml += "\"";
    if (pick(3) == 0)
    {
        xml += " inertion=\"0.25\"";
    }
    xml += "><progress";
    if (pick(2) == 0)
    {
        xml += " x=\"2\" y=\"3\" width=\"40\" height=\"10\"";
    }
    xml += flag("stretch", 2);
    xml += "><texture";
    if (pick(3) == 0)
    {
        xml += " x=\"1\" y=\"2\" width=\"30\" height=\"8\"";
    }
    xml += ">";
    xml += kTEXTURES[pick(6)];
    xml += "</texture></progress>";
    if (pick(3) != 0)
    {
        xml += "<background";
        if (pick(2) == 0)
        {
            xml += " x=\"0\" y=\"0\" width=\"44\" height=\"12\"";
        }
        xml += ">";
        if (pick(4) != 0)
        {
            xml += "<texture>box</texture>";
        }
        xml += "</background>";
    }
    if (pick(2) == 0)
    {
        xml += "<min_color";
        xml += kCOLORS[pick(5)];
        xml += "/><middle_color r=\"0\" g=\"255\" b=\"0\"/><max_color";
        xml += kCOLORS[pick(5)];
        xml += "/>";
    }
    xml += "</bar>\n";
    xml += "<tabs";
    xml += place(1);
    xml += flag("radio", 2);
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<options_item entry=\"opt_tok\" group=\"grp\"/>";
    }
    for (std::uint32_t i1 = 0, count1 = pick(5); i1 < count1; ++i1)
    {
        xml += "<button id=\"";
        xml += kIDS[pick(4)];
        xml += "\" x=\"";
        xml += std::to_string(i1 * 62u);
        xml += "\" y=\"0\" width=\"60\" height=\"22\"";
        xml += flag("frame_mode", 4);
        xml += flag("vertical", 4);
        if (pick(5) == 0)
        {
            xml += " accel=\"kSPACE\" accel_ext=\"DIK_F5\" hint=\"st_ok\"";
        }
        xml += ">";
        xml += kTABTEX[pick(3)];
        if (pick(2) == 0)
        {
            xml += "<texture_offset x=\"1\" y=\"2\"/>";
        }
        xml += text("text");
        xml += stateColors();
        if (pick(3) == 0)
        {
            xml += "<sound_h>ui\\hover</sound_h><sound_t>ui\\click</sound_t>";
        }
        xml += "</button>";
    }
    xml += "</tabs>\n";
    xml += "<list";
    xml += place(1);
    xml += " item_height=\"";
    xml += std::to_string(12u + pick(14));
    xml += "\"";
    xml += flag("always_show_scroll", 2);
    xml += flag("can_select", 4);
    xml += ">";
    if (pick(3) != 0)
    {
        xml += "<font font=\"";
        xml += kFONTS[pick(4)];
        xml += "\"";
        xml += kCOLORS[pick(5)];
        xml += "/>";
    }
    xml += "</list>\n";
    xml += "<edit";
    xml += place(2);
    if (pick(3) == 0)
    {
        xml += " max_symb_count=\"";
        xml += std::to_string(3u + pick(9));
        xml += "\"";
    }
    xml += flag("num_only", 5);
    xml += flag("read_only", 7);
    xml += flag("file_name_mode", 4);
    xml += flag("password", 4);
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<texture>ln</texture>";
    }
    if (pick(3) != 0)
    {
        xml += text("text");
    }
    xml += stateColors();
    xml += "</edit>\n";
    xml += "<combo";
    xml += place(2);
    if (pick(2) == 0)
    {
        xml += " list_length=\"";
        xml += std::to_string(0u + pick(7));
        xml += "\"";
    }
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<options_item entry=\"opt_tok\" group=\"grp\"/>";
    }
    if (pick(2) == 0)
    {
        xml += "<list_font font=\"";
        xml += kFONTS[pick(4)];
        xml += "\"";
        xml += kCOLORS[pick(5)];
        xml += "/>";
    }
    xml += stateColors();
    xml += "</combo>\n";
    xml += "<track";
    xml += place(2);
    xml += flag("is_integer", 3);
    xml += flag("invert", 3);
    if (pick(2) == 0)
    {
        xml += " step=\"0.25\"";
    }
    if (pick(2) == 0)
    {
        xml += " min=\"";
        xml += std::to_string(0u + pick(3));
        xml += "\" max=\"";
        xml += std::to_string(0u + pick(6));
        xml += "\"";
    }
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<options_item entry=\"";
        xml += kOPTS[pick(2)];
        xml += "\" group=\"grp\"/>";
    }
    if (pick(3) != 0)
    {
        xml += "<output_wnd x=\"5\" y=\"-16\" width=\"80\" height=\"14\"";
        xml += kFORMATS[pick(6)];
        xml += ">";
        xml += text("text");
        xml += "</output_wnd>";
    }
    xml += "</track>\n";
    xml += "<check";
    xml += place(3);
    xml += ">";
    xml += kCHECKTEX[pick(4)];
    xml += text("text");
    xml += stateColors();
    if (pick(4) != 0)
    {
        xml += "<options_item entry=\"opt_a\" group=\"grp\"/>";
    }
    xml += "</check>\n";
    xml += "<stat";
    xml += place(3);
    xml += kMIRRORS[pick(5)];
    if (pick(4) == 0)
    {
        xml += kALIGNMENTS[pick(7)];
    }
    xml += flag("heading", 4);
    if (pick(5) == 0)
    {
        xml += " heading_angle=\"90\"";
    }
    xml += flag("complex_mode", 3);
    xml += flag("stretch", 2);
    if (pick(4) == 0)
    {
        xml += " hint=\"st_ok\"";
    }
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<texture";
        xml += kTEXRECT[pick(4)];
        if (pick(3) == 0)
        {
            xml += " shader=\"hud\\add\"";
        }
        xml += kCOLORS[pick(5)];
        xml += ">";
        xml += kTEXTURES[pick(7)];
        xml += "</texture>";
    }
    if (pick(3) == 0)
    {
        xml += "<texture_offset x=\"4\" y=\"-1\"/>";
    }
    if (pick(3) != 0)
    {
        xml += text("text");
    }
    if (pick(4) == 0)
    {
        xml += "<window_name>named</window_name>";
    }
    for (std::uint32_t i1 = 0, count1 = pick(3); i1 < count1; ++i1)
    {
        xml += "<auto_static x=\"";
        xml += std::to_string(i1 * 9u);
        xml += "\" y=\"2\" width=\"30\" height=\"12\"><texture>box</texture>";
        xml += text("text");
        xml += "<window_name>ignored</window_name></auto_static>";
    }
    if (pick(4) == 0)
    {
        xml += "<auto_frameline x=\"0\" y=\"20\" width=\"40\" height=\"6\"><texture>ln</texture></auto_frameline>";
    }
    xml += "</stat>\n";
    xml += "<stat";
    xml += place(3);
    xml += kMIRRORS[pick(5)];
    if (pick(4) == 0)
    {
        xml += kALIGNMENTS[pick(7)];
    }
    xml += flag("heading", 4);
    if (pick(5) == 0)
    {
        xml += " heading_angle=\"90\"";
    }
    xml += flag("complex_mode", 3);
    xml += flag("stretch", 2);
    if (pick(4) == 0)
    {
        xml += " hint=\"st_ok\"";
    }
    xml += ">";
    if (pick(4) != 0)
    {
        xml += "<texture";
        xml += kTEXRECT[pick(4)];
        if (pick(3) == 0)
        {
            xml += " shader=\"hud\\add\"";
        }
        xml += kCOLORS[pick(5)];
        xml += ">";
        xml += kTEXTURES[pick(7)];
        xml += "</texture>";
    }
    if (pick(3) == 0)
    {
        xml += "<texture_offset x=\"4\" y=\"-1\"/>";
    }
    if (pick(3) != 0)
    {
        xml += text("text");
    }
    if (pick(4) == 0)
    {
        xml += "<window_name>named</window_name>";
    }
    for (std::uint32_t i1 = 0, count1 = pick(3); i1 < count1; ++i1)
    {
        xml += "<auto_static x=\"";
        xml += std::to_string(i1 * 9u);
        xml += "\" y=\"2\" width=\"30\" height=\"12\"><texture>box</texture>";
        xml += text("text");
        xml += "<window_name>ignored</window_name></auto_static>";
    }
    if (pick(4) == 0)
    {
        xml += "<auto_frameline x=\"0\" y=\"20\" width=\"40\" height=\"6\"><texture>ln</texture></auto_frameline>";
    }
    xml += "</stat>\n";
    xml += "<btn3";
    xml += place(3);
    xml += " accel=\"kRETURN\"><texture>btn</texture>";
    xml += text("text");
    xml += "</btn3>\n<btn";
    xml += place(3);
    if (pick(2) == 0)
    {
        xml += " accel=\"kF5\" hint=\"st_long\"";
    }
    xml += ">";
    xml += text("text");
    xml += "</btn>\n</w>";
    std::string bars;
    if (pick(4) != 0)
    {
        bars += "<w><default height=\"17\"";
        if (pick(3) != 0)
        {
            bars += " height_v=\"16\"";
        }
        bars += "><left_arrow width=\"17\" height=\"17\"><texture>btn</texture></left_arrow><right_arrow width=\"17\" height=\"17\"><texture>btn</texture></right_arrow><up_arrow width=\"16\" height=\"12\"><texture>btn</texture></up_arrow><down_arrow";
        if (pick(2) == 0)
        {
            bars += " width=\"16\" height=\"12\"";
        }
        bars += "><texture>btn</texture></down_arrow><back><texture>ln</texture></back><back_v><texture>ln</texture></back_v><box><texture>box</texture></box><box_v><texture>box</texture></box_v></default></w>";
    }

    std::map<std::string, std::string> more;
    more["configs/ui/controls.xml"] = xml;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    if (!bars.empty())
        more["configs/ui/scroll_bar.xml"] = bars;

    std::string out = "xml " + Crc(xml) + "\n";
    Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    noolith::Console console;
    console.RegisterBool("opt_a", true);
    console.RegisterFloat("opt_f", 0.3f, 0.0f, 2.0f);
    console.RegisterInt("opt_i", 3, 1, 9);
    console.RegisterToken("opt_tok", {{"st_ok", 0}, {"tok_b", 1}, {"tok_c", 5}}, 1);
    ctx.console = &console;
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    ctx.textureSize = [](const std::string& texture) { return texture.rfind("ui\\raw", 0) == 0 ? Vec2(64.0f, 32.0f) : Vec2(0.0f, 0.0f); };

    XmlReader layout;
    out += "layout " + std::to_string(ctx.LoadXml(layout, "controls.xml")) + "\n";
    DumpLogWindow* root = new DumpLogWindow("root");
    root->out = &out;
    root->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    ScrollBar* sbar = new ScrollBar();
    const float sbarLength = static_cast<float>(80 + pick(200));
    const bool sbarHorizontal = pick(4) == 0;
    const bool sbarOther = pick(3) == 0;
    sbar->InitScrollBar(Vec2(980.0f, 20.0f), sbarLength, sbarHorizontal, sbarOther ? "other" : "");
    ScrollBar* hbar = new ScrollBar("hbar");
    const float hbarLength = static_cast<float>(60 + pick(200));
    hbar->InitScrollBar(Vec2(700.0f, 740.0f), hbarLength, true, "default");
    ScrollView* view = new ScrollView();
    FrameWindow* frame = new FrameWindow();
    FrameLine* line = new FrameLine();
    ProgressBar* bar = new ProgressBar();
    TabControl* tabs = new TabControl();
    ListBox* list = new ListBox();
    EditBox* edit = new EditBox();
    ComboBox* combo = new ComboBox();
    TrackBar* track = new TrackBar();
    CheckButton* check = new CheckButton();
    Static* stat0 = new Static("stat0");
    Static* stat1 = new Static("stat1");
    Button3t* btn3 = new Button3t();
    Button* btn = new Button();
    std::vector<Window*> all = {sbar, hbar, view, frame, line, bar, tabs, list, edit, combo, track, check, stat0, stat1, btn3, btn};
    std::string inits;
    inits += std::to_string(XmlInit::InitScrollView(layout, "view", 0, view));
    inits += std::to_string(XmlInit::InitFrameWindow(layout, "frame", 0, frame));
    inits += std::to_string(XmlInit::InitFrameLine(layout, "line", 0, line));
    inits += std::to_string(XmlInit::InitProgressBar(layout, "bar", 0, bar));
    inits += std::to_string(XmlInit::InitTabControl(layout, "tabs", 0, tabs));
    inits += std::to_string(XmlInit::InitListBox(layout, "list", 0, list));
    inits += std::to_string(XmlInit::InitEditBox(layout, "edit", 0, edit));
    inits += std::to_string(XmlInit::InitComboBox(layout, "combo", 0, combo));
    inits += std::to_string(XmlInit::InitTrackBar(layout, "track", 0, track));
    inits += std::to_string(XmlInit::InitCheck(layout, "check", 0, check));
    inits += std::to_string(XmlInit::InitStatic(layout, "stat", 0, stat0));
    inits += std::to_string(XmlInit::InitStatic(layout, "stat", 1, stat1, false, true));
    inits += std::to_string(XmlInit::Init3tButton(layout, "btn3", 0, btn3));
    inits += std::to_string(XmlInit::InitButton(layout, "btn", 0, btn));
    inits += std::to_string(XmlInit::InitStatic(layout, "nowhere", 0, stat1, false));
    inits += std::to_string(XmlInit::InitWindow(layout, "nowhere", 0, stat1));
    inits += std::to_string(XmlInit::InitAlignment(layout, "stat", 1, btn));
    Color fontColor = 0;
    const Font* font = nullptr;
    inits += std::to_string(XmlInit::InitFont(layout, "list:font", 0, fontColor, font));
    out += "inits " + inits + " " + std::to_string(fontColor) + " " + (font ? font->name : std::string("-")) + " " + std::to_string(XmlInit::GetColor(layout, "frame:texture", 0, 0x11223344u)) + " " +
           std::to_string(XmlInit::GetColor(layout, "nowhere", 0, 0x11223344u)) + "\n";
    for (Window* w : all)
    {
        root->AttachChild(w);
        w->SetMessageTarget(root);
    }
    const std::uint32_t listItems = pick(6);
    for (std::uint32_t i = 0; i < listItems; ++i)
        list->AddTextItem("item " + std::to_string(i));
    if (pick(2) == 0)
        ctx.options.SetCurrentValues("grp");
    ctx.options.SaveBackupValues("grp");
    root->callbacks.AddCallback(tabs, TAB_CHANGED, [&out](Window*, void*) { out += "  tab changed\n"; });
    root->callbacks.AddCallback(list, LIST_ITEM_CLICKED, [&out](Window*, void*) { out += "  list clicked\n"; });
    root->callbacks.AddCallback(edit, EDIT_TEXT_COMMIT, [&out](Window*, void*) { out += "  committed\n"; });

    const auto report = [&] {
        root->Update();
        ctx.draw.Clear();
        root->Draw();
        std::string tree;
        DumpTreeOf(root, 0, tree);
        Window* viewSelected = view->GetSelected();
        ListBoxItem* listSelected = list->GetSelectedItem();
        const Vec2 padSize = view->GetPadSize();
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + "\n";
        out += " bars " + std::to_string(sbar->GetScrollPos()) + "/" + std::to_string(sbar->GetMinRange()) + "/" + std::to_string(sbar->GetMaxRange()) + "/" + std::to_string(sbar->GetPageSize()) + " " +
               std::to_string(hbar->GetScrollPos()) + " view " + std::to_string(view->GetCurrentScrollPos()) + " " + std::to_string(view->GetSize()) + " " + Num(padSize.x) + " " + Num(padSize.y) + " " +
               Num(view->GetDesiredChildWidth()) + " " + (viewSelected ? viewSelected->WindowName() : std::string("-")) + std::to_string(view->Empty()) + " bar " + Num(bar->GetProgressPos()) + " tabs " +
               std::to_string(tabs->GetActiveIndex()) + "/" + std::to_string(tabs->GetTabsCount()) + " [" + tabs->GetActiveId() + "] list " + std::to_string(list->GetSelectedIndex()) + "/" + std::to_string(list->GetSize()) +
               " " + std::to_string(list->GetCurrentScrollPos()) + " [" + list->GetSelectedText() + "]" + std::to_string(listSelected ? listSelected->IsSelected() : 2) + " edit [";
        Escape(edit->GetText(), out);
        out += "] combo " + std::to_string(combo->CurrentID()) + " [" + combo->GetText() + "] track " + Num(track->GetFValue()) + " " + std::to_string(track->GetIValue()) + " check " +
               std::to_string(check->GetCheck()) + " options " + std::to_string(ctx.options.IsGroupChanged("grp")) + " [" + console.GetToken("opt_tok") + "] " + Num(console.GetFloat("opt_f")) + " " +
               std::to_string(console.GetInt("opt_i")) + std::to_string(console.GetBool("opt_a")) + "\n";
        if (track->outputWindow)
        {
            out += " shown [";
            Escape(track->outputWindow->GetText(), out);
            out += "]\n";
        }
    };
    std::string tree;
    DumpTreeOf(root, 0, tree);
    out += tree;
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    report();
    static const char* const typed[6] = {"a", "7", "/", "\xD0\x96", "ab", "\x05"};
    static const int diks[6] = {0x0F, 0x1C, 0x0E, 0x01, 0x39, 0x9C};
    for (int step = 0; step < 220; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 20;
        Window* w = all[(n >> 5) % all.size()];
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " " + std::to_string((n >> 5) % all.size()) + "\n";
        if (what < 6)
        {
            const Rect r = w->GetAbsoluteRect();
            float x = r.x1 + r.Width() * static_cast<float>(m % 11) / 10.0f;
            float y = r.y1 + r.Height() * static_cast<float>((m >> 4) % 11) / 10.0f;
            if (what == 5)
            {
                x = static_cast<float>(m % 1024);
                y = static_cast<float>((m >> 11) % 768);
            }
            else if ((m >> 9) % 4 == 0)
                y += static_cast<float>((m >> 12) % 90);
            ctx.cursor.set(x, y);
            const bool handled = root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
            out += " move " + Num(x) + " " + Num(y) + " " + std::to_string(handled) + "\n";
        }
        else if (what < 10)
        {
            const int action = what == 6 || what == 9 ? WINDOW_LBUTTON_DOWN : what == 7 ? WINDOW_LBUTTON_UP : m % 2 == 0 ? WINDOW_MOUSE_WHEEL_UP : WINDOW_MOUSE_WHEEL_DOWN;
            if (action == WINDOW_LBUTTON_DOWN)
                ctx.mouseDown[0] = true;
            if (action == WINDOW_LBUTTON_UP)
                ctx.mouseDown[0] = false;
            const bool handled = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, action);
            out += " mouse " + std::to_string(action) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 10)
        {
            const bool handled = root->OnKeyboardAction(diks[m % 6], (m >> 3) % 5 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED);
            out += " key " + std::to_string(diks[m % 6]) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 11)
        {
            const bool handled = root->OnTextInput(typed[m % 6]);
            out += " typed " + std::to_string(m % 6) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 12)
            ctx.timeMs += m % 600;
        else if (what == 13)
        {
            switch (m % 8)
            {
            case 0: ctx.options.SetCurrentValues("grp"); break;
            case 1: ctx.options.SaveBackupValues("grp"); break;
            case 2: ctx.options.SaveValues("grp"); break;
            case 3: ctx.options.UndoGroup("grp"); break;
            case 4: console.Execute((m >> 3) % 2 == 0 ? "opt_tok tok_c" : "opt_tok st_ok"); break;
            case 5: console.Execute((m >> 3) % 2 == 0 ? "opt_f 1.5" : "opt_i 7"); break;
            case 6: console.Execute("opt_a 0"); break;
            default: ctx.options.SendMessage2Group("grp", "hello"); break;
            }
        }
        else
        {
            const std::uint32_t k = (m >> 6) % 97;
            switch (m % 44)
            {
            case 0: sbar->SetScrollPos(static_cast<int>(k) - 10); break;
            case 1: sbar->SetRange(static_cast<int>(k % 7) - 3, static_cast<int>(k * 5)); break;
            case 2: sbar->TryScrollInc(k % 2 == 0); break;
            case 3: sbar->SetPageSize(static_cast<int>(k % 50)); sbar->SetStepSize(static_cast<int>(1 + k % 9)); break;
            case 4: hbar->SetRange(0, static_cast<int>(k * 3)); hbar->TryScrollDec(false); break;
            case 5: sbar->SetHeight(static_cast<float>(40 + k * 2)); break;
            case 6:
            case 7:
            case 8:
            {
                Static* added = new Static(("added" + std::to_string(step)).c_str());
                added->SetWndSize(Vec2(view->GetDesiredChildWidth(), static_cast<float>(8 + k % 40)));
                added->SetText("Hello");
                if (k % 3 == 0)
                    added->InitTexture("box");
                view->AddWindow(added, true);
                break;
            }
            case 9:
                if (Window* first = view->GetItem(k % 3))
                    view->RemoveWindow(first);
                break;
            case 10: if (k % 4 == 0) view->Clear(); break;
            case 11: view->ScrollToEnd(); break;
            case 12: view->ScrollToBegin(); break;
            case 13:
                if (Window* item = view->GetItem(k % 5))
                    view->ScrollToWindow(item);
                break;
            case 14: view->SetCurrentScrollPos(static_cast<int>(k * 3) - 20); break;
            case 15: view->SetSelected(view->GetItem(k % 4)); break;
            case 16:
                if (Window* item = view->GetItem(k % 4))
                {
                    item->SetHeight(static_cast<float>(5 + k % 60));
                    view->SendMessage(item, CHILD_CHANGED_SIZE);
                }
                break;
            case 17: bar->SetProgressPos(static_cast<float>(k) / 9.0f - 1.0f); break;
            case 18: bar->SetRange(static_cast<float>(k % 5), static_cast<float>(k % 13)); break;
            case 19: tabs->SetActiveTab(kIDS[k % 4]); break;
            case 20: tabs->SetActiveTabByIndex(static_cast<int>(k % 7) - 1); break;
            case 21:
                if (Button3t* button = tabs->GetButtonById(kIDS[k % 4]))
                    out += " tab button " + button->WindowName() + " " + std::to_string(static_cast<int>(button->GetButtonState())) + "\n";
                break;
            case 22:
            case 23:
            {
                ListBoxItem* item = list->AddTextItem("more " + std::to_string(step));
                if (k % 3 == 0)
                    item->AddTextField("field", 30.0f);
                if (k % 5 == 0)
                    item->AddTextField("second", 20.0f);
                break;
            }
            case 24:
                if (ListBoxItem* item = list->GetItemByIndex(static_cast<int>(k % 6) - 1))
                    list->RemoveItem(item);
                break;
            case 25: if (k % 5 == 0) list->RemoveAll(); break;
            case 26: list->SetSelectedIndex(static_cast<int>(k % 8) - 1); break;
            case 27: list->ShowSelectedItem(k % 2 == 0); break;
            case 28:
                if (ListBoxItem* item = list->GetItemByIndex(static_cast<int>(k % 4)))
                {
                    item->SetTextColor(0xFF00FF00u + k);
                    list->ScrollToWindow(item);
                }
                break;
            case 29: edit->SetText(k % 3 == 0 ? "" : k % 3 == 1 ? "typed" : "\xD0\x96\xD1\x8F"); break;
            case 30: edit->CaptureFocus(k % 3 != 0); break;
            case 31: combo->AddItem("entry " + std::to_string(k), static_cast<int>(k % 5)); break;
            case 32: if (k % 4 == 0) combo->ClearList(); break;
            case 33: combo->SetItemIDX(static_cast<int>(k % 6) - 1); break;
            case 34: combo->SetItemToken(static_cast<int>(k % 7)); break;
            case 35: combo->ShowList(k % 3 != 0); break;
            case 36: combo->DisableId(static_cast<int>(k % 6)); break;
            case 37: combo->EnableId(static_cast<int>(k % 6)); combo->SetTextColor(0xFF112233u, 0xFF445566u); break;
            case 38: track->SetFValue(static_cast<float>(k) / 20.0f - 0.5f); break;
            case 39: track->SetIValue(static_cast<int>(k % 12)); break;
            case 40: if (k % 6 == 0) track->SetOptIBounds(static_cast<int>(k % 4), static_cast<int>(k % 11)); else track->SetOptFBounds(0.5f, static_cast<float>(k % 5)); break;
            case 41: w->Show(!w->IsShown()); break;
            case 42: w->Enable(!w->IsEnabled()); break;
            default: line->Title()->SetText("title " + std::to_string(k)); break;
            }
            out += " did " + std::to_string(m % 44) + " " + std::to_string(k) + "\n";
        }
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete root;
    for (Window* w : all)
        delete w;
    return out;
}

// --- the games' layouts through the XML initialisation (Ui/UiXmlInit on real files)

std::string DumpLayouts(const std::string& folder)
{
    using namespace noolith::ui;
    // The converted data of Shadow of Chernobyl keeps its configs in "config"; the workspace's
    // converted data has no font tables, so every font gets a made-up one.
    const std::string configs = ConfigFolderOf(folder);
    const std::string configName = configs.size() > folder.size() ? configs.substr(folder.size() + 1) : std::string("configs");
    const FileSystem disk = DiskFileSystem(folder);
    const auto place = [configName](const std::string& path) { return path.rfind("configs/", 0) == 0 ? configName + path.substr(7) : path; };
    std::string table = "[symbol_coords]\nheight = 16\n";
    for (int c = 32; c < 256; ++c)
        table += std::to_string(c) + " = " + std::to_string((c % 64) * 12) + ", " + std::to_string((c / 64) * 16) + ", " + std::to_string((c % 64) * 12 + 5 + c % 7) + ", 16\n";
    FileSystem fs;
    fs.read = [disk, place, table](const std::string& path, std::string& text) {
        if (path.rfind("textures/", 0) == 0 && path.size() > 4 && path.compare(path.size() - 4, 4, ".ini") == 0)
        {
            text = table;
            return true;
        }
        return disk.read(place(path), text);
    };
    fs.list = [disk, place](const std::string& path, const std::string& mask) { return disk.list(place(path), mask); };
    Context ctx;
    ctx.Load(fs, 1024.0f, 768.0f);
    noolith::Console console;
    ctx.console = &console;
    std::string out;
    std::size_t nodes = 0;
    for (const std::string& name : fs.list("configs/ui", "*.xml"))
    {
        XmlReader xml;
        if (!ctx.LoadXml(xml, name) || !xml.Root())
            continue;
        // Every node under the root, and every node under the first of each name there.
        std::vector<std::pair<std::string, int>> paths;
        std::vector<std::string> seen;
        for (const auto& child : xml.Root()->children)
        {
            if (std::find(seen.begin(), seen.end(), child->name) != seen.end())
                continue;
            seen.push_back(child->name);
            for (int i = 0; i < xml.Root()->ChildCount(child->name); ++i)
                paths.emplace_back(child->name, i);
            std::vector<std::string> under;
            for (const auto& inner : child->children)
            {
                if (std::find(under.begin(), under.end(), inner->name) != under.end())
                    continue;
                under.push_back(inner->name);
                for (int i = 0; i < child->ChildCount(inner->name); ++i)
                    paths.emplace_back(child->name + ":" + inner->name, i);
            }
        }
        out += "file " + name + " " + std::to_string(paths.size()) + "\n";
        for (const auto& [path, index] : paths)
        {
            std::string oks;
            std::string details;
            for (int kind = 0; kind < 15; ++kind)
            {
                Window* w = nullptr;
                bool ok = false;
                switch (kind)
                {
                case 0: { Static* s = new Static(); w = s; ok = XmlInit::InitStatic(xml, path, index, s); break; }
                case 1: { Static* s = new Static(); w = s; ok = XmlInit::InitStatic(xml, path, index, s, false, true); break; }
                case 2: { Button* s = new Button(); w = s; ok = XmlInit::InitButton(xml, path, index, s); break; }
                case 3: { Button3t* s = new Button3t(); w = s; ok = XmlInit::Init3tButton(xml, path, index, s); break; }
                case 4: { CheckButton* s = new CheckButton(); w = s; ok = XmlInit::InitCheck(xml, path, index, s); break; }
                case 5: { FrameWindow* s = new FrameWindow(); w = s; ok = XmlInit::InitFrameWindow(xml, path, index, s); break; }
                case 6: { FrameLine* s = new FrameLine(); w = s; ok = XmlInit::InitFrameLine(xml, path, index, s); break; }
                case 7: { ProgressBar* s = new ProgressBar(); w = s; ok = XmlInit::InitProgressBar(xml, path, index, s); break; }
                case 8: { ScrollView* s = new ScrollView(); w = s; ok = XmlInit::InitScrollView(xml, path, index, s); break; }
                case 9:
                {
                    ListBox* s = new ListBox();
                    w = s;
                    ok = XmlInit::InitListBox(xml, path, index, s);
                    // (A node with <text> children puts statics in the list, which the list box
                    // takes for its items: nothing is selected there.)
                    if (s->GetSize() == 0)
                    {
                        s->AddTextItem("one");
                        s->AddTextItem("st_two")->AddTextField("field", 40.0f);
                        s->SetSelectedIndex(1);
                    }
                    break;
                }
                case 10: { TabControl* s = new TabControl(); w = s; ok = XmlInit::InitTabControl(xml, path, index, s); break; }
                case 11: { EditBox* s = new EditBox(); w = s; ok = XmlInit::InitEditBox(xml, path, index, s); break; }
                case 12:
                {
                    ComboBox* s = new ComboBox();
                    w = s;
                    ok = XmlInit::InitComboBox(xml, path, index, s);
                    s->AddItem("first", 3);
                    s->AddItem("second", 4);
                    s->SetItemToken(4);
                    s->ShowList(true);
                    break;
                }
                case 13: { TrackBar* s = new TrackBar(); w = s; ok = XmlInit::InitTrackBar(xml, path, index, s); s->SetFValue(0.5f); break; }
                default: w = new Window(); ok = XmlInit::InitWindow(xml, path, index, w); break;
                }
                oks += ok ? "1" : "0";
                w->Update();
                ctx.draw.Clear();
                w->Draw();
                details += std::to_string(kind) + " " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + "\n";
                DumpTreeOf(w, 0, details);
                if (kind != 14 && kind != 5 && kind != 6 && kind != 7 && kind != 8 && kind != 9 && kind != 10 && kind != 11 && kind != 12 && kind != 13)
                {
                    Static* s = static_cast<Static*>(w);
                    details += "text [" + s->GetText() + "] " + std::to_string(s->GetTextColor()) + " " + std::to_string(s->GetTextureColor()) + " " + RectText(s->GetTextureRect()) + " " +
                               std::to_string(s->GetStretchTexture()) + " [" + s->GetStaticItem().Texture() + "]\n";
                }
                delete w;
            }
            ++nodes;
            out += " " + path + " " + std::to_string(index) + " " + oks + " " + Crc(details) + "\n";
        }
    }
    out += "nodes " + std::to_string(nodes) + " warnings " + std::to_string(ctx.Warnings().size()) + "\n";
    for (const std::string& w : ctx.Warnings())
    {
        out += " ";
        Escape(w, out);
        out += "\n";
    }
    return out;
}

// --- dialogs, their holder, message boxes and script dialogs (Ui/UiDialog)

struct DumpDialog : noolith::ui::DialogWnd
{
    std::string* out = nullptr;
    bool stops = true, cursor = true, centers = true;
    explicit DumpDialog(const char* name) : noolith::ui::DialogWnd(name) {}
    bool StopAnyMove() const override { return stops; }
    bool NeedCursor() const override { return cursor; }
    bool NeedCenterCursor() const override { return centers; }
    void SendMessage(noolith::ui::Window* sender, int msg, void* data) override
    {
        *out += "  " + WindowName() + " msg " + (sender ? sender->WindowName() : std::string("-")) + " " + std::to_string(msg) + "\n";
        noolith::ui::DialogWnd::SendMessage(sender, msg, data);
    }
};

void DumpHolderState(const char* name, const noolith::ui::DialogHolder& holder, std::string& out)
{
    noolith::ui::DialogWnd* top = holder.TopInputReceiver();
    out += std::string(" ") + name + " " + std::to_string(holder.OpenCount()) + " [" + (top ? top->WindowName() : std::string("-")) + "] " + std::to_string(holder.NeedCursor());
}

std::string DumpUiDialogSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const auto pick = [&next](std::uint32_t count) { return next() % count; };
    static const char* const types[12] = {"ok", "info", "yes_no", "yes_no_cancel", "yes_no_copy", "direct_ip", "ra_login", "password", "quit_windows", "quit_game", "odd", ""};
    static const char* const parts[14] = {"picture", "message_text", "button_ok", "button_yes", "button_no", "button_cancel", "button_copy", "edit_host", "cap_host", "edit_password", "cap_password",
        "edit_user_password", "cap_user_password", "edit_login"};
    std::string boxes = "<w>";
    for (int t = 0; t < 4; ++t)
    {
        const std::uint32_t n = next();
        boxes += "<box" + std::to_string(t) + " type=\"" + types[n % 12] + "\" x=\"" + std::to_string(100 + (n >> 5) % 300) + "\" y=\"" + std::to_string(80 + (n >> 9) % 300) + "\" width=\"400\" height=\"200\"" +
                 ((n >> 14) % 4 == 0 ? " alignment=\"c\"" : "") + "><texture>box</texture>";
        for (int p = 0; p < 14; ++p)
        {
            const std::uint32_t m = next();
            if (m % 4 == 0)
                continue;
            boxes += std::string("<") + parts[p] + " x=\"" + std::to_string(10 + (p % 5) * 75) + "\" y=\"" + std::to_string(20 + (p / 5) * 50) + "\" width=\"70\" height=\"24\">";
            if (p >= 2 && p <= 6)
                boxes += "<texture>btn</texture>";
            if ((m >> 3) % 3 != 0)
                boxes += std::string("<text") + ((m >> 5) % 2 == 0 ? " font=\"graffiti22\"" : "") + ">" + (p == 1 ? "st_long" : "st_ok") + "</text>";
            boxes += std::string("</") + parts[p] + ">";
        }
        boxes += "</box" + std::to_string(t) + ">";
    }
    boxes += "</w>";
    std::map<std::string, std::string> more;
    const bool haveBoxes = pick(9) != 0;
    if (haveBoxes)
        more["configs/ui/message_box.xml"] = boxes;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();

    std::string out = "xml " + Crc(boxes) + " " + std::to_string(haveBoxes) + "\n";
    Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    DialogHolder* holder = new DialogHolder();
    DialogHolder* second = new DialogHolder();
    out += "current " + std::to_string(CurrentDialogHolder() == holder) + "\n";
    DumpLogWindow* log = new DumpLogWindow("log");
    log->out = &out;

    // A plain dialog with two buttons and an edit box.
    DumpDialog* plain = new DumpDialog("plain");
    plain->out = &out;
    plain->SetWndRect(Rect(50.0f, 50.0f, 450.0f, 350.0f));
    const std::uint32_t flags = next();
    plain->stops = flags % 2 == 0;
    plain->cursor = (flags >> 1) % 3 != 0;
    plain->centers = (flags >> 3) % 2 == 0;
    plain->workInPause = (flags >> 4) % 2 == 0;
    Button3t* first = new Button3t("first");
    first->SetWndRect(Rect(10.0f, 10.0f, 110.0f, 40.0f));
    first->InitTexture("btn");
    first->AddAccelerator(0x1C);
    Button3t* other = new Button3t("other");
    other->SetWndRect(Rect(120.0f, 10.0f, 220.0f, 40.0f));
    other->InitTexture("btn");
    other->AddAccelerator(0x100);
    EditBox* edit = new EditBox("edit");
    edit->SetWndRect(Rect(10.0f, 60.0f, 210.0f, 84.0f));
    for (Window* w : {static_cast<Window*>(first), static_cast<Window*>(other), static_cast<Window*>(edit)})
    {
        w->SetAutoDelete(true);
        plain->AttachChild(w);
    }

    // A script dialog with registered controls, callbacks and hooks.
    ScriptWnd* script = new ScriptWnd();
    script->SetWndRect(Rect(300.0f, 200.0f, 800.0f, 600.0f));
    Button3t* a = new Button3t("unnamed");
    a->SetWndRect(Rect(20.0f, 20.0f, 140.0f, 50.0f));
    a->InitTexture("btn");
    a->SetAutoDelete(true);
    script->AttachChild(a);
    script->Register(a, "btn_a");
    CheckButton* check = new CheckButton("chk");
    check->SetWndRect(Rect(20.0f, 60.0f, 140.0f, 80.0f));
    check->InitCheckButton("chk");
    check->SetAutoDelete(true);
    script->AttachChild(check);
    script->Register(check);
    ListBox* list = new ListBox("list");
    list->SetWndRect(Rect(160.0f, 20.0f, 360.0f, 120.0f));
    list->InitScrollView();
    list->SetAutoDelete(true);
    script->AttachChild(list);
    script->Register(list, "list");
    for (int i = 0; i < 4; ++i)
        list->AddTextItem("row " + std::to_string(i));
    MessageBoxEx* boxA = new MessageBoxEx();
    MessageBoxEx* boxB = new MessageBoxEx();
    const std::uint32_t templateA = pick(5);
    const std::uint32_t templateB = pick(5);
    boxA->InitMessageBox("box" + std::to_string(templateA));
    boxB->InitMessageBox("box" + std::to_string(templateB));
    boxA->SetText("st_long");
    boxB->SetText("plain words");
    boxA->SetMessageTarget(log);
    boxB->SetMessageTarget(script);
    boxA->onOk = [&out] { out += "  box a ok\n"; };
    boxA->onNo = [&out] { out += "  box a no\n"; };
    boxB->onOk = [&out, plain] {
        out += "  box b ok\n";
        plain->ShowDialog(true);
    };
    const std::uint32_t hooks = next();
    script->AddCallback("btn_a", BUTTON_CLICKED, [&out, script, boxA] {
        out += "  script clicked " + (script->LastSender() ? script->LastSender()->WindowName() : std::string("-")) + "\n";
        boxA->ShowDialog(true);
    });
    script->AddCallback("chk", BUTTON_CLICKED, [&out, script] {
        out += "  script check\n";
        script->HideDialog();
    });
    script->AddCallback("list", LIST_ITEM_CLICKED, nullptr);
    script->AddCallback("btn_a", BUTTON_CLICKED, [&out] { out += "  never\n"; });
    if (hooks % 2 == 0)
        script->onKeyboard = [&out, script](int dik, int action) {
            out += "  script key " + std::to_string(dik) + " " + std::to_string(action) + "\n";
            return dik == 0x39 ? true : script->OnKeyboardBase(dik, action);
        };
    int updates = 0;
    if ((hooks >> 1) % 2 == 0)
        script->onUpdate = [&updates, script] {
            ++updates;
            script->UpdateBase();
        };
    if ((hooks >> 2) % 2 == 0)
        script->onDispatch = [&out](int cmd, int param) {
            out += "  script dispatch " + std::to_string(cmd) + " " + std::to_string(param) + "\n";
            return cmd > param;
        };
    out += "boxes " + std::to_string(static_cast<int>(boxA->Box()->GetStyle())) + " " + std::to_string(static_cast<int>(boxB->Box()->GetStyle())) + " [" + boxA->GetText() + "] [" + boxB->GetText() + "]\n";
    {
        std::string tree;
        DumpTreeOf(boxA, 0, tree);
        DumpTreeOf(boxB, 0, tree);
        out += tree;
    }
    boxA->Box()->SetHost("10.0.0.1:5445");
    boxA->Box()->SetPassword("secret");
    out += "host [" + boxA->GetHost() + "] [" + boxA->GetPassword() + "] [" + boxB->GetHost() + "]\n";

    DialogWnd* dialogs[4] = {plain, script, boxA, boxB};
    const auto report = [&] {
        holder->OnFrame();
        second->OnFrame();
        ctx.draw.Clear();
        holder->DoRenderDialogs();
        second->DoRenderDialogs();
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw));
        DumpHolderState("holder", *holder, out);
        DumpHolderState("second", *second, out);
        out += " cursor " + std::to_string(ctx.cursorVisible) + " " + Num(ctx.cursor.x) + " " + Num(ctx.cursor.y) + " dialogs";
        for (DialogWnd* d : dialogs)
            out += " " + std::to_string(d->IsShown()) + std::to_string(d->IsEnabled()) + (d->GetHolder() == holder ? "h" : d->GetHolder() == second ? "s" : "-") + std::to_string(holder->IsDialogOpen(d));
        out += " updates " + std::to_string(updates) + " check " + std::to_string(check->GetCheck()) + " list " + std::to_string(list->GetSelectedIndex()) + " edit [";
        Escape(edit->GetText(), out);
        out += "]\n";
    };
    report();
    static const int diks[7] = {0x1C, 0x01, 0x39, 0x0F, 0x9C, 0x0E, 0x11};
    for (int step = 0; step < 160; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 18;
        DialogWnd* d = dialogs[(n >> 5) % 4];
        DialogHolder* h = (n >> 7) % 5 == 0 ? second : holder;
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " " + std::to_string((n >> 5) % 4) + "\n";
        bool taken = false;
        if (what < 3)
            d->ShowDialog(m % 2 == 0);
        else if (what == 3)
            d->HideDialog();
        else if (what == 4)
        {
            if (m % 3 == 0)
                second->StartDialog(d, false);
            else if (m % 3 == 1)
                h->StopDialog(d);
            else
                SetCurrentDialogHolder(m % 2 == 0 ? second : holder);
        }
        else if (what < 9)
        {
            float x = static_cast<float>(m % 1024);
            float y = static_cast<float>((m >> 11) % 768);
            if (what < 8)
            {
                // Onto one of the top dialog's children.
                DialogWnd* top = h->TopInputReceiver();
                if (top && !top->GetChildWndList().empty())
                {
                    const Rect r = top->GetChildWndList()[m % top->GetChildWndList().size()]->GetAbsoluteRect();
                    x = r.x1 + r.Width() * static_cast<float>((m >> 4) % 11) / 10.0f;
                    y = r.y1 + r.Height() * static_cast<float>((m >> 8) % 11) / 10.0f + static_cast<float>((m >> 12) % 3) * 22.0f;
                    if (what == 7)
                    {
                        x = (r.x1 + r.x2) / 2.0f;
                        y = (r.y1 + r.y2) / 2.0f;
                    }
                }
            }
            taken = h->OnMouseMove(x, y);
            if (what == 7)
            {
                // A click: there, seen, pressed and let go.
                h->OnFrame();
                h->OnMouseButton(0, true);
                taken = h->OnMouseButton(0, false);
            }
        }
        else if (what < 12)
            taken = h->OnMouseButton(what == 11 ? static_cast<int>(m % 5) - 1 : 0, what == 9 || (what == 11 && (m >> 3) % 2 == 0));
        else if (what == 12)
            taken = h->OnMouseWheel(m % 2 == 0 ? 1.0f : -1.0f);
        else if (what == 13)
            taken = h->OnKey(diks[m % 7], (m >> 3) % 4 != 0);
        else if (what == 14)
            taken = m % 2 == 0 ? h->OnKeyHold(diks[(m >> 1) % 7]) : h->OnTextInput(m % 4 == 1 ? "x" : "9");
        else if (what == 15)
            ctx.timeMs += m % 500;
        else if (what == 16)
            taken = d->Dispatch(static_cast<int>(m % 7), static_cast<int>((m >> 3) % 7));
        else
        {
            d->Enable(m % 3 != 0);
            taken = d->WorkInPause();
        }
        out += " taken " + std::to_string(taken) + "\n";
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    // (A dialog stopped on a holder that isn't its own stays on its own: off both before it goes.)
    for (DialogWnd* d : dialogs)
    {
        holder->StopDialog(d);
        second->StopDialog(d);
    }
    for (DialogWnd* d : dialogs)
        delete d;
    out += "left " + std::to_string(holder->OpenCount()) + std::to_string(second->OpenCount()) + "\n";
    delete log;
    delete second;
    delete holder;
    return out;
}

std::string DumpMessageBoxes(const std::string& folder)
{
    using namespace noolith::ui;
    const std::string configs = ConfigFolderOf(folder);
    const std::string configName = configs.size() > folder.size() ? configs.substr(folder.size() + 1) : std::string("configs");
    const FileSystem disk = DiskFileSystem(folder);
    const auto place = [configName](const std::string& path) { return path.rfind("configs/", 0) == 0 ? configName + path.substr(7) : path; };
    std::string table = "[symbol_coords]\nheight = 16\n";
    for (int c = 32; c < 256; ++c)
        table += std::to_string(c) + " = " + std::to_string((c % 64) * 12) + ", " + std::to_string((c / 64) * 16) + ", " + std::to_string((c % 64) * 12 + 5 + c % 7) + ", 16\n";
    FileSystem fs;
    fs.read = [disk, place, table](const std::string& path, std::string& text) {
        if (path.rfind("textures/", 0) == 0 && path.size() > 4 && path.compare(path.size() - 4, 4, ".ini") == 0)
        {
            text = table;
            return true;
        }
        return disk.read(place(path), text);
    };
    fs.list = [disk, place](const std::string& path, const std::string& mask) { return disk.list(place(path), mask); };
    std::string out;
    Context ctx;
    ctx.Load(fs, 1024.0f, 768.0f);
    XmlReader xml;
    if (!ctx.LoadXml(xml, "message_box.xml") || !xml.Root())
        return "no message boxes\n";
    DialogHolder holder;
    DumpLogWindow* log = new DumpLogWindow("log");
    log->out = &out;
    std::vector<std::string> names;
    for (const auto& child : xml.Root()->children)
        names.push_back(child->name);
    names.push_back("no_such_box");
    for (const std::string& name : names)
    {
        MessageBoxEx* box = new MessageBoxEx();
        box->SetMessageTarget(log);
        box->onOk = [&out] { out += "  ok\n"; };
        box->onNo = [&out] { out += "  no\n"; };
        box->InitMessageBox(name);
        box->SetText("ui_mm_quit_game_message");
        box->Box()->SetHost("host:1");
        box->Box()->SetPassword("pass");
        out += "box " + name + " " + std::to_string(static_cast<int>(box->Box()->GetStyle())) + " [";
        Escape(box->GetText(), out);
        out += "] [" + box->GetHost() + "] [" + box->GetPassword() + "]\n";
        std::string tree;
        DumpTreeOf(box, 0, tree);
        out += tree;
        for (const int key : {0x1C, 0x01, 0x9C})
        {
            box->ShowDialog(true);
            holder.OnFrame();
            ctx.draw.Clear();
            holder.DoRenderDialogs();
            out += " shown " + std::to_string(box->IsShown()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " cursor " + Num(ctx.cursor.x) + "\n";
            const bool taken = holder.OnKey(key, true);
            out += " key " + std::to_string(key) + " " + std::to_string(taken) + " shown " + std::to_string(box->IsShown()) + " open " + std::to_string(holder.OpenCount()) + "\n";
            box->HideDialog();
        }
        delete box;
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete log;
    return out;
}

// --- the Controls tab's list of keys (Ui/UiKeyBinding)

// A game folder's converted data as the UI reads it: Shadow of Chernobyl's "config" as
// "configs", and a made-up character table for every font (the workspace has none).
noolith::ui::FileSystem DumpGameFiles(const std::string& folder)
{
    using namespace noolith::ui;
    const std::string configs = ConfigFolderOf(folder);
    const std::string configName = configs.size() > folder.size() ? configs.substr(folder.size() + 1) : std::string("configs");
    const FileSystem disk = DiskFileSystem(folder);
    const auto place = [configName](const std::string& path) { return path.rfind("configs/", 0) == 0 ? configName + path.substr(7) : path; };
    std::string table = "[symbol_coords]\nheight = 16\n";
    for (int c = 32; c < 256; ++c)
        table += std::to_string(c) + " = " + std::to_string((c % 64) * 12) + ", " + std::to_string((c / 64) * 16) + ", " + std::to_string((c % 64) * 12 + 5 + c % 7) + ", 16\n";
    FileSystem fs;
    fs.read = [disk, place, table](const std::string& path, std::string& text) {
        if (path.rfind("textures/", 0) == 0 && path.size() > 4 && path.compare(path.size() - 4, 4, ".ini") == 0)
        {
            text = table;
            return true;
        }
        return disk.read(place(path), text);
    };
    fs.list = [disk, place](const std::string& path, const std::string& mask) { return disk.list(place(path), mask); };
    return fs;
}

// The path to the first node of a name under a node ("a:b:name"), or "" if there is none.
bool FindNodePath(const noolith::ui::XmlNode& node, const std::string& name, std::string& path)
{
    for (const auto& child : node.children)
    {
        const std::string here = path.empty() ? child->name : path + ":" + child->name;
        if (child->name == name)
        {
            path = here;
            return true;
        }
        std::string deeper = here;
        if (FindNodePath(*child, name, deeper))
        {
            path = deeper;
            return true;
        }
    }
    return false;
}

void DumpKeyBindingOf(noolith::ui::Context& ctx, const Next& next, std::string& out)
{
    using namespace noolith::ui;
    KeyBindings bindings;
    bindings.Load(ctx.fs);
    XmlReader xml;
    const bool loaded = ctx.LoadXml(xml, "ui_mm_opt.xml");
    std::string path;
    const bool found = xml.Root() && FindNodePath(*xml.Root(), "key_binding", path);
    out += "layout " + std::to_string(loaded) + std::to_string(found) + " [" + path + "]\n";
    DumpLogWindow* root = new DumpLogWindow("root");
    root->out = &out;
    root->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    KeyBinding* list = new KeyBinding();
    list->InitFromXml(xml, path, &bindings);
    root->AttachChild(list);
    ctx.options.SetCurrentValues("key_binding");
    ctx.options.SaveBackupValues("key_binding");
    std::string tree;
    DumpTreeOf(root, 0, tree);
    out += tree;
    const std::vector<EditKeyBind*>& edits = list->Edits();
    const auto report = [&] {
        root->Update();
        ctx.draw.Clear();
        root->Draw();
        std::string state;
        for (EditKeyBind* e : edits)
            state += e->Action() + " " + std::to_string(e->Key()) + " " + e->GetText() + " " + std::to_string(e->IsEditMode()) + " " + std::to_string(e->GetTextColor()) + " " + RectText(e->GetAbsoluteRect()) + "\n";
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " edits " + std::to_string(edits.size()) + " " + Crc(state) + " changed " +
               std::to_string(ctx.options.IsGroupChanged("key_binding")) + " bound " + Crc(bindings.SaveText()) + "\n";
    };
    for (EditKeyBind* e : edits)
        out += " edit " + e->Action() + " " + std::to_string(e->Key()) + " [" + e->GetText() + "]\n";
    report();
    const std::vector<std::pair<std::string, int>>& keys = AllKeys();
    for (int step = 0; step < 150 && !edits.empty(); ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 12;
        EditKeyBind* e = edits[(n >> 5) % edits.size()];
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " " + std::to_string((n >> 5) % edits.size()) + "\n";
        if (what < 3 || what > 9)
        {
            const Rect r = e->GetAbsoluteRect();
            float x = (r.x1 + r.x2) / 2.0f;
            float y = (r.y1 + r.y2) / 2.0f;
            if (what > 9)
            {
                x = static_cast<float>(m % 1024);
                y = static_cast<float>((m >> 11) % 768);
            }
            ctx.cursor.set(x, y);
            const bool handled = root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
            out += " move " + Num(x) + " " + Num(y) + " " + std::to_string(handled) + "\n";
            if (what == 0)
            {
                // A key rebound: seen under the cursor, clicked (long enough after the last click
                // to be one of its own), and another key pressed.
                ctx.timeMs += 300;
                root->Update();
                root->OnMouseAction(x, y, WINDOW_LBUTTON_DOWN);
                const int dik = keys[(m >> 3) % keys.size()].second;
                const bool taken = root->OnKeyboardAction(dik, WINDOW_KEY_PRESSED);
                out += " rebound " + std::to_string(dik) + " " + std::to_string(taken) + " " + std::to_string(e->Key()) + "\n";
            }
        }
        else if (what == 3 || what == 4 || what == 6 || what == 9)
        {
            const int action = what == 3 ? WINDOW_LBUTTON_DOWN : what == 4 ? WINDOW_LBUTTON_UP : what == 6 ? (m % 2 == 0 ? WINDOW_RBUTTON_DOWN : WINDOW_CBUTTON_DOWN) : (m % 2 == 0 ? WINDOW_MOUSE_WHEEL_UP : WINDOW_MOUSE_WHEEL_DOWN);
            if (action == WINDOW_LBUTTON_DOWN)
                ctx.mouseDown[0] = true;
            if (action == WINDOW_LBUTTON_UP)
                ctx.mouseDown[0] = false;
            const bool handled = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, action);
            out += " mouse " + std::to_string(action) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 5)
        {
            const int dik = keys[m % keys.size()].second;
            const bool handled = root->OnKeyboardAction(dik, (m >> 9) % 5 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED);
            out += " key " + std::to_string(dik) + " " + std::to_string(handled) + " " + std::to_string(e->Key()) + std::to_string(e->IsEditMode()) + "\n";
        }
        else if (what == 7)
            ctx.timeMs += m % 300;
        else
        {
            switch (m % 7)
            {
            case 0: ctx.options.SetCurrentValues("key_binding"); break;
            case 1: ctx.options.SaveBackupValues("key_binding"); break;
            case 2: ctx.options.SaveValues("key_binding"); break;
            case 3: ctx.options.UndoGroup("key_binding"); break;
            case 4: bindings.Execute((m >> 3) % 2 == 0 ? "unbind forward" : "bind jump kF9"); list->OnKeyMapChanged(); break;
            case 5: e->OnOptionsMessage((m >> 3) % 3 == 0 ? "nonsense" : (m >> 3) % 3 == 1 ? e->Action() + "=DIK_W" : "other=" + KeyNameFromCode(e->Key())); break;
            default: e->OnFocusLost(); break;
            }
        }
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete root;
    delete list;
}

std::string DumpKeyBindings(const std::string& folder)
{
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpKeyBindingOf(ctx, next, out);
    return out;
}

std::string DumpKeyBindingSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    const std::vector<std::string> binds = noolith::ui::KeyBindings::ActionBindNames();
    const std::vector<std::pair<std::string, int>>& keys = noolith::ui::AllKeys();
    std::map<std::string, std::string> more;
    const std::uint32_t shape = next();
    std::string layout = "<w><tab_controls x=\"100\" y=\"50\" width=\"600\" height=\"500\"><key_binding x=\"10\" y=\"" + std::to_string(20 + shape % 60) + "\" width=\"451\" height=\"" + std::to_string(120 + (shape >> 6) % 200) + "\">";
    layout += "<header_1 x=\"0\" y=\"0\" width=\"200\" height=\"15\"><texture>ln</texture></header_1><header_2 x=\"200\" y=\"0\" width=\"" + std::to_string(80 + (shape >> 14) % 60) + "\" height=\"15\"><texture>ln</texture></header_2>";
    if ((shape >> 20) % 5 != 0)
        layout += "<header_3 x=\"330\" y=\"0\" width=\"100\" height=\"15\"/>";
    layout += "<frame x=\"0\" y=\"15\" width=\"451\" height=\"180\"><texture>frm</texture></frame>";
    const std::uint32_t view = next();
    layout += std::string("<scroll_view x=\"0\" y=\"17\" width=\"449\" height=\"") + std::to_string(80 + view % 180) + "\" always_show_scroll=\"" + (view % 2 == 0 ? "1" : "0") + "\" vert_interval=\"" + std::to_string((view >> 3) % 4) + "\">";
    layout += std::string("<item_group x=\"0\" y=\"0\" width=\"430\" height=\"") + std::to_string(14 + (view >> 6) % 10) + "\"><text font=\"graffiti22\" color=\"red\"/></item_group>";
    if ((view >> 12) % 7 != 0)
        layout += std::string("<item_key x=\"0\" y=\"0\" width=\"430\" height=\"") + std::to_string(12 + (view >> 15) % 12) + "\"><text x=\"10\"/></item_key>";
    layout += "</scroll_view></key_binding></tab_controls></w>";
    if (next() % 11 != 0)
        more["configs/ui/ui_mm_opt.xml"] = layout;
    std::string list = "<keybinding>";
    const std::uint32_t groups = next() % 4;
    for (std::uint32_t g = 0; g < groups; ++g)
    {
        const std::uint32_t count = next() % 6;
        list += g == 2 ? "<group>" : "<group name=\"st_ok\">";
        for (std::uint32_t c = 0; c < count; ++c)
        {
            const std::uint32_t a = next();
            list += std::string("<command id=\"") + (a % 5 == 0 ? "st_long" : "kb_" + std::to_string(a % 30)) + "\" exe=\"" + ((a >> 5) % 9 == 0 ? std::string("made_up") : binds[(a >> 9) % binds.size()]) + "\"/>";
        }
        list += "</group>";
    }
    list += "</keybinding>";
    if (next() % 9 != 0)
        more["configs/ui/ui_keybinding.xml"] = list;
    std::string controls;
    const std::uint32_t lines = next() % 30;
    for (std::uint32_t i = 0; i < lines; ++i)
    {
        const std::uint32_t a = next();
        controls += std::string(a % 4 == 0 ? "bind_sec " : "bind ") + binds[(a >> 3) % binds.size()] + " k" + keys[(a >> 11) % keys.size()].first.substr(4) + "\n";
    }
    more["configs/default_controls.ltx"] = controls;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    if (next() % 2 == 0)
        more["configs/ui/textures_descr/key.xml"] = "<w><file name=\"ui\\keys\"><texture id=\"ui_options_string\" x=\"0\" y=\"0\" width=\"100\" height=\"16\"/></file></w>";
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(layout) + " " + Crc(list) + " " + Crc(controls) + "\n";
    DumpKeyBindingOf(ctx, next, out);
    return out;
}

// --- the inventory's lists (Ui/UiDragDrop, Ui/UiHelper)

struct DumpCellItem : noolith::ui::CellItem
{
    float cond = -1.0f;
    float ConditionValue() const override { return cond; }
};

// Whoever handles the lists (the actor menu): it gets their items' events, and passes none on
// unless told to.
struct DumpListTarget : noolith::ui::Window
{
    std::string* out = nullptr;
    explicit DumpListTarget(const char* name) : noolith::ui::Window(name) {}
    bool passesOn = false;
    void SendMessage(noolith::ui::Window* sender, int msg, void* data) override
    {
        *out += "  msg " + (sender ? sender->WindowName() : std::string("-")) + " " + std::to_string(msg) + "\n";
        if (passesOn)
            noolith::ui::Window::SendMessage(sender, msg, data);
    }
};

// Lists made from nodes of a layout, and made-up doings with a pool of items: put in, taken out,
// dragged from one to another, grouped, the lists cleared, compacted and resized.
void DumpDragDropOf(noolith::ui::Context& ctx, const noolith::ui::XmlReader& xml, const std::vector<std::pair<std::string, int>>& paths, const Next& next, std::string& out, int steps)
{
    using namespace noolith::ui;
    static int numbers[12] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11};
    // The lists' handler takes their events, or (one run in four) is a window that prints them
    // and sends them on to its children, the lists among them.
    const bool passesOn = next() % 4 == 0;
    DumpListTarget* root = new DumpListTarget("root");
    root->out = &out;
    root->passesOn = passesOn;
    root->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    std::vector<DragDropList*> lists;
    std::vector<Static*> extras;
    for (const auto& [path, index] : paths)
    {
        DragDropList* l = XmlInit::CreateDragDropList(xml, path, root, index);
        if (!l)
            continue;
        l->SetWindowName("list" + std::to_string(lists.size()));
        lists.push_back(l);
        const std::uint32_t n = next();
        const Vec2 cell(static_cast<float>(l->CellSize().x), static_cast<float>(l->CellSize().y));
        const Vec2 apart(static_cast<float>(l->CellSize().x + l->CellsSpacing().x), static_cast<float>(l->CellSize().y + l->CellsSpacing().y));
        if (n % 3 == 0)
        {
            Static* h = new Static("highlight");
            h->InitTexture("box");
            h->SetStretchTexture(true);
            h->SetWndPos(Vec2(l->GetAbsoluteRect().x1, l->GetAbsoluteRect().y1));
            h->SetWndSize(cell);
            h->Show((n >> 4) % 2 == 0);
            l->highlighter = h;
            l->highlighterSpacing = apart;
            extras.push_back(h);
        }
        if ((n >> 6) % 3 == 0)
        {
            Static* b = new Static("blocker");
            b->InitTexture("chk_t");
            b->SetStretchTexture(true);
            b->SetWndPos(Vec2(l->GetAbsoluteRect().x1, l->GetAbsoluteRect().y1));
            b->SetWndSize(cell);
            l->blocker = b;
            l->blockerSpacing = apart;
            l->maxCapacity = Vec2i(l->CellsCapacity().x + static_cast<int>((n >> 9) % 3), l->CellsCapacity().y + static_cast<int>((n >> 12) % 2));
            extras.push_back(b);
        }
        out += "list " + path + " " + std::to_string(index) + " " + RectText(l->GetAbsoluteRect()) + " cell " + std::to_string(l->CellSize().x) + "x" + std::to_string(l->CellSize().y) + " sp " +
               std::to_string(l->CellsSpacing().x) + "x" + std::to_string(l->CellsSpacing().y) + " cap " + std::to_string(l->CellsCapacity().x) + "x" + std::to_string(l->CellsCapacity().y) + " flags " +
               std::to_string(l->autoGrow) + std::to_string(l->grouping) + std::to_string(l->customPlacement) + std::to_string(l->verticalPlacement) + std::to_string(l->alwaysShowScroll) +
               std::to_string(l->conditionBar) + std::to_string(l->virtualCells) + std::to_string(l->virtualAlignX) + std::to_string(l->virtualAlignY) + " " + std::to_string(l->backColor) + " " +
               std::to_string(static_cast<int>(l->GetAlignment())) + "\n";
    }
    std::vector<DumpCellItem*> pool(12, nullptr);
    const auto nameOf = [](const Window* w) { return w ? w->WindowName() : std::string("-"); };
    // The list an item is in (its number), -2 for one grouped under an item that is in none, -1
    // for one that is nowhere.
    const auto where = [&](const CellItem* p) {
        for (std::size_t i = 0; i < lists.size(); ++i)
            if (lists[i]->IsOwner(p))
                return static_cast<int>(i);
        for (DumpCellItem* r : pool)
            if (r && r->HasChild(p))
                return -2;
        return -1;
    };
    // An item out of its list with the ones it groups: they are in no list either.
    const auto freed = [](CellItem* item) {
        if (item)
            for (CellItem* c : item->Childs())
                c->SetOwnerList(nullptr);
    };
    const auto itemText = [&](CellItem* c) {
        std::string text = nameOf(c) + " " + RectText(c->GetAbsoluteRect()) + " grid " + std::to_string(c->gridSize.x) + "x" + std::to_string(c->gridSize.y) + " data " +
                           (c->data ? std::to_string(*static_cast<int*>(c->data)) : std::string("-")) + " owner " + nameOf(c->OwnerList()) + " " + std::to_string(c->selected) + std::to_string(c->mark) + " childs";
        for (CellItem* g : c->Childs())
            text += " " + nameOf(g);
        for (Window* w : c->GetChildWndList())
        {
            text += " [" + w->WindowName() + " " + std::to_string(w->IsShown()) + " " + RectText(w->GetWndRect());
            if (w->WindowName() == "Text")
                text += " " + static_cast<Static*>(w)->GetText();
            else
                text += " " + Num(static_cast<ProgressBar*>(w)->GetProgressPos());
            text += "]";
        }
        return text;
    };
    const auto report = [&] {
        root->Update();
        ctx.draw.Clear();
        root->Draw();
        DragDropList::DrawDragItem();
        std::string tree;
        DumpTreeOf(root, 0, tree);
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + " drag " + nameOf(DragDropList::DragItem()) + " " +
               nameOf(DragDropList::DragTarget()) + "\n";
        for (DragDropList* l : lists)
        {
            const Vec2i pick = l->PickCell(ctx.cursor);
            out += " " + nameOf(l) + " cap " + std::to_string(l->CellsCapacity().x) + "x" + std::to_string(l->CellsCapacity().y) + " items " + std::to_string(l->ItemsCount()) + " all " +
                   std::to_string(l->AllItems().size()) + " pick " + std::to_string(pick.x) + "," + std::to_string(pick.y) + "\n";
            for (std::size_t i = 0; i < l->ItemsCount(); ++i)
                out += "  " + itemText(l->GetItemIdx(i)) + "\n";
        }
        for (DumpCellItem* p : pool)
            if (p && where(p) < 0)
                out += "  out " + std::to_string(where(p)) + " " + itemText(p) + "\n";
    };
    const auto drop = [&] {
        CellItem* d = DragDropList::DragItem();
        if (!d)
            return;
        DragDropList* t = DragDropList::DragTarget();
        DragDropList* from = d->OwnerList();
        out += " drop " + nameOf(d) + " " + nameOf(from) + " " + nameOf(t) + "\n";
        if (t && from && t->CanSetItem(d))
        {
            CellItem* taken = from->RemoveItem(d, false);
            DragDropList::EndDrag();
            out += " taken " + nameOf(taken) + "\n";
            if (taken)
                t->SetItem(taken, ctx.cursor);
        }
        else
            DragDropList::EndDrag();
    };
    report();
    for (int step = 0; step < steps && !lists.empty(); ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 16;
        const std::size_t slot = (n >> 4) % pool.size();
        const std::size_t li = (n >> 8) % lists.size();
        DragDropList* l = lists[li];
        DumpCellItem* p = pool[slot];
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " " + std::to_string(slot) + " " + std::to_string(li) + "\n";
        if (what < 3)
        {
            if (!p)
            {
                p = new DumpCellItem();
                p->SetWindowName("item" + std::to_string(slot));
                p->gridSize = Vec2i(1 + static_cast<int>(m % 3), 1 + static_cast<int>((m >> 2) % 2));
                if ((m >> 4) % 4 != 0)
                    p->InitTexture((m >> 6) % 2 != 0 ? "btn_e" : "chk_e");
                if ((m >> 7) % 3 != 0)
                    p->InitDecorations();
                p->cond = (m >> 9) % 4 == 0 ? -1.0f : static_cast<float>((m >> 11) % 11) / 10.0f;
                p->data = &numbers[slot];
                pool[slot] = p;
                out += " made " + itemText(p) + "\n";
            }
            else
            {
                const int at = where(p);
                if (at == -1)
                {
                    out += " can " + std::to_string(l->CanSetItem(p)) + "\n";
                    if (m % 3 == 0)
                    {
                        const Rect r = l->GetAbsoluteRect();
                        l->SetItem(p, Vec2(r.x1 + static_cast<float>((m >> 3) % 300) - 20.0f, r.y1 + static_cast<float>((m >> 12) % 300) - 20.0f));
                    }
                    else
                        l->SetItem(p);
                }
                else if (at >= 0)
                {
                    CellItem* got = lists[static_cast<std::size_t>(at)]->RemoveItem(p, m % 2 == 0);
                    freed(got);
                    out += " removed " + nameOf(got) + "\n";
                }
                else
                {
                    for (DumpCellItem* r : pool)
                        if (r && r->HasChild(p))
                        {
                            CellItem* got = r->PopChild(m % 2 == 0 ? p : nullptr);
                            out += " popped " + nameOf(got) + " from " + nameOf(r) + "\n";
                            break;
                        }
                }
            }
        }
        else if (what == 3)
        {
            float x = static_cast<float>(m % 1024);
            float y = static_cast<float>((m >> 10) % 768);
            if ((n >> 12) % 3 != 0 && l->ItemsCount() > 0)
            {
                const Rect r = l->GetItemIdx((n >> 14) % l->ItemsCount())->GetAbsoluteRect();
                x = (r.x1 + r.x2) / 2.0f;
                y = (r.y1 + r.y2) / 2.0f;
            }
            ctx.cursor.set(x, y);
            const bool handled = root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
            DragDropList::UpdateDrag(lists);
            out += " move " + Num(x) + " " + Num(y) + " " + std::to_string(handled) + "\n";
        }
        else if (what == 4 || what == 5 || what == 7)
        {
            static const int others[4] = {WINDOW_RBUTTON_DOWN, WINDOW_MOUSE_WHEEL_UP, WINDOW_MOUSE_WHEEL_DOWN, WINDOW_LBUTTON_DB_CLICK};
            const int action = what == 4 ? WINDOW_LBUTTON_DOWN : what == 5 ? WINDOW_LBUTTON_UP : others[m % 4];
            if (action == WINDOW_LBUTTON_DOWN)
                ctx.mouseDown[0] = true;
            if (action == WINDOW_LBUTTON_UP)
                ctx.mouseDown[0] = false;
            const bool handled = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, action);
            out += " mouse " + std::to_string(action) + " " + std::to_string(handled) + "\n";
            if (action == WINDOW_LBUTTON_UP)
                drop();
        }
        else if (what == 6)
        {
            // An item dragged: seen under the cursor, the button down on it (long enough after the
            // last click to be one of its own), moved to a list and let go.
            if (l->ItemsCount() > 0)
            {
                const Rect r = l->GetItemIdx((n >> 14) % l->ItemsCount())->GetAbsoluteRect();
                float x = (r.x1 + r.x2) / 2.0f;
                float y = (r.y1 + r.y2) / 2.0f;
                ctx.cursor.set(x, y);
                root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
                ctx.timeMs += 300;
                root->Update();
                ctx.mouseDown[0] = true;
                const bool down = root->OnMouseAction(x, y, WINDOW_LBUTTON_DOWN);
                const Rect to = lists[m % lists.size()]->GetAbsoluteRect();
                x = to.x1 + static_cast<float>((m >> 4) % 200) - 10.0f;
                y = to.y1 + static_cast<float>((m >> 12) % 200) - 10.0f;
                ctx.cursor.set(x, y);
                const bool moved = root->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
                DragDropList::UpdateDrag(lists);
                out += " dragged " + std::to_string(down) + std::to_string(moved) + " " + Num(x) + " " + Num(y) + " " + nameOf(DragDropList::DragItem()) + " " + nameOf(DragDropList::DragTarget()) + "\n";
                ctx.draw.Clear();
                root->Draw();
                DragDropList::DrawDragItem();
                out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + "\n";
                ctx.mouseDown[0] = false;
                const bool up = root->OnMouseAction(x, y, WINDOW_LBUTTON_UP);
                out += " up " + std::to_string(up) + "\n";
                drop();
            }
        }
        else if (what == 8)
            l->Compact();
        else if (what == 9)
        {
            if (m % 3 == 0)
            {
                const bool destroy = (m >> 2) % 2 == 0;
                std::vector<CellItem*> inside = l->AllItems();
                if (destroy)
                    for (DumpCellItem*& r : pool)
                        if (r && std::find(inside.begin(), inside.end(), r) != inside.end())
                            r = nullptr;
                l->ClearAll(destroy);
                if (!destroy)
                    for (CellItem* c : inside)
                        c->SetOwnerList(nullptr);
                out += " cleared " + std::to_string(destroy) + " " + std::to_string(inside.size()) + "\n";
            }
            else
            {
                const Vec2 at(static_cast<float>((m >> 2) % 1024), static_cast<float>((m >> 12) % 768));
                const Vec2i pick = l->PickCell(at);
                out += " pick " + std::to_string(pick.x) + "," + std::to_string(pick.y) + " can " + std::to_string(l->CanSetItem(p)) + " owner " + std::to_string(p ? l->IsOwner(p) : false) + "\n";
            }
        }
        else if (what == 10)
        {
            if ((n >> 12) % 2 == 0)
                switch (m % 5)
                {
                case 0: l->SetCellsCapacity(Vec2i(static_cast<int>((m >> 3) % 8), static_cast<int>((m >> 6) % 7))); break;
                case 1: l->SetStartCellsCapacity(Vec2i(static_cast<int>((m >> 3) % 8), static_cast<int>((m >> 6) % 7))); break;
                case 2: l->SetCellSize(Vec2i(20 + static_cast<int>((m >> 3) % 40), 20 + static_cast<int>((m >> 9) % 40))); break;
                case 3: l->SetCellsSpacing(Vec2i(static_cast<int>((m >> 3) % 4), static_cast<int>((m >> 5) % 4))); break;
                default: l->maxCapacity = Vec2i(static_cast<int>((m >> 3) % 9), static_cast<int>((m >> 7) % 8)); break;
                }
        }
        else if (what == 11)
        {
            const bool on = (m >> 4) % 2 == 0;
            switch (m % 11)
            {
            case 0: l->autoGrow = on; break;
            case 1: l->grouping = on; break;
            case 2: l->customPlacement = on; break;
            case 3: l->verticalPlacement = on; break;
            case 4: l->alwaysShowScroll = on; break;
            case 5: l->conditionBar = on; break;
            case 6: l->virtualCells = on; break;
            case 7:
                l->virtualAlignX = static_cast<int>((m >> 5) % 3);
                l->virtualAlignY = static_cast<int>((m >> 7) % 3);
                break;
            case 8: l->backColor = (m >> 5) % 3 == 0 ? 0x00FFFFFFu : (m >> 5) % 3 == 1 ? 0xFFFFFFFFu : 0x80FF0000u; break;
            case 9:
                if (l->highlighter)
                    l->highlighter->Show(on);
                break;
            default: l->Show(on || (m >> 5) % 2 == 0); break;
            }
        }
        else if (what == 12)
        {
            if (p)
                switch (m % 5)
                {
                case 0: p->selected = !p->selected; break;
                case 1: p->mark = !p->mark; break;
                case 2: p->cond = (m >> 3) % 4 == 0 ? -1.0f : static_cast<float>((m >> 5) % 11) / 10.0f; break;
                case 3: p->SetCountText((m >> 3) % 2 == 0 ? "" : "7/30"); break;
                default: p->UpdateItemText(); break;
                }
        }
        else if (what == 13)
        {
            if (p && where(p) == -1)
            {
                for (DumpCellItem*& r : pool)
                    if (r && p->HasChild(r))
                        r = nullptr;
                out += " destroyed " + nameOf(p) + "\n";
                delete p;
                pool[slot] = nullptr;
            }
        }
        else if (what == 14)
            ctx.timeMs += m % 500;
        else
        {
            switch (m % 5)
            {
            case 0: l->SendMessage(root, SCROLLBAR_VSCROLL); break;
            case 1: l->SendMessage(p, DRAG_DROP_ITEM_DRAG); break;
            case 2: l->SendMessage(p, 77); break;
            case 3: DragDropList::EndDrag(); break;
            default: DragDropList::UpdateDrag(lists); break;
            }
        }
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    DragDropList::EndDrag();
    std::vector<DumpCellItem*> loose;
    for (DumpCellItem* p : pool)
        if (p && where(p) == -1)
            loose.push_back(p);
    delete root;
    for (DumpCellItem* p : loose)
        delete p;
    for (Static* s : extras)
        delete s;
}

std::string DumpDragDrops(const std::string& folder)
{
    using namespace noolith::ui;
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    Context ctx;
    const FileSystem fs = DumpGameFiles(folder);
    ctx.Load(fs, 1024.0f, 768.0f);
    std::string out;
    for (const std::string& name : fs.list("configs/ui", "*.xml"))
    {
        XmlReader xml;
        if (!ctx.LoadXml(xml, name) || !xml.Root())
            continue;
        // Every list under the root, and under the first node of each name there.
        std::vector<std::pair<std::string, int>> paths;
        std::vector<std::string> seen;
        for (const auto& child : xml.Root()->children)
        {
            if (std::find(seen.begin(), seen.end(), child->name) != seen.end())
                continue;
            seen.push_back(child->name);
            for (int i = 0; i < xml.Root()->ChildCount(child->name); ++i)
                if (!xml.ReadAttrib(xml.NavigateToNode(child->name, i), "cell_width").empty())
                    paths.emplace_back(child->name, i);
            std::vector<std::string> under;
            for (const auto& inner : child->children)
            {
                if (std::find(under.begin(), under.end(), inner->name) != under.end())
                    continue;
                under.push_back(inner->name);
                for (int i = 0; i < child->ChildCount(inner->name); ++i)
                    if (!xml.ReadAttrib(xml.NavigateToNode(child->name + ":" + inner->name, i), "cell_width").empty())
                        paths.emplace_back(child->name + ":" + inner->name, i);
            }
        }
        if (paths.empty())
            continue;
        out += "file " + name + " " + std::to_string(paths.size()) + "\n";
        DumpDragDropOf(ctx, xml, paths, next, out, 80);
    }
    return out;
}

std::string DumpDragDropSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t deco = next();
    std::string item = "<w>";
    if (deco % 7 != 0)
        item += "<cell_item_text x=\"" + std::to_string((deco >> 3) % 20) + "\" y=\"2\" width=\"30\" height=\"16\"><text font=\"letterica16\" color=\"red\"/></cell_item_text>";
    if ((deco >> 8) % 5 != 0)
    {
        const std::string tag = (deco >> 11) % 3 == 0 ? "condition_progess_bar" : "condition_progress_bar";
        item += "<" + tag + " x=\"0\" y=\"0\" width=\"" + std::to_string(20 + (deco >> 13) % 30) + "\" height=\"" + std::to_string(3 + (deco >> 18) % 5) +
                "\" horz=\"1\" min=\"0\" max=\"1\" pos=\"0\"><progress><texture>slider</texture></progress></" + tag + ">";
    }
    item += "</w>";
    if ((deco >> 21) % 6 != 0)
        more["configs/ui/actor_menu_item.xml"] = item;
    std::string layout = "<w>";
    const std::uint32_t count = 1 + next() % 3;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const std::uint32_t a = next();
        const std::uint32_t b = next();
        const std::uint32_t c = next();
        layout += "<dragdrop x=\"" + std::to_string(20 + i * 330 + a % 40) + "\" y=\"" + std::to_string(30 + (a >> 6) % 200) + "\" width=\"" + std::to_string(100 + (a >> 14) % 220) + "\" height=\"" +
                  std::to_string(60 + (a >> 19) % 300) + "\"";
        layout += " cell_width=\"" + std::to_string(b % 13 == 0 ? 0 : 20 + b % 40) + "\" cell_height=\"" + std::to_string(20 + (b >> 6) % 40) + "\" cell_sp_x=\"" + std::to_string((b >> 12) % 4) +
                  "\" cell_sp_y=\"" + std::to_string((b >> 14) % 4) + "\" cols_num=\"" + std::to_string((b >> 16) % 8) + "\" rows_num=\"" + std::to_string((b >> 19) % 7) + "\"";
        if (c % 2 == 0)
            layout += " unlimited=\"1\"";
        if ((c >> 1) % 2 == 0)
            layout += " group_similar=\"1\"";
        if ((c >> 2) % 4 == 0)
            layout += " custom_placement=\"0\"";
        if ((c >> 4) % 4 == 0)
            layout += " vertical_placement=\"1\"";
        if ((c >> 6) % 3 == 0)
            layout += " always_show_scroll=\"1\"";
        if ((c >> 8) % 2 == 0)
            layout += " condition_progress_bar=\"1\"";
        if ((c >> 9) % 5 == 0)
            layout += std::string(" virtual_cells=\"1\" vc_vert_align=\"") + ((c >> 12) % 3 == 0 ? "c" : (c >> 12) % 3 == 1 ? "b" : "t") + "\" vc_horiz_align=\"" +
                      ((c >> 14) % 3 == 0 ? "c" : (c >> 14) % 3 == 1 ? "r" : "l") + "\"";
        if ((c >> 16) % 4 == 0)
            layout += (c >> 18) % 2 == 0 ? " color=\"green\"" : " a=\"0\" r=\"200\"";
        if ((c >> 19) % 5 == 0)
            layout += " alignment=\"c\"";
        layout += "/>";
    }
    const std::uint32_t others = next();
    if ((others >> 0) % 4 != 0)
        layout += "<wnd x=\"1\" y=\"2\" width=\"30\" height=\"40\"/>";
    if ((others >> 2) % 4 != 0)
        layout += "<st x=\"5\" y=\"6\" width=\"80\" height=\"20\"><texture>btn_e</texture><text>st_ok</text></st>";
    if ((others >> 4) % 4 != 0)
        layout += "<bar x=\"7\" y=\"50\" width=\"90\" height=\"8\"><progress><texture>slider</texture></progress></bar>";
    if ((others >> 6) % 4 != 0)
        layout += "<btn x=\"9\" y=\"70\" width=\"40\" height=\"20\"><texture>btn</texture><text>st_ok</text></btn>";
    if ((others >> 8) % 4 != 0)
        layout += "<chk x=\"60\" y=\"70\" width=\"16\" height=\"16\"><texture>chk</texture></chk>";
    if ((others >> 10) % 4 != 0)
        layout += "<frame x=\"100\" y=\"10\" width=\"120\" height=\"90\"><texture>frm</texture></frame>";
    if ((others >> 12) % 4 != 0)
        layout += "<line x=\"100\" y=\"110\" width=\"120\" height=\"6\"><texture>ln</texture></line>";
    if ((others >> 14) % 4 != 0)
        layout += "<view x=\"230\" y=\"10\" width=\"150\" height=\"200\"/>";
    layout += "</w>";
    more["configs/ui/dd.xml"] = layout;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    if (next() % 3 == 0)
        ctx.textureSize = [](const std::string& texture) { return texture == "ui\\ui_grid" ? Vec2(128.0f, 32.0f) : Vec2(); };
    std::string out = "files " + Crc(item) + " " + Crc(layout) + "\n";
    XmlReader xml;
    out += "loaded " + std::to_string(ctx.LoadXml(xml, "dd.xml")) + "\n";
    // UIHelper's makers over the same layout, some attached to a window and some to none.
    {
        const std::uint32_t par = next();
        Window* holder = new Window("holder");
        holder->SetWndRect(Rect(10.0f, 10.0f, 500.0f, 400.0f));
        std::vector<Window*> made;
        std::vector<Window*> orphans;
        made.push_back(XmlInit::CreateWindow(xml, "wnd", (par >> 0) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateStatic(xml, "st", (par >> 2) % 4 == 0 ? nullptr : holder, 1));
        made.push_back(XmlInit::CreateTextWnd(xml, "st", (par >> 4) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateProgressBar(xml, "bar", (par >> 6) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::Create3tButton(xml, "btn", (par >> 8) % 4 == 0 ? nullptr : holder, 1));
        made.push_back(XmlInit::CreateCheck(xml, "chk", (par >> 10) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateFrameWindow(xml, "frame", (par >> 12) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateFrameLine(xml, "line", (par >> 14) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateScrollView(xml, "view", (par >> 16) % 4 == 0 ? nullptr : holder));
        made.push_back(XmlInit::CreateStatic(xml, "st", (par >> 18) % 4 == 0 ? nullptr : holder, 1));
        for (std::size_t i = 0; i < made.size(); ++i)
        {
            out += "helper " + std::to_string(i) + " " + (made[i] ? made[i]->WindowName() + " " + std::to_string(made[i]->IsAutoDelete()) : std::string("-")) + "\n";
            if (made[i] && !made[i]->GetParent())
                orphans.push_back(made[i]);
        }
        std::string tree;
        DumpTreeOf(holder, 0, tree);
        for (Window* w : orphans)
            DumpTreeOf(w, 0, tree);
        out += tree;
        for (Window* w : orphans)
            delete w;
        delete holder;
    }
    std::vector<std::pair<std::string, int>> paths;
    for (std::uint32_t i = 0; i < count + 1; ++i)
        paths.emplace_back("dragdrop", static_cast<int>(i));
    DumpDragDropOf(ctx, xml, paths, next, out, 200);
    return out;
}

// --- the HUD's message list (Ui/UiMessages)

// The list made from the context's files, then made-up news added and time passing.
void DumpMessagesOf(noolith::ui::Context& ctx, const Next& next, std::string& out, int steps)
{
    using namespace noolith::ui;
    static const char* const captions[6] = {"st_ok", "Sidorovich", "st_long", "", "general_pda", "ui_st_news"};
    static const char* const texts[6] = {"st_long", "Come and see me.", "st_ok", "", "A message that is long enough to need more than the one line an item starts with, so the item grows", "ui_inv_weight"};
    static const char* const textures[4] = {"", "btn_e", "ui\\ui_icons_npc", "slider"};
    MessagesWnd* wnd = new MessagesWnd();
    const bool ok = wnd->Init();
    std::string tree;
    DumpTreeOf(wnd, 0, tree);
    out += "init " + std::to_string(ok) + "\n" + tree;
    for (int step = 0; step < steps; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 4;
        if (what < 2)
        {
            noolith::game::GameNews news;
            news.caption = captions[(n >> 2) % 6];
            news.text = texts[(n >> 6) % 6];
            news.texture = textures[(n >> 10) % 4];
            if ((n >> 13) % 3 == 0)
            {
                news.textureRect[0] = static_cast<float>(m % 100);
                news.textureRect[1] = static_cast<float>((m >> 7) % 100);
                news.textureRect[2] = news.textureRect[0] + static_cast<float>((m >> 14) % 80);
                news.textureRect[3] = news.textureRect[1] + static_cast<float>((m >> 19) % 30);
            }
            news.showTime = m % 5 == 0 ? -5 : static_cast<int>((m >> 3) % 4000);
            news.receiveTime = static_cast<std::uint64_t>(m) * 977u + n;
            wnd->AddNews(news);
        }
        else if (what == 2)
            ctx.timeMs += m % 3000;
        wnd->Update();
        ctx.draw.Clear();
        wnd->Draw();
        tree.clear();
        DumpTreeOf(wnd, 0, tree);
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " count " + std::to_string(wnd->Count()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " +
               std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + "\n";
    }
    tree.clear();
    DumpTreeOf(wnd, 0, tree);
    out += tree;
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete wnd;
}

std::string DumpMessagesWnds(const std::string& folder)
{
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpMessagesOf(ctx, next, out, 120);
    return out;
}

std::string DumpMessagesSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t a = next();
    std::string window = "<w>";
    if (a % 9 != 0)
        window += "<sp_log_list x=\"" + std::to_string(10 + (a >> 4) % 100) + "\" y=\"" + std::to_string(200 + (a >> 11) % 200) + "\" width=\"" + std::to_string(200 + (a >> 15) % 200) + "\" height=\"" +
                  std::to_string(60 + (a >> 19) % 200) + "\" always_show_scroll=\"" + ((a >> 3) % 2 == 0 ? "1" : "0") + "\"/>";
    window += "</w>";
    if (next() % 9 != 0)
        more["configs/ui/messages_window.xml"] = window;
    const std::uint32_t b = next();
    const std::uint32_t c = next();
    std::string item = "<w>";
    if (b % 5 != 0)
        item += std::string("<icon_static x=\"0\" y=\"0\" width=\"") + std::to_string(20 + (b >> 3) % 40) + "\" height=\"" + std::to_string(20 + (b >> 9) % 30) + "\" stretch=\"1\">" +
                ((b >> 14) % 3 != 0 ? "<texture>chk_e</texture>" : "") + "</icon_static>";
    if ((b >> 16) % 5 != 0)
        item += "<time_static x=\"" + std::to_string(50 + (b >> 19) % 20) + "\" y=\"0\" width=\"40\" height=\"16\"><text font=\"letterica16\" color=\"green\"/></time_static>";
    if (c % 5 != 0)
        item += "<caption_static x=\"100\" y=\"" + std::to_string((c >> 3) % 4) + "\" width=\"150\" height=\"16\"><text font=\"graffiti22\"/></caption_static>";
    if ((c >> 5) % 6 != 0)
        item += std::string("<") + ((c >> 8) % 3 == 0 ? "text_static" : "msg_static") + " x=\"50\" y=\"" + std::to_string(16 + (c >> 10) % 8) + "\" width=\"" + std::to_string(80 + (c >> 13) % 200) +
                "\" height=\"16\" complex_mode=\"" + ((c >> 21) % 4 == 0 ? "0" : "1") + "\"><text font=\"letterica16\" complex_mode=\"" + ((c >> 21) % 4 == 0 ? "0" : "1") + "\"/></" +
                ((c >> 8) % 3 == 0 ? "text_static" : "msg_static") + ">";
    if ((c >> 19) % 3 == 0)
        item += "<name_static x=\"0\" y=\"40\" width=\"50\" height=\"16\"><text>st_ok</text></name_static>";
    item += "</w>";
    if (next() % 11 != 0)
        more["configs/ui/maingame_pda_msg.xml"] = item;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(window) + " " + Crc(item) + "\n";
    DumpMessagesOf(ctx, next, out, 150);
    return out;
}

// --- the HUD (Ui/UiHud)

// The HUD made from the context's maingame.xml over an actor of the game, then made-up doings:
// items taken, put in hands and used, the actor's condition changed, time passing, the weapon
// worked, things looked at.
void DumpMainHudOf(noolith::ui::Context& ctx, const noolith::Ini& system, const std::function<bool(const std::string&, std::string&)>& readConfig, const Next& next, std::string& out, int steps)
{
    using namespace noolith::game;
    using noolith::ui::Hud;
    ItemCatalogue catalogue(&system);
    std::vector<std::string> pool, ammoPool;
    for (const auto& section : system.Sections())
        if (const ItemInfo* info = catalogue.Get(section->name))
        {
            pool.push_back(section->name);
            if (info->kind == ItemKind::Ammo)
                ammoPool.push_back(section->name);
        }
    Actor actor;
    actor.NewGame(catalogue, readConfig);
    Hud* hud = new Hud();
    const bool ok = hud->Init();
    hud->SetActor(&actor);
    std::string tree;
    DumpTreeOf(hud, 0, tree);
    out += "init " + std::to_string(ok) + " pool " + std::to_string(pool.size()) + " items " + std::to_string(actor.inventory.All().size()) + "\n" + tree;
    const auto report = [&] {
        hud->Update();
        ctx.draw.Clear();
        hud->Draw();
        tree.clear();
        DumpTreeOf(hud, 0, tree);
        const Item* active = actor.ActiveItem();
        std::string inventory;
        for (const Item* i : actor.inventory.All())
            inventory += std::to_string(i->id) + " " + i->section + " " + std::to_string(static_cast<int>(i->place)) + " " + std::to_string(i->slot) + " " + std::to_string(i->ammo) + " " +
                         std::to_string(i->ammoType) + " " + std::to_string(i->portions) + " " + Num(i->condition) + "\n";
        out += " inventory " + std::to_string(actor.inventory.All().size()) + " " + Crc(inventory) + "\n";
        out += " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + " active " + std::to_string(active ? active->id : 0) + " " +
               std::to_string(actor.condition.IsDead()) + std::to_string(actor.weapon.Params() != nullptr) + std::to_string(actor.weapon.Zoomed()) + " " + Num(actor.weapon.CurrentDispersion()) + "\n";
    };
    report();
    static const char* const tips[5] = {"", "character_use", "st_ok", "inventory_item_use", ""};
    const float eye[3] = {0.0f, 1.6f, 0.0f}, forward[3] = {0.0f, 0.0f, 1.0f};
    float time = 0.0f;
    for (int step = 0; step < steps; ++step)
    {
        const std::uint32_t what = next() % 14;
        const std::uint32_t pick = next();
        const std::uint32_t r = next();
        const std::vector<Item*> all = actor.inventory.All();
        Item* item = all.empty() ? nullptr : all[pick % all.size()];
        const std::string section = pool.empty() ? std::string() : pool[r % pool.size()];
        out += "step " + std::to_string(step) + " " + std::to_string(what);
        if (actor.condition.IsDead() && pick % 4 == 0)
        {
            actor.condition.health = 0.5f;
            out += " revived";
        }
        if (what == 0)
        {
            // (Few boxes of a kind: which of two boxes as full gives its rounds first is
            // std::sort's business past sixteen of them.)
            const ItemInfo* info = pool.empty() ? nullptr : catalogue.Get(section);
            int same = 0;
            for (const Item* i : all)
                same += i->section == section ? 1 : 0;
            if (info && (info->kind != ItemKind::Ammo || same < 4) && all.size() < 40)
            {
                Item* added = actor.inventory.Add(section, (pick & 1) != 0);
                out += " add " + std::to_string(added ? added->id : 0);
            }
        }
        else if (what == 1)
        {
            if (item && item->info)
                out += " slot " + std::to_string(actor.inventory.ToSlot(item, item->info->slot));
        }
        else if (what == 2)
        {
            actor.SelectSlot(static_cast<int>(r % 14));
            const Item* active = actor.ActiveItem();
            out += " select " + std::to_string(active ? active->id : 0);
        }
        else if (what == 3)
            out += " use " + std::to_string(actor.Use(item));
        else if (what == 4)
        {
            ActorCondition& c = actor.condition;
            c.health = static_cast<float>(r % 101) / 100.0f;
            c.power = static_cast<float>((r >> 7) % 101) / 100.0f;
            c.satiety = static_cast<float>((r >> 14) % 101) / 100.0f;
            c.bleeding = pick % 5 == 0 ? 0.0f : static_cast<float>((pick >> 3) % 100) / 100.0f;
            c.radiation = (pick >> 10) % 4 == 0 ? 0.0f : static_cast<float>((pick >> 12) % 100) / 100.0f;
        }
        else if (what == 5)
        {
            if (item)
                item->condition = static_cast<float>(r % 101) / 100.0f;
        }
        else if (what == 6)
        {
            Motion motion;
            const float real = static_cast<float>(r % 300) * 0.01f;
            actor.Update(real * static_cast<float>(1 + (pick >> 4) % 10), real, motion);
            out += " time";
        }
        else if (what == 7)
        {
            if (!actor.ActiveItem())
                actor.SelectSlot(2 + static_cast<int>((r >> 4) % 2));
            actor.weapon.SetTrigger((pick & 1) != 0);
            ShooterState shooter;
            shooter.velocity = static_cast<float>(r % 60) * 0.1f;
            shooter.crouch = (pick & 2) != 0;
            shooter.aiming = (pick & 4) != 0;
            time += 0.05f;
            const Weapon::Frame frame = actor.UpdateWeapon(0.05f, eye, forward, shooter, (pick & 24) != 0, time);
            actor.weapon.SetZoomed((pick & 96) == 96);
            out += " shots " + std::to_string(frame.shots.size());
        }
        else if (what == 8)
            hud->SetPickupItem(pick % 4 == 0 || pool.empty() ? nullptr : catalogue.Get(section));
        else if (what == 9)
        {
            hud->SetUseTip(tips[r % 5]);
            out += " tip " + hud->UseTip();
        }
        else if (what == 10)
            actor.quickSlots[pick % 4] = r % 5 == 0 || pool.empty() ? std::string() : item && r % 2 != 0 ? item->section : section;
        else if (what == 11)
        {
            ctx.viewFov = 5.0f + static_cast<float>(r % 180);
            if (pick % 7 == 0)
                ctx.widescreen = !ctx.widescreen;
        }
        else if (what == 12)
        {
            if (!ammoPool.empty())
            {
                const std::string& ammo = ammoPool[r % ammoPool.size()];
                int same = 0;
                for (const Item* i : all)
                    same += i->section == ammo ? 1 : 0;
                if (same < 4)
                    actor.inventory.AddAmmo(ammo, static_cast<int>(pick % 40));
            }
        }
        else
        {
            out += " start " + std::to_string(actor.StartReload());
            actor.FinishReload();
        }
        out += "\n";
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete hud;
}

std::string DumpMainHuds(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    const auto readConfig = [&configs](const std::string& path, std::string& text) {
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + path), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpMainHudOf(ctx, system, readConfig, next, out, 150);
    return out;
}

std::string DumpMainHudSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t b0 = next();
    const std::uint32_t b1 = next();
    const std::uint32_t b2 = next();
    const std::uint32_t b3 = next();
    std::string layout = "<w>";
    if ((b0 >> 0) % 4 != 0)
        layout += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    if ((b0 >> 2) % 4 != 0)
        layout += "<indicator_starvation x=\"20\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 4) % 4 != 0)
        layout += "<indicator_helmet_broken x=\"60\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 6) % 4 != 0)
        layout += "<indicator_outfit_broken x=\"100\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 8) % 4 != 0)
        layout += "<indicator_weapon_broken x=\"140\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 10) % 4 != 0)
        layout += "<indicator_overweight x=\"180\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 12) % 4 != 0)
        layout += "<indicator_radiation x=\"220\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 14) % 4 != 0)
        layout += "<indicator_bleeding x=\"260\" y=\"500\" width=\"32\" height=\"32\"/>";
    if ((b0 >> 16) % 4 != 0)
        layout += "<indicator_booster_psy x=\"20\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_psy>";
    if ((b0 >> 18) % 4 != 0)
        layout += "<indicator_booster_radia x=\"50\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_radia>";
    if ((b1 >> 0) % 4 != 0)
        layout += "<indicator_booster_chem x=\"80\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_chem>";
    if ((b1 >> 2) % 4 != 0)
        layout += "<indicator_booster_wound x=\"110\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_wound>";
    if ((b1 >> 4) % 4 != 0)
        layout += "<indicator_booster_weight x=\"140\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_weight>";
    if ((b1 >> 6) % 4 != 0)
        layout += "<indicator_booster_health x=\"170\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_health>";
    if ((b1 >> 8) % 4 != 0)
        layout += "<indicator_booster_power x=\"200\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_power>";
    if ((b1 >> 10) % 4 != 0)
        layout += "<indicator_booster_rad x=\"230\" y=\"540\" width=\"24\" height=\"24\"><texture>chk_e</texture></indicator_booster_rad>";
    if ((b1 >> 12) % 4 != 0)
        layout += "<quick_slot0 x=\"300\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot0>";
    if ((b1 >> 14) % 4 != 0)
        layout += "<quick_slot0_text x=\"300\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot0_text>";
    if ((b1 >> 16) % 4 != 0)
        layout += "<quick_slot1 x=\"360\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot1>";
    if ((b1 >> 18) % 4 != 0)
        layout += "<quick_slot1_text x=\"360\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot1_text>";
    if ((b2 >> 0) % 4 != 0)
        layout += "<quick_slot2 x=\"420\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot2>";
    if ((b2 >> 2) % 4 != 0)
        layout += "<quick_slot2_text x=\"420\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot2_text>";
    if ((b2 >> 4) % 4 != 0)
        layout += "<quick_slot3 x=\"480\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"><text font=\"letterica16\"/></counter></quick_slot3>";
    if ((b2 >> 6) % 4 != 0)
        layout += "<quick_slot3_text x=\"480\" y=\"745\" width=\"40\" height=\"14\"><text font=\"letterica16\" align=\"c\"/></quick_slot3_text>";
    if ((b2 >> 8) % 4 != 0)
        layout += "<pick_up_item x=\"437\" y=\"400\" width=\"150\" height=\"100\"/>";
    if ((b2 >> 10) % 4 != 0)
        layout += "<quick_info x=\"1\" y=\"650\" width=\"1022\" height=\"40\"><text font=\"graffiti22\" align=\"c\"/></quick_info>";
    if ((b2 >> 12) % 4 != 0)
    {
        layout += "<hud_states x=\"800\" y=\"600\" width=\"220\" height=\"160\">";
        if ((b2 >> 14) % 4 != 0)
            layout += "<back x=\"0\" y=\"0\" width=\"220\" height=\"160\"><texture>box</texture></back>";
        if ((b2 >> 16) % 4 != 0)
            layout += "<progress_bar_health x=\"10\" y=\"10\" width=\"150\" height=\"10\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>slider</texture></progress></progress_bar_health>";
        if ((b2 >> 18) % 4 != 0)
            layout += "<progress_bar_stamina x=\"10\" y=\"25\" width=\"150\" height=\"6\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>ui_slider_e</texture></progress></progress_bar_stamina>";
        if ((b3 >> 0) % 4 != 0)
            layout += "<static_cur_ammo x=\"10\" y=\"50\" width=\"40\" height=\"22\"><text font=\"graffiti22\" align=\"r\"/></static_cur_ammo>";
        if ((b3 >> 2) % 4 != 0)
            layout += "<static_fmj_ammo x=\"60\" y=\"50\" width=\"40\" height=\"16\"><text font=\"letterica16\"/></static_fmj_ammo>";
        if ((b3 >> 4) % 4 != 0)
            layout += "<static_ap_ammo x=\"60\" y=\"70\" width=\"40\" height=\"16\"><text font=\"letterica16\"/></static_ap_ammo>";
        if ((b3 >> 6) % 4 != 0)
            layout += "<static_grenade x=\"110\" y=\"50\" width=\"30\" height=\"16\"><text font=\"letterica16\"/></static_grenade>";
        if ((b3 >> 8) % 4 != 0)
            layout += "<static_wpn_icon x=\"150\" y=\"40\" width=\"60\" height=\"40\"/>";
        if ((b3 >> 10) % 4 != 0)
            layout += "<static_fire_mode x=\"10\" y=\"80\" width=\"30\" height=\"16\"><text font=\"letterica16\"/></static_fire_mode>";
        layout += "</hud_states>";
    }
    layout += "</w>";
    if (next() % 13 != 0)
        more["configs/ui/maingame.xml"] = layout;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    more["configs/text/eng/q.xml"] = "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"quick_use_str_2\"><text>F2</text></string>"
        "<string id=\"quick_use_str_3\"><text>LongName</text></string><string id=\"character_use\"><text>Speak (F)</text></string>"
        "<string id=\"inventory_item_use\"><text>Take</text></string></string_table>";
    // A small game: food, ammunition, two guns, grenades, an outfit, a helmet and a knife.
    const std::uint32_t g = next();
    const std::uint32_t h = next();
    std::string text = "[inventory]\nmax_belt = 5\nmax_weight = " + std::to_string(20 + g % 40) + "\n[actor]\nmoney = 100\n";
    if (g % 5 != 0)
    {
        text += "[hud_cursor]\n";
        if ((g >> 3) % 4 != 0)
            text += "cross_length = 0.0" + std::to_string(10 + (g >> 5) % 30) + "\n";
        if ((g >> 10) % 4 != 0)
            text += "min_radius = 0.00" + std::to_string((g >> 12) % 10) + "\n";
        if ((g >> 16) % 4 != 0)
            text += "max_radius = 0." + std::to_string(1 + (g >> 18) % 9) + "\n";
        if ((g >> 21) % 4 != 0)
            text += (g >> 21) % 4 == 1 ? "cross_color = 0.9, 0.2, 0.1\n" : (g >> 21) % 4 == 2 ? "cross_color = 1.5, -1, 0.5, 0.25\n" : "cross_color = 0.3\n";
    }
    text += "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\neat_portions_num = " + std::to_string(1 + h % 3) + "\neat_satiety = 0.2\nboost_time = 3\nboost_health_restore = 0.01\n";
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\neat_health = 0.3\nboost_time = 2\nboost_radiation_restore = 0.02\nboost_max_weight = 10\n";
    text += "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\nbox_size = " + std::to_string(10 + (h >> 2) % 30) + "\n";
    text += "[ammo1]\nclass = AMMO_S\ninv_grid_x = 5\ninv_weight = 0.3\nbox_size = 30\n";
    text += std::string("[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nfire_dispersion_base = 0.") + std::to_string(1 + (h >> 7) % 9) +
            "\nzoom_enabled = true\nammo_class = ammo0" + ((h >> 11) % 2 == 0 ? ", ammo1" : "") + "\n" + ((h >> 12) % 3 == 0 ? "" : (h >> 12) % 3 == 1 ? "fire_modes = 1, -1\n" : "fire_modes = 3\n");
    text += std::string("[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\n") +
            ((h >> 14) % 4 == 0 ? "" : "ammo_class = ammo1\n");
    text += "[gren]\nclass = G_F1\ninv_grid_x = 13\ninv_weight = 0.4\nslot = 3\n";
    text += "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\nslot = 6\n";
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 16\ninv_weight = 1\nslot = 11\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";
    const auto readConfig = [](const std::string&, std::string&) { return false; };
    noolith::game::SeedGameRandom(seed);
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(layout) + " " + Crc(text) + "\n";
    DumpMainHudOf(ctx, ParseMadeUp(text), readConfig, next, out, 200);
    return out;
}

// --- the main menu (Ui/UiMainMenu)

// The sliding list of a layout under a state of the game, through made-up doings (keys, the
// mouse, pages shown and set), then the menu itself: activated, a frame, drawn, put away.
void DumpMainMenuOf(noolith::ui::Context& ctx, const noolith::ui::XmlReader& xml, const std::string& path, const noolith::ui::MenuGameState& state, const Next& next, std::string& out, int steps)
{
    using namespace noolith::ui;
    static const char* const lists[4] = {"menu_main", "menu_new_game", "menu_network_game", "menu_main_single"};
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    DumpLogWindow* root = new DumpLogWindow("root");
    root->out = &out;
    root->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
    MMShniaga* sh = new MMShniaga();
    sh->SetAutoDelete(true);
    root->AttachChild(sh);
    sh->isBinded = [](const std::string& action, int dik) { return action == "kUI_ACCEPT" && dik == 0x39; };
    sh->InitShniaga(xml, path, state);
    std::string tree;
    DumpTreeOf(root, 0, tree);
    out += "state " + std::to_string(state.levelLoaded) + std::to_string(state.actorAlive) + std::to_string(state.singlePlayer) + std::to_string(state.lastSaveValid) + " music " +
           std::to_string(sh->music.size()) + " " + std::to_string(sh->randomMusic) + " [" + sh->wheelSound + "] [" + sh->wheelClick + "] " + std::to_string(ctx.menuMusic.size()) +
           std::to_string(ctx.menuMusicRandom) + "\n" + tree;
    ScrollView* view = static_cast<ScrollView*>(sh->FindChild("buttons_region"));
    Window* magnifier = sh->FindChild("magnifire");
    Window* slider = sh->FindChild("shniaga");
    const auto report = [&] {
        root->Update();
        ctx.draw.Clear();
        root->Draw();
        tree.clear();
        DumpTreeOf(root, 0, tree);
        Window* selected = sh->SelectedButton();
        out += " page " + std::to_string(static_cast<int>(sh->GetPage())) + " selected " + (selected ? selected->WindowName() : std::string("-")) + " items " + std::to_string(view->GetSize()) + " at " +
               Num(slider->GetWndPos().y) + " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + "\n";
    };
    report();
    for (int step = 0; step < steps; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 10;
        out += "step " + std::to_string(step) + " " + std::to_string(what) + "\n";
        if (what < 2)
            out += " key " + std::to_string(sh->OnKeyboardAction((n >> 4) % 2 == 0 ? 0xC8 : 0xD0, WINDOW_KEY_PRESSED)) + "\n";
        else if (what == 2)
            out += " hold " + std::to_string(sh->OnKeyboardAction((n >> 4) % 3 == 0 ? 0xC8 : (n >> 4) % 3 == 1 ? 0xD0 : 0x1E, WINDOW_KEY_HOLD)) + "\n";
        else if (what == 3)
            out += " accept " + std::to_string(sh->OnKeyboardAction((n >> 4) % 4 == 0 ? 0x1C : (n >> 4) % 4 == 1 ? 0x9C : (n >> 4) % 4 == 2 ? 0x39 : 0x1E, (n >> 7) % 5 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED)) + "\n";
        else if (what == 4)
            out += " escape " + std::to_string(sh->OnKeyboardAction(0x01, WINDOW_KEY_PRESSED)) + "\n";
        else if (what == 5)
            ctx.timeMs += m % 400;
        else if (what == 6)
        {
            if (view->GetSize() > 0)
            {
                const Rect r = view->GetItem((m >> 3) % view->GetSize())->GetAbsoluteRect();
                ctx.cursor.set((r.x1 + r.x2) / 2.0f, (r.y1 + r.y2) / 2.0f);
                out += " move " + std::to_string(root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_MOUSE_MOVE)) + "\n";
            }
        }
        else if (what == 7)
        {
            const Rect r = magnifier->GetAbsoluteRect();
            ctx.cursor.set((r.x1 + r.x2) / 2.0f + ((m >> 3) % 4 == 0 ? 400.0f : 0.0f), (r.y1 + r.y2) / 2.0f);
            ctx.timeMs += 300;
            const bool down = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_LBUTTON_DOWN);
            const bool up = root->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_LBUTTON_UP);
            out += " click " + std::to_string(down) + std::to_string(up) + "\n";
        }
        else if (what == 8)
        {
            const MMShniaga::PageId page = static_cast<MMShniaga::PageId>((m >> 2) % 4);
            if (m % 3 == 0)
                sh->ShowPage(page);
            else if (m % 3 == 1)
                sh->SetVisibleMagnifier((m >> 4) % 2 == 0);
            else
                sh->SetPage(page, (m >> 4) % 5 == 0 ? "no_such_file.xml" : "ui_mm_main.xml", lists[(m >> 7) % 4]);
        }
        else
            ctx.timeMs += 50;
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete root;

    // CMainMenu over a start dialog of the host's.
    {
        MainMenu menu;
        int made = 0;
        out += "menu " + menu.version + " " + std::to_string(menu.IsActive()) + std::to_string(menu.IgnorePause()) + "\n";
        menu.Activate(true);
        out += " no maker " + std::to_string(menu.IsActive()) + std::to_string(menu.StartDialog() != nullptr) + "\n";
        const bool makes = next() % 4 != 0;
        menu.createStartDialog = [&]() -> DialogWnd* {
            ++made;
            return makes || made > 1 ? new DialogWnd("start") : nullptr;
        };
        menu.destroyStartDialog = [&out](DialogWnd* dialog) {
            out += "  destroyed " + dialog->WindowName() + " " + std::to_string(dialog->IsShown()) + "\n";
            delete dialog;
        };
        for (int round = 0; round < 3; ++round)
        {
            menu.Activate(true);
            DialogWnd* start = menu.StartDialog();
            out += " active " + std::to_string(menu.IsActive()) + " " + std::to_string(made) + " " + (start ? std::to_string(start->IsShown()) + std::to_string(start->workInPause) : std::string("-")) + " open " +
                   std::to_string(menu.OpenCount()) + " current " + std::to_string(CurrentDialogHolder() == &menu) + "\n";
            menu.OnFrame();
            ctx.draw.Clear();
            menu.OnRender();
            menu.NotifyReloaded();
            if (round == 1)
            {
                const bool reloaded = menu.ReloadUI();
                out += " reloaded " + std::to_string(reloaded) + " " + std::to_string(made) + "\n";
            }
            ctx.cursorVisible = true;
            menu.Activate(false);
            out += " off " + std::to_string(menu.IsActive()) + std::to_string(menu.StartDialog() != nullptr) + std::to_string(ctx.cursorVisible) + " current " + std::to_string(CurrentDialogHolder() == &menu) + "\n";
        }
        menu.Activate(true);
    }
    out += "menu gone " + std::to_string(CurrentDialogHolder() != nullptr) + "\n";
    ctx.playSound = nullptr;
}

std::string DumpMainMenus(const std::string& folder)
{
    using namespace noolith::ui;
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    XmlReader xml;
    std::string out = "loaded " + std::to_string(ctx.LoadXml(xml, "ui_mm_main.xml")) + "\n";
    for (int s = 0; s < 5; ++s)
    {
        MenuGameState game;
        game.levelLoaded = s >= 2;
        game.lastSaveValid = s == 1;
        game.actorAlive = s != 3;
        game.singlePlayer = s != 4;
        DumpMainMenuOf(ctx, xml, "shniaga_wnd", game, next, out, 60);
    }
    return out;
}

std::string DumpMainMenuSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const listNames[7] = {"menu_main", "menu_main_last_save", "menu_new_game", "menu_main_single", "menu_main_single_dead", "menu_main_mm", "menu_network_game"};
    static const char* const fonts[4] = {" font=\"letterica16\"", " font=\"graffiti22\" color=\"red\"", "", " font=\"no_such_font\""};
    static const char* const names[6] = {"btn_new_game", "btn_load", "btn_new_back", "btn_quit", "btn_novice", "btn_options"};
    static const char* const captions[3] = {"st_ok", "st_long", "Plain"};
    const std::uint32_t a = next();
    const std::uint32_t b = next();
    std::string layout = "<w><shniaga_wnd x=\"" + std::to_string(20 + a % 60) + "\" y=\"" + std::to_string(200 + (a >> 6) % 200) + "\" width=\"270\" height=\"" + std::to_string((a >> 14) % 9 == 0 ? 1 : 200 + (a >> 14) % 300) + "\">";
    layout += "<buttons_region x=\"4\" y=\"0\" width=\"275\" height=\"" + std::to_string(100 + (a >> 19) % 300) + "\" always_show_scroll=\"0\" vert_interval=\"" + std::to_string(b % 14) + "\"/>";
    layout += "<shniaga x=\"8\" y=\"-20\" width=\"274\" height=\"61\"><texture>box</texture>";
    if ((b >> 4) % 3 != 0)
        layout += "<left_anim x=\"0\" y=\"10\" width=\"32\" height=\"" + std::to_string(16 + (b >> 6) % 32) + "\"><texture>chk_e</texture></left_anim>";
    if ((b >> 11) % 3 != 0)
        layout += "<right_anim x=\"240\" y=\"10\" width=\"32\" height=\"32\"><texture>chk_e</texture></right_anim>";
    if ((b >> 13) % 3 == 0)
        layout += "<left_grating x=\"0\" y=\"0\" width=\"20\" height=\"61\"><texture>ln</texture></left_grating><right_grating x=\"254\" y=\"0\" width=\"20\" height=\"61\"><texture>ln</texture></right_grating>";
    layout += "<magnifire x=\"32\" y=\"15\" width=\"207\" height=\"32\" stretch=\"1\"><texture>slider</texture>";
    if ((b >> 15) % 3 != 0)
        layout += "<y_offset>" + std::to_string((b >> 17) % 20) + "</y_offset>";
    layout += "</magnifire></shniaga></shniaga_wnd>";
    if ((b >> 22) % 2 == 0)
        layout += "<button h=\"" + std::to_string(20 + a % 20) + "\"/>";
    for (int l = 0; l < 7; ++l)
    {
        const std::uint32_t c = next();
        if (c % 6 == 0)
            continue;
        layout += std::string("<") + listNames[l] + " btn_height=\"" + std::to_string(18 + (c >> 3) % 30) + "\"" + fonts[(c >> 8) % 8 < 5 ? (c >> 8) % 2 : 2 + (c >> 8) % 2] + ">";
        const std::uint32_t count = (c >> 12) % 7;
        for (std::uint32_t i = 0; i < count; ++i)
        {
            const std::uint32_t e = next();
            layout += std::string("<btn name=\"") + names[e % 6] + "\" caption=\"" + captions[(e >> 3) % 3] + "\"/>";
        }
        layout += std::string("</") + listNames[l] + ">";
    }
    const std::uint32_t s = next();
    if (s % 4 != 0)
        layout += std::string("<menu_sound random=\"") + (s % 3 == 0 ? "1" : "0") + "\"><menu_music>music\\menu1</menu_music><menu_music></menu_music><menu_music>music\\menu2</menu_music>" +
                  ((s >> 3) % 3 != 0 ? "<whell_sound>snd_wheel</whell_sound>" : "") + ((s >> 5) % 3 != 0 ? "<whell_click>snd_click</whell_click>" : "") + "</menu_sound>";
    layout += "</w>";
    std::map<std::string, std::string> more;
    more["configs/ui/ui_mm_main.xml"] = layout;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    XmlReader xml;
    std::string out = "files " + Crc(layout) + " loaded " + std::to_string(ctx.LoadXml(xml, "ui_mm_main.xml")) + "\n";
    MenuGameState game;
    game.levelLoaded = (s >> 8) % 2 == 0;
    game.actorAlive = (s >> 9) % 2 == 0;
    game.singlePlayer = (s >> 10) % 4 != 0;
    game.lastSaveValid = (s >> 12) % 2 == 0;
    DumpMainMenuOf(ctx, xml, "shniaga_wnd", game, next, out, 150);
    return out;
}

// --- the sequences (Ui/UiSequencer)

// Every sequence named, played over a host that prints what it is asked: time passing, keys
// pressed, items skipped and stopped.
void DumpSequencesOf(noolith::ui::Context& ctx, const std::vector<std::string>& names, const Next& next, std::string& out, int steps)
{
    using namespace noolith::ui;
    KeyBindings bindings;
    bindings.Load(ctx.fs);
    const std::vector<std::pair<std::string, int>>& keys = AllKeys();
    static const char* const actions[5] = {"quit", "use", "jump", "inventory", "no_such_action"};
    for (const std::string& name : names)
    {
        const std::uint32_t salt = next();
        bool paused = (salt >> 3) % 3 == 0;
        bool gameWindow = false;
        Sequencer seq;
        if ((salt >> 5) % 7 != 0)
            seq.bindings = &bindings;
        seq.host.call = [&out](const std::string& function) { out += "  call " + function + "\n"; };
        seq.host.check = [&out, salt](const std::string& function) {
            const bool passes = (CrcNumber(function) + salt) % 4 != 0;
            out += "  check " + function + " " + std::to_string(passes) + "\n";
            return passes;
        };
        seq.host.frame = [&out](const std::string& function, float factor) { out += "  frame " + function + " " + Num(factor) + "\n"; };
        seq.host.playSound = [&out, salt](const std::string& sound) {
            const std::uint32_t c = CrcNumber(sound) + salt;
            const float length = c % 5 == 0 ? 0.0f : 1.0f + static_cast<float>(c % 7);
            out += "  play " + sound + " " + Num(length) + "\n";
            return length;
        };
        seq.host.stopSound = [&out](const std::string& sound) { out += "  stop " + sound + "\n"; };
        seq.host.videoLength = [&out, salt](const std::string& texture) {
            const std::uint32_t c = CrcNumber(texture) + salt;
            const float length = c % 3 == 0 ? 0.0f : 2.0f + static_cast<float>(c % 9);
            out += "  video " + texture + " " + Num(length) + "\n";
            return length;
        };
        seq.host.pause = [&out, &paused](bool on) {
            out += "  pause " + std::to_string(on) + "\n";
            paused = on;
        };
        seq.host.paused = [&paused] { return paused; };
        seq.host.showPda = [&out](const std::string& section) { out += "  pda [" + section + "]\n"; };
        if ((salt >> 8) % 5 != 0)
            seq.host.gameWindowShown = [&gameWindow] { return gameWindow; };
        float now = static_cast<float>(salt % 100);
        out += "sequence " + name + "\n";
        const bool started = seq.Start(name, now);
        const auto report = [&] {
            ctx.draw.Clear();
            seq.Draw();
            std::string tree;
            if (seq.MainWnd())
                DumpTreeOf(seq.MainWnd(), 0, tree);
            out += " active " + std::to_string(seq.IsActive()) + std::to_string(seq.Persistent()) + std::to_string(seq.OverMainMenu()) + std::to_string(seq.GrabsInput()) + " [" + seq.Name() + "] left " +
                   std::to_string(seq.ItemsLeft()) + " video [" + seq.PlayingVideo() + "] " + Num(seq.PlayingVideoTime()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " +
                   std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) + " paused " + std::to_string(paused) + "\n";
        };
        out += " started " + std::to_string(started) + "\n";
        report();
        for (int step = 0; step < steps && seq.IsActive(); ++step)
        {
            const std::uint32_t n = next();
            const std::uint32_t what = n % 8;
            out += " step " + std::to_string(step) + " " + std::to_string(what) + "\n";
            if (what < 4)
            {
                now += static_cast<float>((n >> 3) % 30) * 0.1f;
                seq.OnFrame(now);
            }
            else if (what == 4)
            {
                const int dik = keys[(n >> 3) % keys.size()].second;
                const bool taken = seq.OnKeyPress(dik);
                out += "  key " + std::to_string(dik) + " " + std::to_string(taken) + "\n";
            }
            else if (what == 5)
            {
                const int dik = bindings.Key(actions[(n >> 3) % 5], 0);
                const bool taken = seq.OnKeyPress(dik);
                out += "  action key " + std::to_string(dik) + " " + std::to_string(taken) + "\n";
            }
            else if (what == 6)
            {
                if ((n >> 3) % 6 == 0)
                    seq.Stop();
                else
                    seq.Next();
            }
            else
            {
                if ((n >> 3) % 2 == 0)
                    gameWindow = !gameWindow;
                else
                    paused = !paused;
            }
            report();
        }
        if ((salt >> 11) % 2 == 0)
            seq.Stop();
        out += " end " + std::to_string(seq.IsActive()) + "\n";
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
}

std::string DumpSequences(const std::string& folder)
{
    using namespace noolith::ui;
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    XmlReader xml;
    std::vector<std::string> names;
    if (ctx.LoadXml(xml, "game_tutorials.xml") && xml.Root())
        for (const auto& child : xml.Root()->children)
            if (std::find(names.begin(), names.end(), child->name) == names.end())
                names.push_back(child->name);
    names.push_back("no_such_sequence");
    std::string out = "sequences " + std::to_string(names.size()) + "\n";
    DumpSequencesOf(ctx, names, next, out, 60);
    // Once more on a wide screen (global_wnd_16, the films' height).
    ctx.widescreen = true;
    DumpSequencesOf(ctx, names, next, out, 20);
    return out;
}

std::string DumpSequenceSeed(const std::string& seedText)
{
    using namespace noolith::ui;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    static const char* const pauses[4] = {"on", "OFF", "ignore", "On"};
    static const char* const guards[5] = {"", "any", "use", "jump", "no_such_action"};
    static const char* const functions[4] = {"fx.a", "fx.b", "", "fx.c"};
    std::string text = "<window>";
    std::vector<std::string> names;
    const std::uint32_t sequences = 1 + next() % 3;
    for (std::uint32_t q = 0; q < sequences; ++q)
    {
        const std::uint32_t g = next();
        const std::string name = "seq" + std::to_string(q);
        names.push_back(name);
        text += "<" + name + ">";
        if (g % 4 == 0)
            text += "<play_each_item>1</play_each_item>";
        if ((g >> 2) % 3 == 0)
            text += "<persistent/>";
        if ((g >> 4) % 3 == 0)
            text += "<over_main_menu/>";
        if ((g >> 6) % 5 != 0)
        {
            text += std::string("<global_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><window_name>back</window_name><texture>box</texture></auto_static>") +
                    "<pause_state>" + pauses[(g >> 9) % 4] + "</pause_state>";
            if ((g >> 11) % 2 == 0)
                text += "<sound>global_snd</sound>";
            if ((g >> 12) % 2 == 0)
                text += "<function_on_start>fx.begin</function_on_start>";
            if ((g >> 13) % 2 == 0)
                text += "<function_on_stop>fx.end</function_on_stop>";
            text += "</global_wnd>";
        }
        if ((g >> 14) % 3 == 0)
            text += "<global_wnd_16 x=\"10\" y=\"10\" width=\"1000\" height=\"700\"/>";
        const std::uint32_t count = (g >> 16) % 6;
        for (std::uint32_t i = 0; i < count; ++i)
        {
            const std::uint32_t a = next();
            const std::uint32_t b = next();
            const bool video = a % 3 == 0;
            text += video ? ((a >> 2) % 2 == 0 ? "<item type=\"video\">" : "<item type=\"Video\">") : "<item>";
            if ((a >> 3) % 4 == 0)
                text += std::string("<disabled_key>") + ((a >> 5) % 2 == 0 ? "quit" : "use") + "</disabled_key>";
            if ((a >> 6) % 3 == 0)
                text += std::string("<function_on_start>") + functions[(a >> 8) % 4] + "</function_on_start>";
            if ((a >> 10) % 3 == 0)
                text += std::string("<function_on_stop>") + functions[(a >> 12) % 4] + "</function_on_stop>";
            if ((a >> 14) % 4 == 0)
                text += "<function_check_start>fx.check" + std::to_string((a >> 16) % 5) + "</function_check_start>";
            if ((a >> 19) % 4 == 0)
                text += "<function_on_frame>fx.frame</function_on_frame>";
            if ((a >> 21) % 3 == 0)
                text += std::string("<pause_state>") + pauses[(a >> 22) % 4] + "</pause_state>";
            if (video)
            {
                if (b % 3 == 0)
                    text += std::string("<can_be_stopped>") + (b % 2 == 0 ? "off" : "on") + "</can_be_stopped>";
                if ((b >> 2) % 3 == 0)
                    text += "<back_show>off</back_show>";
                if ((b >> 4) % 3 == 0)
                    text += "<delay>" + Fixed2((b >> 6) % 300) + "</delay>";
                if ((b >> 9) % 3 == 0)
                    text += "<background x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></background>";
                if ((b >> 11) % 6 != 0)
                    text += std::string("<video_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\" stretch=\"1\"") + ((b >> 14) % 2 == 0 ? " fullscreen=\"1\"" : "") + "><texture" +
                            ((b >> 15) % 2 == 0 ? " x=\"0\" y=\"0\" width=\"512\" height=\"256\"" : "") + ">film" + std::to_string((b >> 16) % 4) + "</texture></video_wnd>";
                if ((b >> 18) % 3 != 0)
                    text += "<sound>film_snd" + std::to_string((b >> 20) % 5) + "</sound>";
            }
            else
            {
                if (b % 4 != 0)
                    text += "<length_sec>" + Fixed2(b % 500) + "</length_sec>";
                if ((b >> 3) % 3 == 0)
                    text += "<sound>item_snd</sound>";
                if ((b >> 5) % 4 == 0)
                    text += "<pda_section>pda_map</pda_section>";
                if ((b >> 7) % 2 == 0)
                    text += std::string("<guard_key>") + guards[(b >> 8) % 5] + "</guard_key>";
                if ((b >> 11) % 4 == 0)
                    text += std::string("<grab_input>") + ((b >> 13) % 3 == 0 ? "1" : (b >> 13) % 3 == 1 ? "off" : "On") + "</grab_input>";
                if ((b >> 15) % 3 == 0)
                    text += std::string("<action id=\"") + ((b >> 17) % 2 == 0 ? "use" : "jump") + "\" finalize=\"" + ((b >> 18) % 2 == 0 ? "1" : "0") + "\">fx.action</action>";
                if ((b >> 19) % 5 != 0)
                {
                    text += "<main_wnd x=\"100\" y=\"100\" width=\"800\" height=\"500\">";
                    const std::uint32_t statics = (b >> 21) % 4;
                    for (std::uint32_t s = 0; s < statics; ++s)
                    {
                        const std::uint32_t c = next();
                        text += "<auto_static x=\"" + std::to_string(c % 300) + "\" y=\"" + std::to_string((c >> 9) % 200) + "\" width=\"200\" height=\"40\" start_time=\"" + Fixed2((c >> 14) % 300) +
                                "\" length_sec=\"" + Fixed2((c >> 17) % 400) + "\"><texture>btn_e</texture><text font=\"letterica16\">st_long</text></auto_static>";
                    }
                    text += "</main_wnd>";
                }
            }
            text += "</item>";
        }
        text += "</" + name + ">";
    }
    text += "</window>";
    names.push_back("no_such_sequence");
    std::map<std::string, std::string> more;
    if (next() % 13 != 0)
        more["configs/ui/game_tutorials.xml"] = text;
    more["configs/default_controls.ltx"] = "bind quit kESCAPE\nbind use kF\nbind jump kSPACE\nbind inventory kI\n";
    Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    ctx.widescreen = next() % 3 == 0;
    std::string out = "files " + Crc(text) + "\n";
    DumpSequencesOf(ctx, names, next, out, 80);
    return out;
}

// --- the PDA (Ui/UiPda)

// The PDA made from the context's files over a made-up actor: opened and closed, its tabs, the
// map moved, zoomed and dragged, tasks, spots, the clock.
void DumpPdaOf(noolith::ui::Context& ctx, const Next& next, std::string& out, int steps)
{
    using namespace noolith::ui;
    static const char* const tabIds[4] = {"eptTasks", "eptRanking", "eptLogs", "nonsense"};
    static const char* const navNames[10] = {"btn_nav_up", "btn_nav_down", "btn_nav_left", "btn_nav_right", "btn_nav_zoom_in", "btn_nav_zoom_out", "btn_nav_center", "btn_task_focus", "btn_nav_zmreset", "btn_nav_legend"};
    static const char* const spotTypes[5] = {"storyline_task_location", "secondary_task_location", "no_spot_type", "bad_spot", ""};
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    noolith::game::Actor actor;
    DialogHolder holder;
    PdaWnd* pda = new PdaWnd();
    const bool ok = pda->Init();
    pda->SetActor(&actor);
    std::string tree;
    DumpTreeOf(pda, 0, tree);
    MapWnd* map = pda->GetMap();
    out += "init " + std::to_string(ok) + " map " + std::to_string(map != nullptr) + " second " + std::to_string(pda->HasSecondaryTaskItem()) + "\n" + tree;
    std::vector<std::string> levelNames;
    if (map)
        for (const MapWnd::LevelMap& l : map->Levels())
        {
            out += "level " + l.name + " " + l.texture + " " + RectText(l.bound) + " " + RectText(l.global) + "\n";
            levelNames.push_back(l.name);
        }
    levelNames.push_back("nowhere");
    const auto report = [&] {
        pda->Update();
        ctx.draw.Clear();
        if (pda->IsShown())
            holder.DoRenderDialogs();
        else
            pda->Draw();
        tree.clear();
        DumpTreeOf(pda, 0, tree);
        out += " shown " + std::to_string(pda->IsShown()) + " open " + std::to_string(holder.OpenCount()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " +
               Crc(tree) + " spots " + std::to_string(map ? map->SpotCount() : 0) + "\n";
    };
    report();
    for (int step = 0; step < steps && ok; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t what = n % 12;
        out += "step " + std::to_string(step) + " " + std::to_string(what) + "\n";
        if (what == 0)
        {
            actor.level = levelNames[m % levelNames.size()];
            actor.position[0] = static_cast<float>((m >> 4) % 2000) - 1000.0f;
            actor.position[2] = static_cast<float>((m >> 13) % 2000) - 1000.0f;
            actor.heading = static_cast<float>((n >> 4) % 628) / 100.0f;
        }
        else if (what == 1)
        {
            if (pda->IsShown())
                pda->HideDialog();
            else
                holder.StartDialog(pda, true);
        }
        else if (what == 2)
            pda->SetActiveTab(tabIds[m % 4]);
        else if (what == 3)
        {
            if (Window* tabs = pda->FindChild("CUITabControl"))
                static_cast<TabControl*>(tabs)->SetActiveTab(tabIds[m % 4]);
        }
        else if (what == 4)
        {
            ctx.cursor.set(static_cast<float>(m % 1024), static_cast<float>((m >> 10) % 768));
            out += " wheel " + std::to_string(pda->OnMouseAction(ctx.cursor.x, ctx.cursor.y, (n >> 4) % 2 == 0 ? WINDOW_MOUSE_WHEEL_UP : WINDOW_MOUSE_WHEEL_DOWN)) + "\n";
        }
        else if (what == 5)
        {
            ctx.timeMs += 300;
            ctx.cursor.set(350.0f + static_cast<float>(m % 600), 110.0f + static_cast<float>((m >> 10) % 500));
            ctx.mouseDown[0] = true;
            const bool down = pda->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_LBUTTON_DOWN);
            ctx.cursor.set(ctx.cursor.x + static_cast<float>((n >> 4) % 200) - 100.0f, ctx.cursor.y + static_cast<float>((n >> 12) % 200) - 100.0f);
            if ((n >> 20) % 5 == 0)
                ctx.mouseDown[0] = false;
            const bool moved = pda->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_MOUSE_MOVE);
            ctx.mouseDown[0] = false;
            const bool up = pda->OnMouseAction(ctx.cursor.x, ctx.cursor.y, WINDOW_LBUTTON_UP);
            out += " drag " + std::to_string(down) + std::to_string(moved) + std::to_string(up) + "\n";
        }
        else if (what == 6)
        {
            Window* button = pda->FindChild(navNames[m % 10]);
            if (map && button)
                map->SendMessage(button, (m >> 4) % 6 == 0 ? BUTTON_DOWN : BUTTON_CLICKED);
            out += " nav " + std::to_string(button != nullptr) + "\n";
        }
        else if (what == 7)
        {
            PdaWnd::TaskView story, second;
            story.has = m % 3 != 0;
            story.title = (m >> 2) % 2 == 0 ? "st_ok" : "A task";
            story.icon = (m >> 3) % 3 == 0 ? "" : "chk_e";
            second.has = (m >> 5) % 2 == 0;
            second.title = "st_long";
            second.icon = (m >> 6) % 2 == 0 ? "" : "btn_e";
            pda->SetActiveTasks(story, second);
        }
        else if (what == 8)
        {
            std::vector<MapWnd::Spot> spots;
            const std::uint32_t count = m % 4;
            for (std::uint32_t i = 0; i < count; ++i)
            {
                const std::uint32_t s = next();
                MapWnd::Spot spot;
                spot.type = spotTypes[s % 5];
                spot.level = levelNames[(s >> 3) % levelNames.size()];
                spot.x = static_cast<float>((s >> 6) % 1000) - 500.0f;
                spot.z = static_cast<float>((s >> 14) % 1000) - 500.0f;
                spots.push_back(spot);
            }
            if (map)
                map->SetSpots(spots);
        }
        else if (what == 9)
        {
            pda->gameTime = static_cast<std::uint64_t>(m) * 1000003ull * (n % 4000);
            pda->closeKeys.clear();
            if ((n >> 12) % 2 == 0)
                pda->closeKeys.push_back(0x19);
            static const int diks[3] = {0x01, 0x19, 0x32};
            out += " key " + std::to_string(pda->OnKeyboardAction(diks[(n >> 13) % 3], (n >> 15) % 4 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED)) + "\n";
        }
        else if (what == 10)
        {
            if (map)
                switch (m % 4)
                {
                case 0: map->ViewActor(); break;
                case 1: map->ResetZoom(); break;
                case 2: map->Zoom((m >> 2) % 2 == 0 ? 2.0f : 0.3f, Vec2(static_cast<float>((m >> 3) % 1024), static_cast<float>((m >> 13) % 768))); break;
                default: map->Move(static_cast<float>((m >> 2) % 400) - 200.0f, static_cast<float>((m >> 11) % 400) - 200.0f); break;
                }
        }
        else
        {
            actor.money = static_cast<int>(m % 100000);
            actor.name = (m >> 3) % 2 == 0 ? "st_ok" : "Strelok";
            actor.icon = (m >> 4) % 3 == 0 ? "" : (m >> 4) % 3 == 1 ? "chk_e" : "btn_e";
        }
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete pda;
    ctx.playSound = nullptr;
}

std::string DumpPdas(const std::string& folder)
{
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpPdaOf(ctx, next, out, 200);
    return out;
}

std::string DumpPdaSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t pb0 = next();
    const std::uint32_t pb1 = next();
    const std::uint32_t pb2 = next();
    const std::uint32_t pb3 = next();
    const std::uint32_t pb4 = next();
    const std::uint32_t pb5 = next();
    const std::uint32_t pb6 = next();
    std::string xml_pda = "<w>";
    if ((pb0 >> 0) % 4 != 0)
        xml_pda += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    if ((pb0 >> 2) % 4 != 0)
        xml_pda += "<background_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></background_static>";
    if ((pb0 >> 4) % 4 != 0)
        xml_pda += "<noice_static x=\"10\" y=\"10\" width=\"1000\" height=\"700\"><texture>slider</texture></noice_static>";
    if ((pb0 >> 6) % 4 != 0)
        xml_pda += "<caption_static x=\"40\" y=\"20\" width=\"300\" height=\"22\"><text font=\"graffiti22\"/></caption_static>";
    if ((pb0 >> 8) % 4 != 0)
        xml_pda += "<clock_wnd x=\"900\" y=\"20\" width=\"80\" height=\"16\"><text font=\"letterica16\"/></clock_wnd>";
    if ((pb0 >> 10) % 4 != 0)
        xml_pda += "<close_button x=\"980\" y=\"10\" width=\"30\" height=\"20\"><texture>btn</texture></close_button>";
    if ((pb0 >> 12) % 4 != 0)
        xml_pda += "<tab x=\"50\" y=\"50\" width=\"600\" height=\"24\"><button x=\"0\" y=\"0\" width=\"190\" height=\"24\" id=\"eptTasks\"><texture>btn</texture><text>eptTasks</text></button><button x=\"200\" y=\"0\" width=\"190\" height=\"24\" id=\"eptRanking\"><texture>btn</texture><text>eptRanking</text></button><button x=\"400\" y=\"0\" width=\"190\" height=\"24\" id=\"eptLogs\"><texture>btn</texture><text>eptLogs</text></button></tab>";
    xml_pda += "</w>";
    std::string xml_tasks = "<w>";
    if ((pb0 >> 14) % 4 != 0)
        xml_tasks += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    if ((pb0 >> 16) % 4 != 0)
        xml_tasks += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>frm</texture></background>";
    if ((pb0 >> 18) % 4 != 0)
        xml_tasks += "<center_background x=\"10\" y=\"10\" width=\"960\" height=\"640\"><texture>box</texture></center_background>";
    if ((pb1 >> 0) % 4 != 0)
        xml_tasks += "<line_devider x=\"300\" y=\"0\" width=\"4\" height=\"660\"></line_devider>";
    if ((pb1 >> 2) % 4 != 0)
    {
        xml_tasks += "<map_wnd map_move_step=\"7\">";
        if ((pb1 >> 4) % 4 != 0)
            xml_tasks += "<main_wnd x=\"310\" y=\"10\" width=\"650\" height=\"640\"><auto_static x=\"0\" y=\"0\" width=\"650\" height=\"640\"><texture>box</texture></auto_static></main_wnd>";
        if ((pb1 >> 6) % 4 != 0)
            xml_tasks += "<level_frame x=\"20\" y=\"20\" width=\"600\" height=\"500\"></level_frame>";
        if ((pb1 >> 8) % 4 != 0)
            xml_tasks += "<main_map_frame x=\"10\" y=\"10\" width=\"620\" height=\"520\"><auto_static x=\"0\" y=\"0\" width=\"620\" height=\"520\"><texture>frm_back</texture></auto_static></main_map_frame>";
        xml_tasks += "</map_wnd>";
    }
    if ((pb1 >> 10) % 4 != 0)
        xml_tasks += "<filter_treasures x=\"10\" y=\"100\" width=\"16\" height=\"16\"><texture>chk</texture></filter_treasures>";
    if ((pb1 >> 12) % 4 != 0)
        xml_tasks += "<filter_primary_objects x=\"10\" y=\"120\" width=\"16\" height=\"16\"><texture>chk</texture></filter_primary_objects>";
    if ((pb1 >> 14) % 4 != 0)
        xml_tasks += "<filter_secondary_tasks x=\"10\" y=\"140\" width=\"16\" height=\"16\"><texture>chk</texture></filter_secondary_tasks>";
    if ((pb1 >> 16) % 4 != 0)
        xml_tasks += "<filter_quest_npcs x=\"10\" y=\"160\" width=\"16\" height=\"16\"><texture>chk</texture></filter_quest_npcs>";
    if ((pb1 >> 18) % 4 != 0)
    {
        xml_tasks += "<storyline_task_item x=\"10\" y=\"200\" width=\"280\" height=\"60\">";
        if ((pb2 >> 0) % 4 != 0)
            xml_tasks += "<t_icon x=\"0\" y=\"0\" width=\"50\" height=\"50\"></t_icon>";
        if ((pb2 >> 2) % 4 != 0)
            xml_tasks += "<t_caption x=\"60\" y=\"0\" width=\"200\" height=\"40\"><text font=\"letterica16\"/></t_caption>";
        xml_tasks += "</storyline_task_item>";
    }
    if ((pb2 >> 4) % 4 != 0)
    {
        xml_tasks += "<secondary_task_item x=\"10\" y=\"270\" width=\"280\" height=\"60\">";
        if ((pb2 >> 6) % 4 != 0)
            xml_tasks += "<t_icon x=\"0\" y=\"0\" width=\"50\" height=\"50\"></t_icon>";
        if ((pb2 >> 8) % 4 != 0)
            xml_tasks += "<t_caption x=\"60\" y=\"0\" width=\"200\" height=\"40\"><text font=\"letterica16\"/></t_caption>";
        xml_tasks += "</secondary_task_item>";
    }
    if ((pb2 >> 10) % 4 != 0)
        xml_tasks += "<btn_task_focus x=\"10\" y=\"340\" width=\"40\" height=\"20\"><texture>btn</texture></btn_task_focus>";
    if ((pb2 >> 12) % 4 != 0)
    {
        xml_tasks += "<btn_nav_parent x=\"854\" y=\"458\" width=\"69\" height=\"69\">";
        if ((pb2 >> 14) % 4 != 0)
            xml_tasks += "<btn_nav_0 x=\"0\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_legend</window_name><texture>btn</texture></btn_nav_0>";
        if ((pb2 >> 16) % 4 != 0)
            xml_tasks += "<btn_nav_1 x=\"24\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_up</window_name><texture>btn</texture></btn_nav_1>";
        if ((pb2 >> 18) % 4 != 0)
            xml_tasks += "<btn_nav_2 x=\"48\" y=\"0\" width=\"21\" height=\"21\"><window_name>btn_nav_zoom_in</window_name><texture>btn</texture></btn_nav_2>";
        if ((pb3 >> 0) % 4 != 0)
            xml_tasks += "<btn_nav_3 x=\"0\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_left</window_name><texture>btn</texture></btn_nav_3>";
        if ((pb3 >> 2) % 4 != 0)
            xml_tasks += "<btn_nav_4 x=\"24\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_center</window_name><texture>btn</texture></btn_nav_4>";
        if ((pb3 >> 4) % 4 != 0)
            xml_tasks += "<btn_nav_5 x=\"48\" y=\"24\" width=\"21\" height=\"21\"><window_name>btn_nav_right</window_name><texture>btn</texture></btn_nav_5>";
        if ((pb3 >> 6) % 4 != 0)
            xml_tasks += "<btn_nav_6 x=\"0\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_zmreset</window_name><texture>btn</texture></btn_nav_6>";
        if ((pb3 >> 8) % 4 != 0)
            xml_tasks += "<btn_nav_7 x=\"24\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_down</window_name><texture>btn</texture></btn_nav_7>";
        if ((pb3 >> 10) % 4 != 0)
            xml_tasks += "<btn_nav_8 x=\"48\" y=\"48\" width=\"21\" height=\"21\"><window_name>btn_nav_zoom_out</window_name><texture>btn</texture></btn_nav_8>";
        xml_tasks += "</btn_nav_parent>";
    }
    xml_tasks += "</w>";
    std::string xml_ranking = "<w>";
    if ((pb3 >> 12) % 4 != 0)
        xml_ranking += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    if ((pb3 >> 14) % 4 != 0)
        xml_ranking += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>box</texture></background>";
    if ((pb3 >> 16) % 4 != 0)
        xml_ranking += "<down_background x=\"0\" y=\"400\" width=\"980\" height=\"260\"><texture>frm</texture></down_background>";
    if ((pb3 >> 18) % 4 != 0)
    {
        xml_ranking += "<actor_ch_info x=\"10\" y=\"10\" width=\"300\" height=\"120\">";
        if ((pb4 >> 0) % 4 != 0)
            xml_ranking += "<icon x=\"0\" y=\"0\" width=\"100\" height=\"100\"></icon>";
        if ((pb4 >> 2) % 4 != 0)
            xml_ranking += "<name_static x=\"110\" y=\"0\" width=\"180\" height=\"20\"><text font=\"letterica16\"/></name_static>";
        xml_ranking += "</actor_ch_info>";
    }
    if ((pb4 >> 4) % 4 != 0)
        xml_ranking += "<actor_icon_over x=\"10\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></actor_icon_over>";
    if ((pb4 >> 6) % 4 != 0)
        xml_ranking += "<money_caption x=\"50\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></money_caption>";
    if ((pb4 >> 8) % 4 != 0)
        xml_ranking += "<monster_background x=\"90\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></monster_background>";
    if ((pb4 >> 10) % 4 != 0)
        xml_ranking += "<favorite_weapon_back x=\"130\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></favorite_weapon_back>";
    if ((pb4 >> 12) % 4 != 0)
        xml_ranking += "<achievements_background x=\"170\" y=\"150\" width=\"30\" height=\"30\"><texture>chk_e</texture></achievements_background>";
    if ((pb4 >> 14) % 4 != 0)
        xml_ranking += "<money_value x=\"120\" y=\"60\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></money_value>";
    xml_ranking += "</w>";
    std::string xml_logs = "<w>";
    if ((pb4 >> 16) % 4 != 0)
        xml_logs += "<main_wnd x=\"20\" y=\"80\" width=\"980\" height=\"660\"/>";
    if ((pb4 >> 18) % 4 != 0)
        xml_logs += "<background x=\"0\" y=\"0\" width=\"980\" height=\"660\"><texture>frm</texture></background>";
    if ((pb5 >> 0) % 4 != 0)
        xml_logs += "<center_background x=\"10\" y=\"10\" width=\"960\" height=\"640\"><texture>box</texture></center_background>";
    if ((pb5 >> 2) % 4 != 0)
        xml_logs += "<center_caption x=\"20\" y=\"20\" width=\"200\" height=\"20\"><text font=\"letterica16\"/></center_caption>";
    if ((pb5 >> 4) % 4 != 0)
        xml_logs += "<period_caption x=\"300\" y=\"20\" width=\"100\" height=\"20\"><text font=\"letterica16\"/></period_caption>";
    if ((pb5 >> 6) % 4 != 0)
        xml_logs += "<period x=\"420\" y=\"20\" width=\"120\" height=\"20\"><text font=\"letterica16\"/></period>";
    if ((pb5 >> 8) % 4 != 0)
        xml_logs += "<filter_news x=\"20\" y=\"60\" width=\"16\" height=\"16\"><texture>chk</texture></filter_news>";
    if ((pb5 >> 10) % 4 != 0)
        xml_logs += "<filter_talk x=\"60\" y=\"60\" width=\"16\" height=\"16\"><texture>chk</texture></filter_talk>";
    if ((pb5 >> 12) % 4 != 0)
        xml_logs += "<btn_prev_period x=\"560\" y=\"20\" width=\"20\" height=\"20\"><texture>btn</texture></btn_prev_period>";
    if ((pb5 >> 14) % 4 != 0)
        xml_logs += "<btn_next_period x=\"590\" y=\"20\" width=\"20\" height=\"20\"><texture>btn</texture></btn_next_period>";
    xml_logs += "</w>";
    std::string xml_spots = "<w>";
    if ((pb5 >> 16) % 4 != 0)
        xml_spots += "<actor_level_spot width=\"20\" height=\"22\"><texture>chk_t</texture></actor_level_spot>";
    if ((pb5 >> 18) % 4 != 0)
        xml_spots += "<actor_level_spot_p width=\"40\" height=\"44\"><texture>btn_h</texture></actor_level_spot_p>";
    if ((pb6 >> 0) % 4 != 0)
        xml_spots += "<storyline_task_location><level_map spot=\"spot_a\"/></storyline_task_location>";
    if ((pb6 >> 2) % 4 != 0)
        xml_spots += "<spot_a width=\"24\" height=\"18\"><texture r=\"255\" g=\"128\" b=\"0\" a=\"200\">chk_e</texture></spot_a>";
    if ((pb6 >> 4) % 4 != 0)
        xml_spots += "<secondary_task_location><level_map spot=\"spot_b\"/></secondary_task_location><spot_b><texture>btn_t</texture></spot_b>";
    if ((pb6 >> 6) % 4 != 0)
        xml_spots += "<no_spot_type><level_map spot=\"spot_none\"/></no_spot_type>";
    if ((pb6 >> 8) % 4 != 0)
        xml_spots += "<bad_spot><level_map spot=\"spot_bare\"/></bad_spot><spot_bare width=\"5\" height=\"5\"/>";
    xml_spots += "</w>";
    const std::uint32_t have = next();
    if (have % 9 != 0)
        more["configs/ui/pda.xml"] = xml_pda;
    if ((have >> 4) % 7 != 0)
        more["configs/ui/pda_tasks.xml"] = xml_tasks;
    if ((have >> 8) % 7 != 0)
        more["configs/ui/pda_ranking.xml"] = xml_ranking;
    if ((have >> 12) % 7 != 0)
        more["configs/ui/pda_logs.xml"] = xml_logs;
    if ((have >> 16) % 7 != 0)
        more["configs/ui/map_spots.xml"] = xml_spots;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    // The maps: a global map and up to three levels on it.
    const std::uint32_t g = next();
    std::string game;
    if (g % 5 != 0)
    {
        game += "[global_map]\n";
        if ((g >> 3) % 4 != 0)
            game += "texture = ui\\ui_made_up_map\n";
        if ((g >> 5) % 4 != 0)
            game += (g >> 7) % 5 == 0 ? "bound_rect = 0, 0, nonsense\n" : "bound_rect = 0.0, 0.0, " + std::to_string(600 + (g >> 9) % 800) + ", " + std::to_string(600 + (g >> 14) % 800) + ".0\n";
        if ((g >> 19) % 4 != 0)
            game += "max_zoom = " + std::to_string(1 + (g >> 21) % 7) + ".5\n";
    }
    game += "[level_maps_single]\n";
    const std::uint32_t levels = next() % 4;
    std::string sections;
    for (std::uint32_t i = 0; i < levels; ++i)
    {
        const std::uint32_t l = next();
        const std::string name = "lvl" + std::to_string(i);
        game += name + " =\n";
        if (l % 6 != 0)
            sections += "[" + name + "]\nglobal_rect = " + std::to_string(50 + i * 250 + l % 100) + ".0, " + std::to_string(100 + (l >> 7) % 300) + ".0," + std::to_string(250 + i * 250 + (l >> 9) % 100) + ", " +
                        std::to_string(450 + (l >> 13) % 300) + "\n";
        if ((l >> 16) % 6 != 0)
            more["levels/" + name + "/level.ltx"] = std::string("[level_map]\n") + ((l >> 19) % 7 == 0 ? "" : "texture = map\\map_" + name + "\n") + "bound_rect = -" + std::to_string(200 + (l >> 3) % 400) +
                                                      ".5, -300.0, " + std::to_string(300 + (l >> 10) % 400) + ".0, 500.25\n";
    }
    game += sections;
    more["configs/game.ltx"] = game;
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(xml_pda) + " " + Crc(xml_tasks) + " " + Crc(xml_ranking) + " " + Crc(xml_logs) + " " + Crc(xml_spots) + " " + Crc(game) + "\n";
    DumpPdaOf(ctx, next, out, 200);
    return out;
}

// --- the inventory, search and trade windows (Ui/UiActorMenu)

// What the dump's partners hold: items of their own, made as a game's host would make them.
struct DumpHeld
{
    noolith::game::Actor* actor = nullptr;
    const noolith::game::ItemCatalogue* catalogue = nullptr;
    std::vector<std::unique_ptr<noolith::game::Item>> held;
    std::uint32_t* nextId = nullptr;
    void Hold(const std::string& section)
    {
        auto item = std::make_unique<noolith::game::Item>();
        item->id = (*nextId)++;
        item->section = section;
        item->info = catalogue->Get(section);
        if (item->info)
        {
            item->ammo = item->info->kind == noolith::game::ItemKind::Ammo ? item->info->boxSize : 0;
            item->portions = item->info->portions;
        }
        held.push_back(std::move(item));
    }
    std::vector<noolith::game::Item*> All()
    {
        std::vector<noolith::game::Item*> out;
        for (auto& i : held)
            out.push_back(i.get());
        return out;
    }
    bool Release(const noolith::game::Item* item)
    {
        for (auto it = held.begin(); it != held.end(); ++it)
            if (it->get() == item)
            {
                actor->inventory.Add(item->section, false);
                held.erase(it);
                return true;
            }
        return false;
    }
    std::string Text()
    {
        std::string text;
        for (auto& i : held)
            text += std::to_string(i->id) + " " + i->section + "\n";
        return text;
    }
};

struct DumpBody : noolith::ui::SearchPartner
{
    DumpHeld h;
    bool takes = true;
    std::vector<noolith::game::Item*> Items() override { return h.All(); }
    void Take(noolith::game::Item* item) override { h.Release(item); }
    bool Give(noolith::game::Item* item) override
    {
        if (!takes)
            return false;
        h.Hold(item->section);
        h.actor->inventory.Remove(item);
        return true;
    }
};

struct DumpTrader : noolith::ui::TradePartner
{
    DumpHeld h;
    int money = 500;
    float maxWeight = 30.0f;
    std::uint32_t refuse = 3;
    std::string* out = nullptr;
    std::vector<noolith::game::Item*> Items() override { return h.All(); }
    int Money() override { return money; }
    int Price(const noolith::game::Item* item, bool theyBuy) override { return static_cast<int>(theyBuy ? item->Cost() * 0.5f : item->Cost() * 2.0f); }
    bool Buys(const noolith::game::Item* item) override { return (item->id + static_cast<std::uint32_t>(item->section.size())) % refuse != 0; }
    float Weight() override
    {
        float total = 0.0f;
        for (auto& i : h.held)
            total += i->Weight();
        return total;
    }
    float MaxWeight() override { return maxWeight; }
    void Perform(const std::vector<noolith::game::Item*>& fromActor, const std::vector<noolith::game::Item*>& toActor, int actorGets, int actorPays) override
    {
        *out += "  deal " + std::to_string(fromActor.size()) + " " + std::to_string(toActor.size()) + " " + std::to_string(actorGets) + " " + std::to_string(actorPays) + "\n";
        for (noolith::game::Item* i : fromActor)
        {
            h.Hold(i->section);
            h.actor->inventory.Remove(i);
        }
        for (noolith::game::Item* i : toActor)
            h.Release(i);
        h.actor->money += actorGets - actorPays;
        if (money >= 0)
            money -= actorGets - actorPays;
    }
};

// The drag and drop lists that can be seen (their windows are named after their nodes).
void DumpShownLists(noolith::ui::Window* w, std::vector<noolith::ui::Window*>& lists, std::vector<noolith::ui::Window*>& cells)
{
    if (!w->IsShown())
        return;
    if (w->WindowName().compare(0, 8, "dragdrop") == 0)
        lists.push_back(w);
    if (w->WindowName() == "Cell Item")
        cells.push_back(w);
    for (noolith::ui::Window* child : w->GetChildWndList())
        DumpShownLists(child, lists, cells);
}

// The window over a game's items and a layout, through made-up doings: items added and changed,
// the three modes, double clicks, right clicks and their menu, drags, the buttons, keys, time.
void DumpActorMenuOf(noolith::ui::Context& ctx, const noolith::Ini& system, const std::function<bool(const std::string&, std::string&)>& readConfig, const Next& next, std::string& out, int steps)
{
    using namespace noolith::game;
    using namespace noolith::ui;
    static const char* const buttonNames[6] = {"exit_button", "takeall_button", "trade_buy_button", "trade_sell_button", "take_all_btn", "button"};
    ItemCatalogue catalogue(&system);
    std::vector<std::string> pool;
    for (const auto& section : system.Sections())
        if (catalogue.Get(section->name))
            pool.push_back(section->name);
    Actor actor;
    actor.NewGame(catalogue, readConfig);
    std::uint32_t nextId = 9000;
    DumpBody body, box;
    DumpTrader trader;
    for (DumpHeld* h : {&body.h, &box.h, &trader.h})
    {
        h->actor = &actor;
        h->catalogue = &catalogue;
        h->nextId = &nextId;
    }
    body.name = "st_ok";
    body.community = "stalker";
    body.icon = "chk_e";
    box.person = false;
    trader.name = "Sidorovich";
    trader.community = "trader";
    trader.icon = "btn_e";
    trader.out = &out;
    const std::uint32_t start = next();
    for (std::uint32_t i = 0; i < 6 + start % 8 && !pool.empty(); ++i)
    {
        const std::uint32_t a = next();
        const std::string& section = pool[a % pool.size()];
        switch ((a >> 16) % 4)
        {
        case 0: body.h.Hold(section); break;
        case 1: trader.h.Hold(section); break;
        case 2: box.h.Hold(section); break;
        default: actor.inventory.Add(section, (a >> 18) % 2 != 0); break;
        }
    }
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    DialogHolder holder;
    ActorMenu* menu = new ActorMenu();
    menu->showMessage = [&out](const std::string& text, const std::string& customStatic) { out += "  message " + text + " " + customStatic + "\n"; };
    menu->onDrop = [&out](const Item& i) { out += "  drop " + i.section + " " + std::to_string(i.ammo) + " " + Num(i.condition) + "\n"; };
    if ((start >> 10) % 2 != 0)
        menu->playSound = [&out](const std::string& sound) { out += "  play " + sound + "\n"; };
    const bool ok = menu->Init();
    menu->SetActor(&actor);
    std::string tree;
    DumpTreeOf(menu, 0, tree);
    out += "init " + std::to_string(ok) + " pool " + std::to_string(pool.size()) + " items " + std::to_string(actor.inventory.All().size()) + "\n" + tree;
    const auto report = [&] {
        menu->Update();
        ctx.draw.Clear();
        if (menu->IsShown())
            holder.DoRenderDialogs();
        else
            menu->Draw();
        tree.clear();
        DumpTreeOf(menu, 0, tree);
        std::string inventory;
        for (const Item* i : actor.inventory.All())
            inventory += std::to_string(i->id) + " " + i->section + " " + std::to_string(static_cast<int>(i->place)) + " " + std::to_string(i->slot) + " " + std::to_string(i->ammo) + " " + std::to_string(i->portions) + " " +
                         Num(i->condition) + "\n";
        out += " shown " + std::to_string(menu->IsShown()) + " open " + std::to_string(holder.OpenCount()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " tree " + Crc(tree) +
               " inventory " + std::to_string(actor.inventory.All().size()) + " " + Crc(inventory) + " held " + std::to_string(body.h.held.size()) + " " + std::to_string(box.h.held.size()) + " " +
               std::to_string(trader.h.held.size()) + " " + Crc(body.h.Text() + "|" + box.h.Text() + "|" + trader.h.Text()) + " money " + std::to_string(actor.money) + " " + std::to_string(trader.money) + " quick " +
               actor.quickSlots[0] + "|" + actor.quickSlots[1] + "|" + actor.quickSlots[2] + "|" + actor.quickSlots[3] + " active " + std::to_string(actor.activeSlot) + " mode " +
               std::to_string(menu->Search() == &body ? 1 : menu->Search() == &box ? 2 : 0) + std::to_string(menu->Trade() != nullptr) + "\n";
    };
    // A point in one of the lists (more often near its start, where the items lie), or anywhere.
    const auto at = [&](std::uint32_t m) {
        std::vector<Window*> lists, cells;
        DumpShownLists(menu, lists, cells);
        if (lists.empty() || m % 8 == 7)
            return Vec2(static_cast<float>((m >> 5) % 1024), static_cast<float>((m >> 15) % 512));
        if (m % 8 < 4 && !cells.empty())
        {
            // on an item
            const Rect c = cells[(m >> 3) % cells.size()]->GetAbsoluteRect();
            return Vec2(c.x1 + 1.0f + static_cast<float>((m >> 14) % 8), c.y1 + 1.0f + static_cast<float>((m >> 17) % 8));
        }
        const Rect r = lists[(m >> 3) % lists.size()]->GetAbsoluteRect();
        float fx = static_cast<float>((m >> 5) % 64) / 64.0f;
        float fy = static_cast<float>((m >> 11) % 64) / 64.0f;
        if ((m >> 17) % 4 != 0)
        {
            fx = fx * 0.25f;
            fy = fy * 0.125f;
        }
        const float dx = fx * (r.x2 - r.x1);
        const float dy = fy * (r.y2 - r.y1);
        return Vec2(r.x1 + dx, r.y1 + dy);
    };
    const auto mouse = [&](const Vec2& p, int action) {
        ctx.cursor = p;
        const bool handled = menu->OnMouseAction(p.x, p.y, action);
        out += handled ? "1" : "0";
    };
    report();
    for (int step = 0; step < steps && ok; ++step)
    {
        const std::uint32_t n = next();
        const std::uint32_t m = next();
        const std::uint32_t k = next();
        const std::uint32_t what = n % 16;
        const std::vector<Item*> all = actor.inventory.All();
        out += "step " + std::to_string(step) + " " + std::to_string(what) + " ";
        // (Mostly open: a closed window does little.)
        if (!menu->IsShown() && (n >> 8) % 4 != 0)
            holder.StartDialog(menu, true);
        if (what == 0)
        {
            if (!pool.empty() && all.size() < 40)
            {
                const Item* added = actor.inventory.Add(pool[m % pool.size()], (k & 1) != 0);
                out += "add " + std::to_string(added ? added->id : 0);
                menu->UpdateContents();
            }
        }
        else if (what == 1)
        {
            if (!menu->IsShown())
                holder.StartDialog(menu, true);
            else if (m % 3 == 0)
                menu->HideDialog();
        }
        else if (what == 2)
        {
            switch (m % 5)
            {
            case 0:
                menu->SetSearch(nullptr);
                menu->SetTrade(nullptr);
                break;
            case 1: menu->SetSearch(&body); break;
            case 2: menu->SetSearch(&box); break;
            default: menu->SetTrade(&trader); break;
            }
        }
        else if (what == 3)
        {
            const Vec2 p = at(m);
            ctx.cursor = p;
            menu->Update();
            mouse(p, WINDOW_MOUSE_MOVE);
            mouse(p, WINDOW_LBUTTON_DOWN);
            mouse(p, WINDOW_LBUTTON_UP);
            mouse(p, WINDOW_LBUTTON_DB_CLICK);
            mouse(p, WINDOW_LBUTTON_UP);
        }
        else if (what == 4)
        {
            const Vec2 p = at(m);
            ctx.cursor = p;
            menu->Update();
            mouse(p, WINDOW_MOUSE_MOVE);
            mouse(p, WINDOW_RBUTTON_DOWN);
        }
        else if (what == 5)
        {
            Vec2 p = at(m);
            Window* props = menu->FindChild("property_box");
            if (props && props->IsShown())
            {
                const Rect r = props->GetAbsoluteRect();
                const float dx = static_cast<float>(k % 100) / 100.0f * (r.x2 - r.x1);
                const float dy = static_cast<float>((k >> 7) % 100) / 100.0f * (r.y2 - r.y1);
                p = Vec2(r.x1 + dx, r.y1 + dy);
            }
            mouse(p, WINDOW_MOUSE_MOVE);
            mouse(p, WINDOW_LBUTTON_DOWN);
            mouse(p, WINDOW_LBUTTON_UP);
        }
        else if (what == 6)
        {
            const Vec2 a = at(m);
            const Vec2 b = at(k);
            ctx.cursor = a;
            menu->Update();
            mouse(a, WINDOW_MOUSE_MOVE);
            ctx.mouseDown[0] = true;
            mouse(a, WINDOW_LBUTTON_DOWN);
            mouse(Vec2((a.x + b.x) * 0.5f, (a.y + b.y) * 0.5f), WINDOW_MOUSE_MOVE);
            menu->Update();
            mouse(b, WINDOW_MOUSE_MOVE);
            ctx.mouseDown[0] = false;
            if ((n >> 4) % 8 == 0)
            {
                if (menu->IsShown())
                    menu->HideDialog();
                else
                    holder.StartDialog(menu, true);
            }
            mouse(b, WINDOW_LBUTTON_UP);
        }
        else if (what == 7)
        {
            ActorCondition& c = actor.condition;
            c.health = static_cast<float>(m % 101) / 100.0f;
            c.power = static_cast<float>((m >> 7) % 101) / 100.0f;
            c.bleeding = k % 5 == 0 ? 0.0f : static_cast<float>((k >> 3) % 100) / 100.0f;
            c.radiation = (k >> 10) % 4 == 0 ? 0.0f : static_cast<float>((k >> 12) % 100) / 100.0f;
            actor.money = static_cast<int>((m >> 14) % 1000);
            actor.name = (n >> 4) % 2 == 0 ? "st_ok" : "Strelok";
            actor.icon = (n >> 5) % 3 == 0 ? "" : (n >> 5) % 3 == 1 ? "chk_e" : "btn_e";
        }
        else if (what == 8)
        {
            mouse(at(m), WINDOW_MOUSE_MOVE);
            menu->Update();
            ctx.timeMs += 100 + k % 1200;
        }
        else if (what == 9)
            ctx.timeMs += k % 2000;
        else if (what == 10)
        {
            static const int diks[8] = {0x01, 0x17, 0x1C, 0x1C, 0x39, 0x1C, 0x39, 0x17};
            menu->inventoryKey = (m >> 4) % 2 == 0 ? 0x17 : 0;
            const bool handled = menu->OnKeyboardAction(diks[m % 8], (m >> 6) % 4 == 0 ? WINDOW_KEY_RELEASED : WINDOW_KEY_PRESSED);
            out += "key " + std::to_string(handled);
        }
        else if (what == 11)
        {
            if (Window* button = menu->FindChild(buttonNames[m % 6]))
            {
                const Rect r = button->GetAbsoluteRect();
                const Vec2 p((r.x1 + r.x2) * 0.5f, (r.y1 + r.y2) * 0.5f);
                ctx.cursor = p;
                menu->Update();
                mouse(p, WINDOW_MOUSE_MOVE);
                mouse(p, WINDOW_LBUTTON_DOWN);
                mouse(p, WINDOW_LBUTTON_UP);
            }
        }
        else if (what == 12)
        {
            if (!all.empty())
            {
                Item* item = all[m % all.size()];
                item->condition = static_cast<float>(k % 101) / 100.0f;
                if ((k >> 7) % 3 == 0 && item->info && item->info->portions > 1)
                    item->portions = 1 + static_cast<int>((k >> 9) % static_cast<std::uint32_t>(item->info->portions));
                menu->UpdateContents();
            }
        }
        else if (what == 13)
        {
            trader.money = m % 3 == 0 ? -1 : static_cast<int>((m >> 2) % 3000);
            trader.maxWeight = static_cast<float>(k % 60);
            body.takes = (k >> 6) % 4 != 0;
            box.takes = (k >> 6) % 8 != 1;
            trader.refuse = 2 + (k >> 8) % 4;
            if ((k >> 10) % 2 == 0 && !pool.empty())
            {
                DumpHeld& h = (k >> 11) % 3 == 0 ? body.h : (k >> 11) % 3 == 1 ? box.h : trader.h;
                if (h.held.size() < 12)
                    h.Hold(pool[(m >> 5) % pool.size()]);
            }
            menu->UpdateContents();
        }
        else if (what == 14)
        {
            actor.quickSlots[m % 4] = k % 5 == 0 || pool.empty() ? std::string() : !all.empty() && k % 2 != 0 ? all[(k >> 3) % all.size()]->section : pool[(k >> 3) % pool.size()];
            menu->UpdateContents();
        }
        else
        {
            const Vec2 p(static_cast<float>(m % 1024), static_cast<float>((m >> 10) % 768));
            mouse(p, WINDOW_MOUSE_MOVE);
            mouse(p, WINDOW_LBUTTON_DOWN);
            mouse(p, WINDOW_LBUTTON_UP);
        }
        out += "\n";
        report();
    }
    for (const std::string& w : ctx.Warnings())
        out += "warning " + w + "\n";
    delete menu;
    ctx.playSound = nullptr;
}

std::string DumpActorMenus(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    const auto readConfig = [&configs](const std::string& path, std::string& text) {
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + path), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpActorMenuOf(ctx, system, readConfig, next, out, 300);
    return out;
}

std::string DumpActorMenuSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t ab0 = next();
    const std::uint32_t ab1 = next();
    const std::uint32_t ab2 = next();
    const std::uint32_t ab3 = next();
    const std::uint32_t ab4 = next();
    const std::uint32_t ab5 = next();
    const std::uint32_t ab6 = next();
    const std::uint32_t ab7 = next();
    const std::uint32_t ab8 = next();
    const std::uint32_t ab9 = next();
    const std::uint32_t ab10 = next();
    const std::uint32_t ab11 = next();
    const std::uint32_t ab12 = next();
    const std::uint32_t ab13 = next();
    const std::uint32_t ab14 = next();
    const std::uint32_t ab15 = next();
    const std::uint32_t ab16 = next();
    std::string xml_menu = "<w>";
    if ((ab0 >> 0) % 4 != 0)
        xml_menu += "<main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>";
    if ((ab0 >> 2) % 4 != 0)
        xml_menu += "<left_background x=\"0\" y=\"0\" width=\"340\" height=\"768\"><texture>box</texture></left_background>";
    if ((ab0 >> 4) % 4 != 0)
    {
        xml_menu += "<actor_ch_info x=\"700\" y=\"10\" width=\"300\" height=\"90\">";
        if ((ab0 >> 6) % 4 != 0)
            xml_menu += "<name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"><text font=\"letterica16\"/></name_static>";
        if ((ab0 >> 8) % 4 != 0)
            xml_menu += "<community_static x=\"10\" y=\"36\" width=\"140\" height=\"14\"><text font=\"letterica16\"/></community_static>";
        if ((ab0 >> 10) % 4 != 0)
            xml_menu += "<icon x=\"197\" y=\"1\" width=\"100\" height=\"87\"></icon>";
        xml_menu += "</actor_ch_info>";
    }
    if ((ab0 >> 12) % 4 != 0)
        xml_menu += "<actor_money_static x=\"860\" y=\"95\" width=\"130\" height=\"20\"><text font=\"letterica16\"/></actor_money_static>";
    if ((ab0 >> 14) % 4 != 0)
    {
        xml_menu += "<partner_ch_info x=\"11\" y=\"10\" width=\"300\" height=\"90\">";
        if ((ab0 >> 16) % 4 != 0)
            xml_menu += "<name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"><text font=\"letterica16\"/></name_static>";
        if ((ab0 >> 18) % 4 != 0)
            xml_menu += "<community_static x=\"10\" y=\"36\" width=\"140\" height=\"14\"><text font=\"letterica16\"/></community_static>";
        if ((ab1 >> 0) % 4 != 0)
            xml_menu += "<icon x=\"197\" y=\"1\" width=\"100\" height=\"87\"><deadbody r=\"255\" g=\"160\" b=\"160\" a=\"205\"/></icon>";
        xml_menu += "</partner_ch_info>";
    }
    if ((ab1 >> 2) % 4 != 0)
        xml_menu += "<inv_slot2_highlight x=\"358\" y=\"118\" width=\"90\" height=\"50\"><texture>btn_h</texture></inv_slot2_highlight>";
    if ((ab1 >> 4) % 4 != 0)
        xml_menu += "<inv_slot3_highlight x=\"458\" y=\"118\" width=\"210\" height=\"90\"><texture>btn_h</texture></inv_slot3_highlight>";
    if ((ab1 >> 6) % 4 != 0)
        xml_menu += "<outfit_slot_highlight x=\"358\" y=\"218\" width=\"90\" height=\"130\"><texture>btn_h</texture></outfit_slot_highlight>";
    if ((ab1 >> 8) % 4 != 0)
        xml_menu += "<helmet_slot_highlight x=\"458\" y=\"218\" width=\"90\" height=\"90\"><texture>btn_h</texture></helmet_slot_highlight>";
    if ((ab1 >> 10) % 4 != 0)
        xml_menu += "<detector_slot_highlight x=\"558\" y=\"218\" width=\"90\" height=\"50\"><texture>btn_h</texture></detector_slot_highlight>";
    if ((ab1 >> 12) % 4 != 0)
        xml_menu += "<quick_slot_highlight x=\"358\" y=\"418\" width=\"44\" height=\"44\" dx=\"46\"><texture>chk_t</texture></quick_slot_highlight>";
    if ((ab1 >> 14) % 4 != 0)
        xml_menu += "<artefact_slot_highlight x=\"358\" y=\"358\" width=\"44\" height=\"44\" dx=\"41\"><texture>chk_t</texture></artefact_slot_highlight>";
    if ((ab1 >> 16) % 4 != 0)
        xml_menu += "<quick_slot1_text x=\"360\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot1_text>";
    if ((ab1 >> 18) % 4 != 0)
        xml_menu += "<quick_slot2_text x=\"406\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot2_text>";
    if ((ab2 >> 0) % 4 != 0)
        xml_menu += "<quick_slot3_text x=\"452\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot3_text>";
    if ((ab2 >> 2) % 4 != 0)
        xml_menu += "<quick_slot4_text x=\"498\" y=\"465\" width=\"40\" height=\"14\"><text font=\"letterica16\"/></quick_slot4_text>";
    if ((ab2 >> 4) % 4 != 0)
        xml_menu += "<progess_bar_weapon1 x=\"360\" y=\"170\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_weapon1>";
    if ((ab2 >> 6) % 4 != 0)
        xml_menu += "<progess_bar_weapon2 x=\"460\" y=\"205\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_weapon2>";
    if ((ab2 >> 8) % 4 != 0)
        xml_menu += "<progess_bar_outfit x=\"360\" y=\"345\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_outfit>";
    if ((ab2 >> 10) % 4 != 0)
        xml_menu += "<progess_bar_helmet x=\"460\" y=\"305\" width=\"80\" height=\"5\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progess_bar_helmet>";
    if ((ab2 >> 12) % 4 != 0)
        xml_menu += "<actor_weight_caption x=\"700\" y=\"738\" width=\"60\" height=\"14\"><text font=\"letterica16\"/></actor_weight_caption>";
    if ((ab2 >> 14) % 4 != 0)
        xml_menu += "<actor_weight x=\"770\" y=\"738\" width=\"60\" height=\"14\"><text font=\"letterica16\"/></actor_weight>";
    if ((ab2 >> 16) % 4 != 0)
        xml_menu += "<actor_weight_max x=\"840\" y=\"738\" width=\"100\" height=\"14\"><text font=\"letterica16\"/></actor_weight_max>";
    if ((ab2 >> 18) % 4 != 0)
        xml_menu += "<belt_list_over x=\"360\" y=\"360\" width=\"41\" height=\"41\" dx=\"41\"><texture>chk_e</texture></belt_list_over>";
    if ((ab3 >> 0) % 4 != 0)
        xml_menu += "<helmet_over x=\"460\" y=\"220\" width=\"82\" height=\"82\"><texture>box</texture></helmet_over>";
    if ((ab3 >> 2) % 4 != 0)
        xml_menu += "<dragdrop_pistol x=\"360\" y=\"120\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\" condition_progress_bar=\"1\"/>";
    if ((ab3 >> 4) % 4 != 0)
        xml_menu += "<dragdrop_automatic x=\"460\" y=\"120\" width=\"209\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"2\"/>";
    if ((ab3 >> 6) % 4 != 0)
        xml_menu += "<dragdrop_outfit x=\"360\" y=\"220\" width=\"86\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"3\"/>";
    if ((ab3 >> 8) % 4 != 0)
        xml_menu += "<dragdrop_helmet x=\"460\" y=\"220\" width=\"86\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"2\"/>";
    if ((ab3 >> 10) % 4 != 0)
        xml_menu += "<dragdrop_detector x=\"560\" y=\"220\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/>";
    if ((ab3 >> 12) % 4 != 0)
        xml_menu += "<dragdrop_belt x=\"360\" y=\"360\" width=\"209\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"1\"/>";
    if ((ab3 >> 14) % 4 != 0)
        xml_menu += "<dragdrop_bag x=\"702\" y=\"119\" width=\"291\" height=\"578\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab3 >> 16) % 4 != 0)
        xml_menu += "<dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/>";
    if ((ab3 >> 18) % 4 != 0)
        xml_menu += "<dragdrop_quick_slots x=\"360\" y=\"420\" width=\"168\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"4\" rows_num=\"1\" cell_sp_x=\"5\"/>";
    if ((ab4 >> 0) % 4 != 0)
        xml_menu += "<dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"291\" height=\"578\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"14\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab4 >> 2) % 4 != 0)
        xml_menu += "<dragdrop_actor_trade x=\"703\" y=\"114\" width=\"291\" height=\"168\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"4\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab4 >> 4) % 4 != 0)
        xml_menu += "<dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"291\" height=\"373\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"9\" unlimited=\"1\" group_similar=\"1\" condition_progress_bar=\"1\"/>";
    if ((ab4 >> 6) % 4 != 0)
        xml_menu += "<dragdrop_partner_trade x=\"21\" y=\"114\" width=\"291\" height=\"168\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"4\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab4 >> 8) % 4 != 0)
        xml_menu += "<dragdrop_partner_bag x=\"21\" y=\"340\" width=\"291\" height=\"373\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"9\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab4 >> 10) % 4 != 0)
        xml_menu += "<exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"><texture>btn</texture></exit_button>";
    if ((ab4 >> 12) % 4 != 0)
        xml_menu += "<partner_weight_caption x=\"200\" y=\"738\" width=\"90\" height=\"14\"><text font=\"letterica16\"/></partner_weight_caption>";
    if ((ab4 >> 14) % 4 != 0)
        xml_menu += "<partner_weight x=\"300\" y=\"738\" width=\"45\" height=\"14\"><text font=\"letterica16\"/></partner_weight>";
    if ((ab4 >> 16) % 4 != 0)
        xml_menu += "<takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"><texture>btn</texture></takeall_button>";
    if ((ab4 >> 18) % 4 != 0)
        xml_menu += "<partner_money_static x=\"66\" y=\"95\" width=\"130\" height=\"20\"><text font=\"letterica16\"/></partner_money_static>";
    if ((ab5 >> 0) % 4 != 0)
    {
        xml_menu += "<left_delimiter x=\"0\" y=\"226\" width=\"341\" height=\"60\">";
        if ((ab5 >> 2) % 4 != 0)
            xml_menu += "<trade_caption x=\"10\" y=\"5\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></trade_caption>";
        if ((ab5 >> 4) % 4 != 0)
            xml_menu += "<trade_price x=\"207\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_price>";
        if ((ab5 >> 6) % 4 != 0)
            xml_menu += "<trade_weight_max x=\"270\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_weight_max>";
        xml_menu += "</left_delimiter>";
    }
    if ((ab5 >> 8) % 4 != 0)
    {
        xml_menu += "<right_delimiter x=\"683\" y=\"226\" width=\"341\" height=\"60\">";
        if ((ab5 >> 10) % 4 != 0)
            xml_menu += "<trade_caption x=\"10\" y=\"5\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></trade_caption>";
        if ((ab5 >> 12) % 4 != 0)
            xml_menu += "<trade_price x=\"207\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_price>";
        if ((ab5 >> 14) % 4 != 0)
            xml_menu += "<trade_weight_max x=\"270\" y=\"30\" width=\"60\" height=\"16\"><text font=\"letterica16\"/></trade_weight_max>";
        xml_menu += "</right_delimiter>";
    }
    if ((ab5 >> 16) % 4 != 0)
        xml_menu += "<trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_buy_button>";
    if ((ab5 >> 18) % 4 != 0)
        xml_menu += "<trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_sell_button>";
    if ((ab6 >> 0) % 4 != 0)
    {
        xml_menu += "<actor_state_info x=\"360\" y=\"490\" width=\"320\" height=\"240\">";
        if ((ab6 >> 2) % 4 != 0)
        {
            xml_menu += "<health_state x=\"0\" y=\"0\" width=\"300\" height=\"20\">";
            if ((ab6 >> 4) % 4 != 0)
                xml_menu += "<state_progress x=\"10\" y=\"5\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            xml_menu += "</health_state>";
        }
        if ((ab6 >> 6) % 4 != 0)
        {
            xml_menu += "<bleeding_state x=\"0\" y=\"25\" width=\"100\" height=\"30\">";
            if ((ab6 >> 8) % 4 != 0)
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon>";
            if ((ab6 >> 10) % 4 != 0)
                xml_menu += "<icon2 x=\"30\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon2>";
            if ((ab6 >> 12) % 4 != 0)
                xml_menu += "<icon3 x=\"60\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_e</texture></icon3>";
            xml_menu += "</bleeding_state>";
        }
        if ((ab6 >> 14) % 4 != 0)
        {
            xml_menu += "<radiation_state x=\"110\" y=\"25\" width=\"100\" height=\"30\">";
            if ((ab6 >> 16) % 4 != 0)
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon>";
            if ((ab6 >> 18) % 4 != 0)
                xml_menu += "<icon2 x=\"30\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon2>";
            if ((ab7 >> 0) % 4 != 0)
                xml_menu += "<icon3 x=\"60\" y=\"0\" width=\"28\" height=\"28\"><texture>chk_t</texture></icon3>";
            xml_menu += "</radiation_state>";
        }
        if ((ab7 >> 2) % 4 != 0)
            xml_menu += "<radia_sensor x=\"0\" y=\"60\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></radia_sensor>";
        if ((ab7 >> 4) % 4 != 0)
            xml_menu += "<acid_sensor x=\"150\" y=\"60\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"80\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></acid_sensor>";
        if ((ab7 >> 6) % 4 != 0)
            xml_menu += "<shock_sensor x=\"0\" y=\"100\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"110\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></shock_sensor>";
        if ((ab7 >> 8) % 4 != 0)
            xml_menu += "<fire_sensor x=\"150\" y=\"100\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></fire_sensor>";
        if ((ab7 >> 10) % 4 != 0)
            xml_menu += "<psi_sensor x=\"0\" y=\"140\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"170\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></psi_sensor>";
        if ((ab7 >> 12) % 4 != 0)
            xml_menu += "<wound_sensor x=\"150\" y=\"140\" width=\"140\" height=\"36\"><icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"200\"><text font=\"letterica16\"/></icon><state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress></wound_sensor>";
        if ((ab7 >> 14) % 4 != 0)
        {
            xml_menu += "<fire_wound_sensor x=\"0\" y=\"180\" width=\"140\" height=\"36\">";
            if ((ab7 >> 16) % 4 != 0)
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"10\"><text font=\"letterica16\"/></icon>";
            if ((ab7 >> 18) % 4 != 0)
                xml_menu += "<state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            xml_menu += "</fire_wound_sensor>";
        }
        if ((ab8 >> 0) % 4 != 0)
        {
            xml_menu += "<power_sensor x=\"150\" y=\"180\" width=\"140\" height=\"36\">";
            if ((ab8 >> 2) % 4 != 0)
                xml_menu += "<icon x=\"0\" y=\"0\" width=\"30\" height=\"30\" magnitude=\"10\"><text font=\"letterica16\"/></icon>";
            if ((ab8 >> 4) % 4 != 0)
                xml_menu += "<state_progress x=\"40\" y=\"10\" width=\"90\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></state_progress>";
            xml_menu += "</power_sensor>";
        }
        xml_menu += "</actor_state_info>";
    }
    if ((ab8 >> 6) % 4 != 0)
    {
        xml_menu += "<action_sounds>";
        if ((ab8 >> 8) % 4 != 0)
            xml_menu += "<snd_open>interface\\open</snd_open>";
        if ((ab8 >> 10) % 4 != 0)
            xml_menu += "<snd_close>interface\\close</snd_close>";
        if ((ab8 >> 12) % 4 != 0)
            xml_menu += "<snd_item_to_slot>interface\\item_to_slot</snd_item_to_slot>";
        if ((ab8 >> 14) % 4 != 0)
            xml_menu += "<snd_item_to_belt>interface\\item_to_belt</snd_item_to_belt>";
        if ((ab8 >> 16) % 4 != 0)
            xml_menu += "<snd_item_to_ruck>interface\\item_to_ruck</snd_item_to_ruck>";
        if ((ab8 >> 18) % 4 != 0)
            xml_menu += "<snd_properties>interface\\properties</snd_properties>";
        if ((ab9 >> 0) % 4 != 0)
            xml_menu += "<snd_drop_item>interface\\drop_item</snd_drop_item>";
        if ((ab9 >> 2) % 4 != 0)
            xml_menu += "<snd_attach_addon>interface\\attach_addon</snd_attach_addon>";
        if ((ab9 >> 4) % 4 != 0)
            xml_menu += "<snd_detach_addon>interface\\detach_addon</snd_detach_addon>";
        if ((ab9 >> 6) % 4 != 0)
            xml_menu += "<snd_item_use>interface\\item_use</snd_item_use>";
        xml_menu += "</action_sounds>";
    }
    if ((ab9 >> 8) % 4 != 0)
    {
        xml_menu += "<properties_box>";
        if ((ab9 >> 10) % 4 != 0)
            xml_menu += "<texture>frm</texture>";
        if ((ab9 >> 12) % 4 != 0)
        {
            xml_menu += "<list item_height=\"20\" left_ident=\"12\" right_ident=\"6\" bottom_indent=\"4\">";
            if ((ab9 >> 14) % 4 != 0)
                xml_menu += "<font font=\"graffiti22\" r=\"200\" g=\"100\" b=\"50\"/>";
            if ((ab9 >> 16) % 4 != 0)
                xml_menu += "<font_s font=\"letterica16\" r=\"250\" g=\"250\" b=\"0\"/>";
            xml_menu += "</list>";
        }
        xml_menu += "</properties_box>";
    }
    xml_menu += "</w>";
    std::string xml_item = "<w>";
    if ((ab9 >> 18) % 4 != 0)
        xml_item += "<main_frame x=\"0\" y=\"0\" width=\"300\" height=\"120\" delay=\"300\"/>";
    if ((ab10 >> 0) % 4 != 0)
        xml_item += "<background_frame x=\"0\" y=\"0\" width=\"300\" height=\"120\"><texture>frm</texture></background_frame>";
    if ((ab10 >> 2) % 4 != 0)
        xml_item += "<static_name x=\"10\" y=\"10\" width=\"280\" height=\"18\"><text font=\"graffiti22\"/></static_name>";
    if ((ab10 >> 4) % 4 != 0)
        xml_item += "<static_weight x=\"10\" y=\"30\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></static_weight>";
    if ((ab10 >> 6) % 4 != 0)
        xml_item += "<static_cost x=\"150\" y=\"30\" width=\"100\" height=\"16\"><text font=\"letterica16\"/></static_cost>";
    if ((ab10 >> 8) % 4 != 0)
        xml_item += "<description_line x=\"10\" y=\"50\" width=\"280\" height=\"3\"><texture>slider</texture></description_line>";
    if ((ab10 >> 10) % 4 != 0)
    {
        xml_item += "<descr_list x=\"12\" y=\"60\" width=\"270\" height=\"60\">";
        if ((ab10 >> 12) % 4 != 0)
            xml_item += "<font font=\"letterica16\" r=\"180\" g=\"180\" b=\"180\"/>";
        xml_item += "</descr_list>";
    }
    xml_item += "</w>";
    std::string xml_inv = "<w>";
    if ((ab10 >> 14) % 4 != 0)
        xml_inv += "<belt_slots x=\"300\" y=\"600\" width=\"300\" height=\"60\"><texture>box</texture></belt_slots>";
    if ((ab10 >> 16) % 4 != 0)
        xml_inv += "<back x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><texture>box</texture></back>";
    if ((ab10 >> 18) % 4 != 0)
        xml_inv += "<bottom_static x=\"0\" y=\"700\" width=\"1024\" height=\"68\"></bottom_static>";
    if ((ab11 >> 0) % 4 != 0)
        xml_inv += "<bag_static x=\"640\" y=\"100\" width=\"360\" height=\"560\"><texture>frm</texture></bag_static>";
    if ((ab11 >> 2) % 4 != 0)
        xml_inv += "<money_static x=\"700\" y=\"70\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></money_static>";
    if ((ab11 >> 4) % 4 != 0)
        xml_inv += "<descr_static x=\"20\" y=\"400\" width=\"300\" height=\"300\"></descr_static>";
    if ((ab11 >> 6) % 4 != 0)
    {
        xml_inv += "<progress_background x=\"20\" y=\"20\" width=\"300\" height=\"80\">";
        if ((ab11 >> 8) % 4 != 0)
            xml_inv += "<progress_bar_health x=\"10\" y=\"10\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_health>";
        if ((ab11 >> 10) % 4 != 0)
            xml_inv += "<progress_bar_psy x=\"10\" y=\"30\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_psy>";
        if ((ab11 >> 12) % 4 != 0)
            xml_inv += "<progress_bar_radiation x=\"10\" y=\"50\" width=\"200\" height=\"10\" horz=\"1\" min=\"0\" max=\"1\"><progress><texture>slider</texture></progress></progress_bar_radiation>";
        xml_inv += "</progress_background>";
    }
    if ((ab11 >> 14) % 4 != 0)
        xml_inv += "<dragdrop_bag x=\"20\" y=\"20\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab11 >> 16) % 4 != 0)
        xml_inv += "<dragdrop_belt x=\"300\" y=\"605\" width=\"209\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"1\"/>";
    if ((ab11 >> 18) % 4 != 0)
        xml_inv += "<dragdrop_outfit x=\"360\" y=\"220\" width=\"86\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"3\"/>";
    if ((ab12 >> 0) % 4 != 0)
        xml_inv += "<dragdrop_pistol x=\"360\" y=\"120\" width=\"86\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/>";
    if ((ab12 >> 2) % 4 != 0)
        xml_inv += "<dragdrop_automatic x=\"360\" y=\"400\" width=\"209\" height=\"86\" cell_width=\"41\" cell_height=\"41\" cols_num=\"5\" rows_num=\"2\"/>";
    if ((ab12 >> 4) % 4 != 0)
        xml_inv += "<exit_button x=\"900\" y=\"720\" width=\"100\" height=\"24\"><texture>btn</texture></exit_button>";
    if ((ab12 >> 6) % 4 != 0)
    {
        xml_inv += "<action_sounds>";
        if ((ab12 >> 8) % 4 != 0)
            xml_inv += "<snd_open>interface\\soc_open</snd_open>";
        if ((ab12 >> 10) % 4 != 0)
            xml_inv += "<snd_close>interface\\soc_close</snd_close>";
        if ((ab12 >> 12) % 4 != 0)
            xml_inv += "<snd_item_to_slot>interface\\soc_item_to_slot</snd_item_to_slot>";
        if ((ab12 >> 14) % 4 != 0)
            xml_inv += "<snd_item_to_ruck>interface\\soc_item_to_ruck</snd_item_to_ruck>";
        if ((ab12 >> 16) % 4 != 0)
            xml_inv += "<snd_drop_item>interface\\soc_drop_item</snd_drop_item>";
        if ((ab12 >> 18) % 4 != 0)
            xml_inv += "<snd_item_use>interface\\soc_item_use</snd_item_use>";
        xml_inv += "</action_sounds>";
    }
    if ((ab13 >> 0) % 4 != 0)
        xml_inv += "<properties_box><texture>frm</texture></properties_box>";
    xml_inv += "</w>";
    std::string xml_car = "<w>";
    if ((ab13 >> 2) % 4 != 0)
        xml_car += "<top_background x=\"0\" y=\"0\" width=\"1024\" height=\"120\"><texture>box</texture></top_background>";
    if ((ab13 >> 4) % 4 != 0)
        xml_car += "<bottom_background x=\"0\" y=\"120\" width=\"1024\" height=\"648\"></bottom_background>";
    if ((ab13 >> 6) % 4 != 0)
        xml_car += "<static_icon x=\"20\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    if ((ab13 >> 8) % 4 != 0)
        xml_car += "<static_icon x=\"700\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    if ((ab13 >> 10) % 4 != 0)
        xml_car += "<our_bag_static x=\"20\" y=\"130\" width=\"330\" height=\"560\"></our_bag_static>";
    if ((ab13 >> 12) % 4 != 0)
        xml_car += "<others_bag_static x=\"660\" y=\"130\" width=\"330\" height=\"560\"></others_bag_static>";
    if ((ab13 >> 14) % 4 != 0)
        xml_car += "<frame_window x=\"360\" y=\"130\" width=\"290\" height=\"400\"><texture>frm</texture></frame_window>";
    if ((ab13 >> 16) % 4 != 0)
        xml_car += "<dragdrop_list_our x=\"10\" y=\"10\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab13 >> 18) % 4 != 0)
        xml_car += "<dragdrop_list_other x=\"10\" y=\"10\" width=\"291\" height=\"496\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"12\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab14 >> 0) % 4 != 0)
        xml_car += "<take_all_btn x=\"700\" y=\"700\" width=\"200\" height=\"24\"><texture>btn</texture></take_all_btn>";
    xml_car += "</w>";
    std::string xml_trade = "<w>";
    if ((ab14 >> 2) % 4 != 0)
        xml_trade += "<top_background x=\"0\" y=\"0\" width=\"1024\" height=\"120\"></top_background>";
    if ((ab14 >> 4) % 4 != 0)
        xml_trade += "<bottom_background x=\"0\" y=\"120\" width=\"1024\" height=\"648\"><texture>box</texture></bottom_background>";
    if ((ab14 >> 6) % 4 != 0)
        xml_trade += "<static_icon x=\"20\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    if ((ab14 >> 8) % 4 != 0)
        xml_trade += "<static_icon x=\"700\" y=\"20\" width=\"300\" height=\"90\"></static_icon>";
    if ((ab14 >> 10) % 4 != 0)
        xml_trade += "<our_bag_static x=\"20\" y=\"130\" width=\"330\" height=\"400\"></our_bag_static>";
    if ((ab14 >> 12) % 4 != 0)
        xml_trade += "<others_bag_static x=\"660\" y=\"130\" width=\"330\" height=\"400\"></others_bag_static>";
    if ((ab14 >> 14) % 4 != 0)
        xml_trade += "<static x=\"20\" y=\"540\" width=\"330\" height=\"200\"></static>";
    if ((ab14 >> 16) % 4 != 0)
        xml_trade += "<static x=\"660\" y=\"540\" width=\"330\" height=\"200\"></static>";
    if ((ab14 >> 18) % 4 != 0)
        xml_trade += "<our_money_static x=\"10\" y=\"370\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></our_money_static>";
    if ((ab15 >> 0) % 4 != 0)
        xml_trade += "<other_money_static x=\"10\" y=\"370\" width=\"150\" height=\"20\"><text font=\"letterica16\"/></other_money_static>";
    if ((ab15 >> 2) % 4 != 0)
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"332\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"8\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab15 >> 4) % 4 != 0)
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"332\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"8\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab15 >> 6) % 4 != 0)
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"3\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab15 >> 8) % 4 != 0)
        xml_trade += "<dragdrop_list x=\"10\" y=\"10\" width=\"291\" height=\"127\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" rows_num=\"3\" unlimited=\"1\" group_similar=\"1\"/>";
    if ((ab15 >> 10) % 4 != 0)
        xml_trade += "<price_mt_static x=\"5\" y=\"150\" width=\"250\" height=\"30\"/>";
    if ((ab15 >> 12) % 4 != 0)
        xml_trade += "<button x=\"400\" y=\"300\" width=\"200\" height=\"26\"><texture>btn</texture></button>";
    if ((ab15 >> 14) % 4 != 0)
        xml_trade += "<button x=\"400\" y=\"340\" width=\"200\" height=\"26\"><texture>btn</texture></button>";
    xml_trade += "</w>";
    std::string xml_tchar = "<w>";
    if ((ab15 >> 16) % 4 != 0)
        xml_tchar += "<icon_static x=\"2\" y=\"2\" width=\"80\" height=\"86\"></icon_static>";
    if ((ab15 >> 18) % 4 != 0)
        xml_tchar += "<name_static x=\"90\" y=\"10\" width=\"200\" height=\"16\"><text font=\"letterica16\"/></name_static>";
    if ((ab16 >> 0) % 4 != 0)
        xml_tchar += "<community_caption x=\"90\" y=\"30\" width=\"90\" height=\"14\"><text font=\"letterica16\"/></community_caption>";
    if ((ab16 >> 2) % 4 != 0)
        xml_tchar += "<community_static x=\"190\" y=\"30\" width=\"100\" height=\"14\"><text font=\"letterica16\"/></community_static>";
    xml_tchar += "</w>";
    const std::uint32_t f = next();
    if (f % 4 != 0)
        more["configs/ui/actor_menu.xml"] = xml_menu;
    if ((f >> 2) % 4 != 0)
        more["configs/ui/actor_menu_item.xml"] = xml_item;
    if ((f >> 4) % 8 != 0)
        more["configs/ui/inventory_new.xml"] = xml_inv;
    if ((f >> 7) % 4 != 0)
        more["configs/ui/carbody_new.xml"] = xml_car;
    if ((f >> 9) % 4 != 0)
        more["configs/ui/trade.xml"] = xml_trade;
    if ((f >> 11) % 4 != 0)
        more["configs/ui/trade_character.xml"] = xml_tchar;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    std::string strings = "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"quick_use_str_2\"><text>F2</text></string><string id=\"quick_use_str_3\"><text>LongName</text></string>";
    if ((f >> 13) % 4 != 0)
        strings += "<string id=\"st_kg\"><text>kg</text></string>";
    if ((f >> 15) % 2 != 0)
        strings += "<string id=\"st_currency\"><text>cr.</text></string>";
    if ((f >> 16) % 4 != 0)
        strings += "<string id=\"st_drop\"><text>Drop it</text></string><string id=\"st_drop_all\"><text>Drop all of them</text></string><string id=\"st_move_to_bag\"><text>To the bag</text></string>";
    if ((f >> 18) % 4 != 0)
        strings += "<string id=\"med0\"><text>A tin of something</text></string><string id=\"gun1_descr\"><text>A rifle that has seen better days and worse owners</text></string>";
    strings += "</string_table>";
    more["configs/text/eng/q.xml"] = strings;
    // A small game: food, ammunition, two guns, grenades, outfits, a helmet, a knife, artefacts,
    // a detector and papers that stay with the actor.
    const std::uint32_t g = next();
    const std::uint32_t h = next();
    std::string text = "[inventory]\nmax_belt = " + std::to_string(g % 7) + "\nmax_weight = " + std::to_string(20 + (g >> 3) % 40) + "\n[actor]\nmoney = " + std::to_string((g >> 9) % 400) + "\n";
    if ((g >> 18) % 3 != 0)
        text += "[actor_condition]\nradio_zone_max_power = 0.05\nfire_zone_max_power = 0\nmax_wound_protection = 0.9\n";
    text += "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\ncost = 30\neat_portions_num = " + std::to_string(1 + h % 3) + "\neat_satiety = 0.2\nboost_time = 3\nboost_health_restore = 0.01\n";
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\ncost = 150\neat_health = 0.3\nboost_time = 2\nboost_radiation_protection = 0.02\n";
    text += "[vodka]\nclass = II_BOTTL\ninv_grid_x = 3\ninv_grid_y = 2\ninv_grid_height = 2\ninv_weight = 0.6\ncost = 80\neat_alcohol = 0.2\n";
    text += "[bread]\nclass = S_FOOD\ninv_grid_x = 4\ninv_grid_y = 2\ninv_weight = 0.3\ncost = 20\neat_satiety = 0.3\n";
    text += "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\ncost = 60\nbox_size = " + std::to_string(10 + (h >> 2) % 30) + "\n";
    text += "[ammo1]\nclass = AMMO_S\ninv_grid_x = 5\ninv_weight = 0.3\ncost = 90\nbox_size = 30\n";
    text += std::string("[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\ncost = 400\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nammo_class = ammo0") + ((h >> 11) % 2 == 0 ? ", ammo1" : "") + "\n";
    text += "[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\ncost = 2500\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\nammo_class = ammo1\ndescription = gun1_descr\n";
    text += "[gren]\nclass = G_F1\ninv_grid_x = 13\ninv_weight = 0.4\ncost = 120\nslot = 3\n";
    text += "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\ncost = 3000\nslot = 6\nartefact_count = " + std::to_string((h >> 12) % 4) + "\nburn_protection = 0.1\nradiation_protection = 0.02\n" +
            ((h >> 14) % 3 == 0 ? "helmet_avaliable = false\n" : "") + "wound_protection = 0.4\n";
    text += "[suit1]\nclass = E_EXO\ninv_grid_x = 14\ninv_grid_y = 3\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 9\ncost = 9000\nslot = 6\nartefact_count = 5\nfire_wound_protection = 0.8\nshock_protection = 0.5\n";
    text += "[helm]\nclass = E_HLMET\ninv_grid_x = 16\ninv_weight = 1\ncost = 700\nslot = 11\ntelepatic_protection = 0.05\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\n";
    text += "[af0]\nclass = ARTEFACT\ninv_grid_x = 18\ninv_weight = 0.5\ncost = 1500\nradiation_immunity = 0.01\nburn_immunity = 0.1\n";
    text += "[af1]\nclass = AF_MBALL\ninv_grid_x = 19\ninv_weight = 0.5\ncost = 800\nshock_immunity = 0.3\nwound_immunity = 0.2\n";
    text += "[det]\nclass = DET_SIMP\ninv_grid_x = 20\ninv_weight = 0.2\ncost = 300\nslot = 8\n";
    text += "[papers]\nclass = II_DOC\ninv_grid_x = 21\ninv_weight = 0.1\nquest_item = true\n";
    const auto readConfig = [](const std::string&, std::string&) { return false; };
    noolith::game::SeedGameRandom(seed);
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(xml_menu + xml_item + xml_inv + xml_car + xml_trade + xml_tchar) + " " + Crc(text) + " " + std::to_string(f) + "\n";
    DumpActorMenuOf(ctx, ParseMadeUp(text), readConfig, next, out, 250);
    return out;
}

// --- the in-game UI (Ui/UiGame)

// The HUD and the game's dialogs over a game's items and layouts, through made-up doings: the
// game's keys through the bindings, the windows shown and hidden, a talk, a search, a trade,
// news, the tasks, the HUD's messages, the scope, time.
void DumpGameUiOf(noolith::ui::Context& ctx, const noolith::Ini& system, const std::function<bool(const std::string&, std::string&)>& readConfig, const Next& next, std::string& out, int steps)
{
    using namespace noolith::game;
    using namespace noolith::ui;
    static const char* const actions[24] = {"inventory", "active_jobs", "map", "contacts", "scores", "quick_use_1", "quick_use_2", "quick_use_3", "quick_use_4", "wpn_1", "wpn_2", "wpn_3",
        "wpn_4", "wpn_5", "wpn_6", "use", "night_vision", "wpn_reload", "wpn_firemode_next", "wpn_firemode_prev", "wpn_fire", "wpn_zoom", "jump", "quick_use_9"};
    static const char* const statics[9] = {"main_task", "secondary_task", "item_used", "gun_jammed", "cant_walk", "cant_walk_weight", "not_enough_money_mine", "not_enough_money_other", "no_such_static"};
    static const char* const tabs[4] = {"eptTasks", "eptRanking", "eptLogs", "nonsense"};
    static const char* const texts[4] = {"", "st_ok", "A task", "st_long"};
    ItemCatalogue catalogue(&system);
    std::vector<std::string> pool;
    for (const auto& section : system.Sections())
        if (catalogue.Get(section->name))
            pool.push_back(section->name);
    Actor actor;
    actor.NewGame(catalogue, readConfig);
    std::uint32_t nextId = 9000;
    DumpBody body, box;
    DumpTrader trader;
    for (DumpHeld* h : {&body.h, &box.h, &trader.h})
    {
        h->actor = &actor;
        h->catalogue = &catalogue;
        h->nextId = &nextId;
    }
    body.name = "st_ok";
    body.icon = "chk_e";
    box.person = false;
    trader.name = "Sidorovich";
    trader.community = "trader";
    trader.icon = "btn_e";
    trader.out = &out;
    const std::uint32_t start = next();
    for (std::uint32_t i = 0; i < 6 + start % 8 && !pool.empty(); ++i)
    {
        const std::uint32_t a = next();
        const std::string& section = pool[a % pool.size()];
        switch ((a >> 16) % 4)
        {
        case 0: body.h.Hold(section); break;
        case 1: trader.h.Hold(section); break;
        case 2: box.h.Hold(section); break;
        default: actor.inventory.Add(section, (a >> 18) % 2 != 0); break;
        }
    }
    KeyBindings bindings;
    bindings.Load(ctx.fs);
    for (int i = 0; i < 24; ++i)
    {
        const std::uint32_t b = next();
        if (b % 4 != 0)
            bindings.Bind(actions[i], 0x10 + i, static_cast<int>((b >> 2) % 2));
    }
    InfoPortionLibrary portions;
    DumpDialogHost host(next, portions);
    DialogLibrary library;
    Talk talk(library, host);
    ctx.playSound = [&out](const std::string& sound) { out += "  sound " + sound + "\n"; };
    std::uint32_t timeGlobal = 0;
    float weaponTime = 0.0f;
    {
        GameUi game;
        game.onDropItem = [&out](const Item& i) { out += "  drop " + i.section + "\n"; };
        game.onUse = [&out] { out += "  use\n"; };
        game.onNightVision = [&out] { out += "  night vision\n"; };
        game.onSearchClosed = [&out] { out += "  search closed\n"; };
        game.onTradeClosed = [&out] { out += "  trade closed\n"; };
        if ((start >> 10) % 8 != 0)
            game.SetBindings(&bindings);
        const bool ok = game.Init();
        game.SetActor(&actor);
        out += "init " + std::to_string(ok) + " " + std::to_string(game.GetHud() != nullptr) + std::to_string(game.GetActorMenu() != nullptr) + std::to_string(game.GetPda() != nullptr) +
               std::to_string(game.GetTalkWnd() != nullptr) + std::to_string(game.GetMessages() != nullptr) + " pool " + std::to_string(pool.size()) + " items " + std::to_string(actor.inventory.All().size()) + "\n";
        const auto report = [&] {
            game.OnFrame();
            ctx.draw.Clear();
            game.Render();
            std::string shown;
            for (const char* id : statics)
                if (const CustomStatic* s = game.GetCustomStatic(id))
                    shown += std::string(id) + "=" + s->wnd->GetText() + "@" + Num(s->endTime) + ";";
            std::string inventory;
            for (const Item* i : actor.inventory.All())
                inventory += std::to_string(i->id) + " " + i->section + " " + std::to_string(static_cast<int>(i->place)) + " " + std::to_string(i->slot) + " " + std::to_string(i->ammo) + " " + std::to_string(i->portions) + "\n";
            out += " open " + std::to_string(game.OpenCount()) + " quads " + std::to_string(ctx.draw.quads.size()) + " " + std::to_string(HashQuads(ctx.draw)) + " shown " + std::to_string(game.IsInventoryShown()) +
                   std::to_string(game.IsPdaShown()) + std::to_string(game.IsTalkShown()) + std::to_string(game.IsSearchShown()) + std::to_string(game.IsTradeShown()) + std::to_string(game.IsTaskShown()) +
                   std::to_string(game.IsScopeShown()) + std::to_string(game.AnyDialog()) + " " + game.ScopeTexture() + " statics " + std::to_string(game.CustomStaticCount()) + " " + Crc(shown) + " inventory " +
                   std::to_string(actor.inventory.All().size()) + " " + Crc(inventory) + " held " + Crc(body.h.Text() + "|" + box.h.Text() + "|" + trader.h.Text()) + " money " + std::to_string(actor.money) + " " +
                   std::to_string(trader.money) + " active " + std::to_string(actor.activeSlot) + " " + std::to_string(actor.weapon.Zoomed()) + std::to_string(ctx.cursorVisible) + "\n";
        };
        report();
        for (int step = 0; step < steps; ++step)
        {
            const std::uint32_t n = next();
            const std::uint32_t m = next();
            const std::uint32_t k = next();
            const std::uint32_t what = n % 20;
            const std::vector<Item*> all = actor.inventory.All();
            out += "step " + std::to_string(step) + " " + std::to_string(what) + " ";
            // (Often with nothing open: the game's keys reach the game then.)
            if ((n >> 8) % 2 == 0)
            {
                game.ShowInventory(false);
                game.ShowPda(false);
                game.HideTalk();
            }
            if (what < 2)
            {
                const char* action = actions[m % 24];
                int dik = bindings.Key(action, 0);
                if (dik == 0)
                    dik = 0x3B + static_cast<int>((m >> 5) % 4);
                const bool took = game.OnGameKey(dik, (m >> 8) % 4 != 0);
                out += std::string("key ") + action + " " + std::to_string(took);
            }
            else if (what == 2)
            {
                static const int diks[4] = {0x01, 0x17, 0x0F, 0x1C};
                const bool took = game.OnGameKey(diks[m % 4], (m >> 2) % 4 != 0);
                out += "raw " + std::to_string(took);
            }
            else if (what == 3)
                game.ShowInventory(m % 3 != 0);
            else if (what == 4)
                game.ShowPda(m % 3 != 0, tabs[(m >> 2) % 4]);
            else if (what == 5)
            {
                if (m % 3 == 0)
                    game.HideTalk();
                else
                {
                    const bool shown = game.ShowTalk(m % 7 == 0 ? nullptr : &talk, "Me", "Them", (m >> 3) % 2 != 0, (m >> 4) % 2 != 0);
                    out += "talk " + std::to_string(shown);
                }
            }
            else if (what == 6)
                game.ShowSearch(m % 5 == 0 ? nullptr : m % 2 != 0 ? &body : &box);
            else if (what == 7)
                game.ShowTrade(m % 5 == 0 ? nullptr : &trader);
            else if (what == 8)
            {
                GameNews news;
                news.caption = texts[m % 4];
                news.text = texts[(m >> 2) % 4];
                news.texture = (m >> 4) % 2 == 0 ? "chk_e" : "";
                news.showTime = static_cast<int>((m >> 5) % 4000);
                news.receiveTime = static_cast<std::uint64_t>(k) * 977u;
                game.AddNews(news);
            }
            else if (what == 9)
                game.ShowWeaponFrame(m % 4 == 0, (m >> 2) % 2 == 0);
            else if (what == 10)
                game.SetActiveTaskTexts(texts[m % 4], texts[(m >> 2) % 4], texts[(m >> 4) % 4], texts[(m >> 6) % 4]);
            else if (what == 11)
            {
                actor.condition.power = (m >> 2) % 3 == 0 ? 0.0f : 1.0f;
                game.ShowMoveAttempt(m % 4 != 0);
            }
            else if (what == 12 || what == 13)
            {
                timeGlobal += k % 2500;
                game.SetTimeGlobal(timeGlobal);
                ctx.timeMs += k % 2500;
                game.SetGameTime(static_cast<std::uint64_t>(m) * 1000u);
                // The weapon in hand is the actor's as a frame of the game makes it.
                const float eye[3] = {0.0f, 1.6f, 0.0f}, forward[3] = {0.0f, 0.0f, 1.0f};
                ShooterState shooter;
                weaponTime += 0.05f;
                const Weapon::Frame frame = actor.UpdateWeapon(0.05f, eye, forward, shooter, (m >> 3) % 4 != 0, weaponTime);
                out += "shots " + std::to_string(frame.shots.size());
            }
            else if (what == 14)
            {
                const char* id = statics[(m >> 2) % 9];
                if (m % 3 != 0)
                {
                    const CustomStatic* s = game.AddCustomStatic(id, (m >> 6) % 2 != 0);
                    out += std::string("static ") + id + " " + Num(s->endTime) + " " + Crc(s->wnd->GetText());
                }
                else
                    game.RemoveCustomStatic(id);
            }
            else if (what == 15)
            {
                if (m % 4 == 0)
                {
                    if (!pool.empty() && all.size() < 40)
                    {
                        actor.inventory.Add(pool[(m >> 2) % pool.size()], (k & 1) != 0);
                        if (game.GetActorMenu())
                            game.GetActorMenu()->UpdateContents();
                    }
                }
                else if (m % 4 == 1)
                    actor.SelectSlot(static_cast<int>((m >> 2) % 14));
                else if (m % 4 == 2)
                    actor.weapon.SetZoomed((m >> 2) % 4 != 0);
                else
                    actor.quickSlots[(m >> 2) % 4] = k % 5 == 0 || pool.empty() ? std::string() : !all.empty() && k % 2 != 0 ? all[(k >> 3) % all.size()]->section : pool[(k >> 3) % pool.size()];
            }
            else if (what == 16)
                game.hudVisible = m % 3 != 0;
            else if (what == 17)
            {
                const bool moved = game.OnMouseMove(static_cast<float>(m % 1024), static_cast<float>((m >> 10) % 768));
                const bool down = game.OnMouseButton(0, true);
                const bool up = game.OnMouseButton(0, false);
                out += "mouse " + std::to_string(moved) + std::to_string(down) + std::to_string(up);
            }
            else if (what == 18)
            {
                ActorCondition& c = actor.condition;
                c.health = m % 9 == 0 ? 0.0f : static_cast<float>(1 + m % 100) / 100.0f;
                c.bleeding = k % 5 == 0 ? 0.0f : static_cast<float>((k >> 3) % 100) / 100.0f;
                c.radiation = (k >> 10) % 4 == 0 ? 0.0f : static_cast<float>((k >> 12) % 100) / 100.0f;
                actor.money = static_cast<int>((m >> 8) % 3000);
            }
            else
            {
                switch (k % 8)
                {
                case 0:
                {
                    const bool again = game.Init();
                    out += "init " + std::to_string(again);
                    break;
                }
                case 1: game.SetActor(nullptr); break;
                case 2: game.SetBindings(nullptr); break;
                case 3: game.ReleaseWeapon(); break;
                default:
                    game.SetActor(&actor);
                    game.SetBindings(&bindings);
                    break;
                }
            }
            out += "\n";
            report();
        }
        for (const std::string& w : ctx.Warnings())
            out += "warning " + w + "\n";
    }
    out += "end\n";
    ctx.playSound = nullptr;
}

std::string DumpGameUis(const std::string& folder)
{
    const std::string configs = ConfigFolderOf(folder);
    const noolith::Ini system = noolith::LoadIniFile(configs + "/system.ltx");
    std::uint32_t state = 12345;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    noolith::game::SeedGameRandom(12345);
    const auto readConfig = [&configs](const std::string& path, std::string& text) {
        std::ifstream file(noolith::PathFromUtf8(configs + "/" + path), std::ios::binary);
        if (!file)
            return false;
        text.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());
        return true;
    };
    noolith::ui::Context ctx;
    ctx.Load(DumpGameFiles(folder), 1024.0f, 768.0f);
    std::string out;
    DumpGameUiOf(ctx, system, readConfig, next, out, 400);
    return out;
}

std::string DumpGameUiSeed(const std::string& seedText)
{
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    const std::uint32_t seed = state;
    const Next next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::map<std::string, std::string> more;
    const std::uint32_t gf = next();
    const std::uint32_t gm = next();
    if ((gf >> 0) % 4 != 0)
        more["configs/ui/maingame.xml"] = "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><indicator_bleeding x=\"20\" y=\"500\" width=\"32\" height=\"32\"/><quick_slot0 x=\"300\" y=\"700\" width=\"40\" height=\"40\"><counter x=\"20\" y=\"25\" width=\"20\" height=\"14\"/></quick_slot0><quick_slot0_text x=\"300\" y=\"745\" width=\"40\" height=\"14\"/><hud_states x=\"800\" y=\"600\" width=\"220\" height=\"160\"><progress_bar_health x=\"10\" y=\"10\" width=\"150\" height=\"10\" horz=\"1\" min=\"0\" max=\"100\"><progress><texture>slider</texture></progress></progress_bar_health><static_cur_ammo x=\"10\" y=\"50\" width=\"40\" height=\"22\"/><static_fire_mode x=\"10\" y=\"80\" width=\"30\" height=\"16\"/></hud_states><pick_up_item x=\"437\" y=\"400\" width=\"150\" height=\"100\"/><quick_info x=\"1\" y=\"650\" width=\"1022\" height=\"40\"/></w>";
    if ((gf >> 2) % 4 != 0)
        more["configs/ui/actor_menu.xml"] = "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><left_background x=\"0\" y=\"0\" width=\"330\" height=\"768\"><texture>box</texture></left_background><partner_money_static x=\"66\" y=\"75\" width=\"130\" height=\"22\"/><actor_money_static x=\"860\" y=\"95\" width=\"130\" height=\"20\"/><dragdrop_pistol x=\"360\" y=\"120\" width=\"90\" height=\"50\" cell_width=\"41\" cell_height=\"41\" cols_num=\"2\" rows_num=\"1\"/><dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/><dragdrop_quick_slots x=\"360\" y=\"420\" width=\"180\" height=\"45\" cell_width=\"41\" cell_height=\"41\" cols_num=\"4\" rows_num=\"1\"/><dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_actor_trade x=\"703\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_partner_trade x=\"21\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><dragdrop_partner_bag x=\"21\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\" cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/><trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_buy_button><trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"><texture>btn</texture></trade_sell_button><takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"><texture>btn</texture></takeall_button><exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"><texture>btn</texture></exit_button><action_sounds><snd_open>interface\\inv_open</snd_open><snd_close>interface\\inv_close</snd_close><snd_item_use>interface\\inv_use</snd_item_use></action_sounds></w>";
    if ((gf >> 4) % 4 != 0)
        more["configs/ui/pda.xml"] = "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/><clock_wnd x=\"900\" y=\"20\" width=\"80\" height=\"16\"/><caption_static x=\"40\" y=\"20\" width=\"300\" height=\"22\"/><tab x=\"50\" y=\"50\" width=\"600\" height=\"24\"><button x=\"0\" y=\"0\" width=\"190\" height=\"24\" id=\"eptTasks\"/><button x=\"200\" y=\"0\" width=\"190\" height=\"24\" id=\"eptRanking\"/></tab></w>";
    if ((gf >> 6) % 4 != 0)
        more["configs/ui/pda_tasks.xml"] = "<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><map_wnd><main_wnd x=\"300\" y=\"0\" width=\"700\" height=\"600\"/><level_frame x=\"0\" y=\"0\" width=\"600\" height=\"500\"/></map_wnd></w>";
    if ((gf >> 8) % 4 != 0)
        more["configs/ui/pda_ranking.xml"] = "<w><main_wnd x=\"0\" y=\"80\" width=\"1024\" height=\"600\"/><money_value x=\"10\" y=\"10\" width=\"100\" height=\"20\"/></w>";
    if ((gf >> 10) % 4 != 0)
        more["configs/ui/talk.xml"] = "<w><main x=\"0\" y=\"0\" width=\"800\" height=\"600\"/><answers_list x=\"0\" y=\"0\" width=\"700\" height=\"300\"/><questions_list x=\"0\" y=\"320\" width=\"700\" height=\"200\"/><button_exit x=\"700\" y=\"560\" width=\"80\" height=\"20\"><texture>btn</texture></button_exit><actor_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></actor_answer_item><other_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></other_answer_item><question_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><num_text x=\"0\" y=\"0\" width=\"20\" height=\"16\"/><content_text x=\"25\" y=\"0\" width=\"300\" height=\"16\"/></question_item></w>";
    if ((gf >> 12) % 4 != 0)
        more["configs/ui/messages_window.xml"] = "<w><sp_log_list x=\"10\" y=\"300\" width=\"300\" height=\"200\"/></w>";
    if ((gf >> 14) % 4 != 0)
        more["configs/ui/maingame_pda_msg.xml"] = "<w><icon_static x=\"0\" y=\"0\" width=\"40\" height=\"30\"/><time_static x=\"50\" y=\"0\" width=\"40\" height=\"16\"/><caption_static x=\"100\" y=\"0\" width=\"150\" height=\"16\"/><msg_static x=\"50\" y=\"16\" width=\"200\" height=\"16\"/></w>";
    std::string xml_msgs = "<w>";
    if ((gm >> 0) % 4 != 0)
        xml_msgs += "<main_task x=\"200\" y=\"100\" width=\"600\" height=\"30\"><text font=\"graffiti22\" align=\"c\"/></main_task>";
    if ((gm >> 2) % 4 != 0)
        xml_msgs += "<secondary_task x=\"200\" y=\"140\" width=\"600\" height=\"20\"><text font=\"letterica16\"/></secondary_task>";
    if ((gm >> 4) % 4 != 0)
        xml_msgs += "<item_used x=\"300\" y=\"600\" width=\"400\" height=\"20\" ttl=\"2\"><text font=\"letterica16\"/></item_used>";
    if ((gm >> 6) % 4 != 0)
        xml_msgs += "<gun_jammed x=\"400\" y=\"400\" width=\"200\" height=\"20\" ttl=\"1.5\"><text font=\"letterica16\" r=\"255\" g=\"0\" b=\"0\">st_ok</text></gun_jammed>";
    if ((gm >> 8) % 4 != 0)
        xml_msgs += "<cant_walk x=\"300\" y=\"500\" width=\"400\" height=\"20\" ttl=\"0.5\"><text>st_long</text></cant_walk>";
    if ((gm >> 10) % 4 != 0)
        xml_msgs += "<cant_walk_weight x=\"300\" y=\"520\" width=\"400\" height=\"20\" ttl=\"3\"><text font=\"letterica16\"/></cant_walk_weight>";
    if ((gm >> 12) % 4 != 0)
        xml_msgs += "<not_enough_money_mine x=\"300\" y=\"300\" width=\"400\" height=\"20\"><text font=\"letterica16\"/></not_enough_money_mine>";
    if ((gm >> 14) % 4 != 0)
        xml_msgs += "<not_enough_money_other x=\"300\" y=\"320\" width=\"400\" height=\"20\" ttl=\"10\"><text font=\"letterica16\"/></not_enough_money_other>";
    xml_msgs += "</w>";
    if ((gm >> 16) % 4 != 0)
        more["configs/ui/ui_custom_msgs.xml"] = xml_msgs;
    std::string xml_scopes = "<w>";
    if ((gm >> 18) % 4 != 0)
        xml_scopes += "<scope_a x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"128\" y=\"0\" width=\"768\" height=\"768\" stretch=\"1\"><texture>box</texture></auto_static><auto_static x=\"0\" y=\"0\" width=\"128\" height=\"768\"><texture>slider</texture></auto_static></scope_a>";
    if ((gm >> 20) % 4 != 0)
        xml_scopes += "<scope_b x=\"100\" y=\"100\" width=\"800\" height=\"600\"/>";
    xml_scopes += "</w>";
    if ((gm >> 22) % 2 != 0)
        more["configs/ui/scopes.xml"] = xml_scopes;
    more["configs/ui/textures_descr/ctl.xml"] = DumpControlTextures();
    more["configs/text/eng/q.xml"] = "<string_table><string id=\"quick_use_str_1\"><text>F1, the first</text></string><string id=\"st_item_used\"><text>Used</text></string>"
        "<string id=\"st_no_active_task\"><text>Nothing to do</text></string><string id=\"med0\"><text>A tin of something</text></string></string_table>";
    // A small game: food, ammunition, two guns (one with a scope), an outfit and a knife.
    const std::uint32_t h = next();
    std::string text = "[inventory]\nmax_belt = 5\nmax_weight = " + std::to_string(5 + h % 40) + "\n[actor]\nmoney = 100\n";
    text += "[med0]\nclass = S_FOOD\ninv_grid_x = 1\ninv_grid_y = 2\ninv_weight = 0.5\ncost = 30\neat_portions_num = " + std::to_string(1 + (h >> 6) % 3) + "\neat_satiety = 0.2\n";
    text += "[med1]\nclass = II_MEDKI\ninv_grid_x = 2\ninv_grid_y = 2\ninv_weight = 0.2\ncost = 150\neat_health = 0.3\n";
    text += "[ammo0]\nclass = AMMO_S\ninv_grid_x = 3\ninv_grid_width = 2\ninv_weight = 0.3\ncost = 60\nbox_size = 20\n";
    text += std::string("[gun0]\nclass = WP_PM\ninv_grid_x = 6\ninv_grid_width = 2\ninv_weight = 1\ncost = 400\nslot = 1\nrpm = 300\nammo_mag_size = 8\nhit_power = 0.3\nammo_class = ammo0\nfire_modes = 1, -1\nzoom_enabled = true\n") +
            ((h >> 8) % 4 == 0 ? "" : "scope_status = 1\nscope_texture = scope_a\n") + "zoom_rotate_time = 0." + std::to_string((h >> 10) % 10) + "\n";
    text += std::string("[gun1]\nclass = WP_AK74\ninv_grid_x = 8\ninv_grid_width = 5\ninv_grid_height = 2\ninv_weight = 3\ncost = 2500\nslot = 2\nrpm = 600\nammo_mag_size = 30\nhit_power = 0.5\nammo_class = ammo0\nzoom_enabled = true\nscope_status = 1\n") +
            "scope_texture = " + ((h >> 14) % 3 == 0 ? "scope_b" : (h >> 14) % 3 == 1 ? "wpn\\crosshair" : "scope_a") + "\n";
    text += "[suit]\nclass = E_STLK\ninv_grid_x = 14\ninv_grid_width = 2\ninv_grid_height = 3\ninv_weight = 4\ncost = 3000\nslot = 6\n";
    text += "[knife]\nclass = WP_KNIFE\ninv_grid_x = 17\nslot = 0\nrpm = 100\nhit_power = 1.0\nfire_distance = 2\nzoom_enabled = true\n";
    text += "[heavy]\nclass = II_DOC\ninv_grid_x = 21\ninv_weight = 30\n";
    const auto readConfig = [](const std::string&, std::string&) { return false; };
    noolith::game::SeedGameRandom(seed);
    noolith::ui::Context ctx;
    ctx.Load(DumpWindowFiles(more), 1024.0f, 768.0f);
    std::string out = "files " + Crc(xml_msgs + xml_scopes) + " " + Crc(text) + " " + std::to_string(gf) + " " + std::to_string(gm) + "\n";
    DumpGameUiOf(ctx, ParseMadeUp(text), readConfig, next, out, 300);
    return out;
}

std::string V3(const noolith::WeatherVec3& v)
{
    return Bits(v.x) + " " + Bits(v.y) + " " + Bits(v.z);
}

void DumpWeatherKey(const noolith::WeatherKey& k, std::string& out)
{
    out += "hour " + Bits(k.time) + " sun " + V3(k.sunColor) + " hemi " + V3(k.hemiColor) + " ambient " + V3(k.ambientColor) + " sky "
        + V3(k.skyColor) + " fog " + V3(k.fogColor) + " " + Bits(k.fogDensity) + " " + Bits(k.fogDistance) + " far " + Bits(k.farPlane) + " rain "
        + Bits(k.rainDensity) + " turn " + Bits(k.skyRotation) + " " + Bits(k.cloudsRotation) + " clouds " + Bits(k.cloudsColor.x) + " "
        + Bits(k.cloudsColor.y) + " " + Bits(k.cloudsColor.z) + " " + Bits(k.cloudsColor.w) + " azimuth " + Bits(k.sunAzimuth)
        + (k.ownSunDir ? " own " : " dynamic ") + V3(k.sunDir) + " [";
    Escape(k.skyTexture, out);
    out += "] [";
    Escape(k.cloudsTexture, out);
    out += "] [";
    Escape(k.ambient, out);
    out += "]\n";
}

void DumpWeatherMix(const noolith::WeatherMix& m, std::string& out)
{
    out += "mix " + Bits(m.time) + " sun " + V3(m.sunColor) + " " + V3(m.sunDir) + " hemi " + V3(m.hemiColor) + " ambient " + V3(m.ambientColor)
        + " sky " + V3(m.skyColor) + " fog " + V3(m.fogColor) + " " + Bits(m.fogDensity) + " " + Bits(m.fogDistance) + " " + Bits(m.fogNear) + " "
        + Bits(m.fogFar) + " far " + Bits(m.farPlane) + " rain " + Bits(m.rainDensity) + " turn " + Bits(m.skyRotation) + " " + Bits(m.cloudsRotation)
        + " clouds " + Bits(m.cloudsColor.x) + " " + Bits(m.cloudsColor.y) + " " + Bits(m.cloudsColor.z) + " " + Bits(m.cloudsColor.w) + " azimuth "
        + Bits(m.sunAzimuth) + " blend " + Bits(m.blend);
    for (const std::string* text : {&m.skyTexture[0], &m.skyTexture[1], &m.cloudsTexture[0], &m.cloudsTexture[1], &m.ambient})
    {
        out += " [";
        Escape(*text, out);
        out += "]";
    }
    out += "\n";
}

// A config folder's weathers as the game uses them: every weather's hours, the blend through a
// day and a half of each (changing over from one weather to the next, at once or as the hours
// pass), the dynamic weather's chances, the ambient sets the hours name, and the game clock.
std::string DumpWeatherFolder(const std::string& configDir)
{
    using namespace noolith;
    const WeatherConfigs configs(configDir);
    const std::vector<std::string> names = configs.Names();
    std::string out = "weathers " + std::to_string(names.size()) + "\n";
    WeatherCycle cycle;
    DumpWeatherMix(cycle.Evaluate(1234.0f), out);
    std::vector<std::string> ambients;
    int seconds = 0;
    for (std::size_t i = 0; i < names.size(); ++i)
    {
        // Every second one asked for in capitals.
        std::string asked = names[i];
        if (i % 2 == 1)
            for (char& c : asked)
                if (c >= 'a' && c <= 'z')
                    c = static_cast<char>(c - 'a' + 'A');
        const std::vector<WeatherKey> keys = configs.Load(asked);
        out += "weather ";
        Escape(names[i], out);
        out += " hours " + std::to_string(keys.size()) + "\n";
        for (const WeatherKey& key : keys)
        {
            DumpWeatherKey(key, out);
            if (std::find(ambients.begin(), ambients.end(), key.ambient) == ambients.end())
                ambients.push_back(key.ambient);
        }
        if (keys.empty())
            continue;
        cycle.SetWeather(names[i], keys, i % 3 == 0);
        out += "now ";
        Escape(cycle.Name(), out);
        out += std::string(" ") + (cycle.HasWeather() ? "set" : "unset") + " " + std::to_string(cycle.Keys().size()) + "\n";
        for (int step = 0; step < 76; ++step)
        {
            DumpWeatherMix(cycle.Evaluate(static_cast<float>(seconds)), out);
            seconds = (seconds + 1700) % 86400;
        }
        if (i % 4 == 1)
            cycle.Invalidate();
    }
    const WeatherChances graph = configs.DynamicWeatherGraph();
    out += "chances " + std::to_string(graph.size()) + "\n";
    for (const auto& [name, chance] : graph)
    {
        out += "chance ";
        Escape(name, out);
        out += " " + Bits(chance) + "\n";
    }
    for (const float random : {0.0f, 0.25f, 0.5f, 0.75f, 0.999f})
    {
        const std::string* pick = PickDynamicWeather(graph, random);
        out += "pick ";
        Escape(pick ? *pick : std::string("(none)"), out);
        out += "\n";
    }
    ambients.push_back("no_such_ambient");
    for (const std::string& ambient : ambients)
    {
        const std::vector<WeatherSoundChannel> channels = configs.AmbientChannels(ambient);
        out += "ambient [";
        Escape(ambient, out);
        out += "] channels " + std::to_string(channels.size()) + "\n";
        for (const WeatherSoundChannel& channel : channels)
        {
            out += "channel " + Bits(channel.minDistance) + " " + Bits(channel.maxDistance);
            for (const int period : channel.period)
                out += " " + std::to_string(period);
            for (const std::string& sound : channel.sounds)
            {
                out += " [";
                Escape(sound, out);
                out += "]";
            }
            out += "\n";
        }
    }
    const GameClock clock = configs.Clock();
    out += "clock " + Bits(clock.timeFactor) + " " + Bits(clock.startTime) + "\n";
    return out;
}

// A game folder's weathers: its configs folder ("configs", or "config" in Shadow of Chernobyl),
// or the folder itself.
std::string DumpWeatherOf(const std::string& folder)
{
    namespace fs = std::filesystem;
    std::error_code ec;
    for (const char* name : {"configs", "config"})
        if (fs::is_directory(noolith::PathFromUtf8(folder) / name, ec))
            return DumpWeatherFolder(folder + "/" + name);
    return DumpWeatherFolder(folder);
}

std::string DumpWeatherSeed(const std::string& seedText)
{
    using namespace noolith;
    namespace fs = std::filesystem;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // A number as a config has it: so many thousandths, written out.
    auto number = [](int thousandths) {
        char text[32];
        const int whole = thousandths < 0 ? -thousandths : thousandths;
        std::snprintf(text, sizeof(text), "%s%d.%03d", thousandths < 0 ? "-" : "", whole / 1000, whole % 1000);
        return std::string(text);
    };
    auto sane = [&next](float scale) {
        const int v = static_cast<int>(next() % 4001) - 2000;
        return static_cast<float>(v) / scale;
    };
    std::string out;

    // What needs no configs: times, directions, the sun, the weight between two hours.
    static const char* const times[] = {"9:00:00", "21:30", "sky", "1:2:3:4", "", "12", "7:5", "07:05:09", "24:00:00", "1:60:61", "a:1", "1:b",
        "1:2:c", ":", "1::2", "::", " 9:00", "9:00 ", "-1:00", "0012:0034:0056"};
    for (const char* text : times)
    {
        float seconds = -1.0f;
        const bool ok = ParseGameTime(text, seconds);
        out += std::string("time [") + text + "] " + (ok ? Bits(seconds) : std::string("no")) + "\n";
    }
    for (int i = 0; i < 20; ++i)
    {
        const float heading = sane(100.0f);
        const float pitch = sane(100.0f);
        out += "direction " + V3(DirectionFromHP(heading, pitch)) + "\n";
    }
    for (int i = 0; i < 200; ++i)
    {
        const float whole = static_cast<float>(next() % 86400);
        const float time = whole + static_cast<float>(next() % 8) / 8.0f;
        const float azimuth = static_cast<float>(next() % 6284) / 1000.0f;
        float blend = -1.0f;
        const WeatherVec3 sun = DynamicSunDirection(time, i % 4 == 0 ? 0.0f : azimuth, blend);
        out += "sun " + V3(sun) + " " + Bits(blend) + "\n";
    }
    static const float moments[] = {0.0f, 3600.0f, 43200.0f, 43200.5f, 82800.0f, 86399.0f, 86400.0f, 1700.0f};
    for (int i = 0; i < 100; ++i)
    {
        const float base = moments[next() % 8];
        const float val = base + static_cast<float>(next() % 3000);
        const float from = moments[next() % 8];
        const float to = moments[next() % 8];
        out += "weight " + Bits(WeatherTimeWeight(val, from, to)) + " hour " + (WeatherHourChanged(val, to) ? "yes" : "no") + "\n";
    }
    {
        WeatherChances graph;
        static const char* const states[] = {"a", "b", "c", "d", "e"};
        const std::uint32_t count = next() % 6;
        for (std::uint32_t i = 0; i < count; ++i)
            graph.emplace_back(states[i], static_cast<float>(static_cast<int>(next() % 12) - 2) / 10.0f);
        for (int i = 0; i < 12; ++i)
        {
            const std::string* pick = PickDynamicWeather(graph, static_cast<float>(next() % 1001) / 1000.0f);
            out += std::string("pick ") + (pick ? *pick : std::string("(none)")) + "\n";
        }
    }

    // A config folder, in Call of Pripyat's style or the older games'.
    const fs::path root = ScratchFolder("weather-" + seedText);
    const bool older = next() % 2 == 0;
    const std::string configName = older ? "config" : "configs";
    const fs::path configs = root / configName;

    // An hour's lines. Most are there most of the time; some come without a value, some with
    // too few numbers or too many.
    // (One draw a statement, here and below: C++ does not say which of two in one expression
    // comes first.)
    auto colour = [&] {
        const std::string r = number(static_cast<int>(next() % 1500));
        const std::string g = number(static_cast<int>(next() % 1500));
        const std::string b = number(static_cast<int>(next() % 1500));
        return r + ", " + g + "," + b;
    };
    auto hourLines = [&](bool old) {
        std::string text;
        auto line = [&](const char* name, const std::string& value) {
            const std::uint32_t chance = next() % 16;
            if (chance == 0)
                return;                                // not there
            text += chance == 1 ? std::string(name) + "\n" : chance == 2 ? std::string(name) + " =\n" : std::string(name) + " = " + value + "\n";
        };
        static const char* const ambientSets[] = {"day", "Night", "amb_own", "none_such"};
        line(old ? "env_ambient" : "ambient", ambientSets[next() % 4]);
        std::string value = colour();
        line(old ? "ambient" : "ambient_color", value);
        // clouds_color with three numbers, four, or the five the game wants.
        const std::uint32_t clouds = next() % 4;
        value = colour();
        if (clouds >= 1)
            value += ", " + number(static_cast<int>(next() % 1000));
        if (clouds >= 2)
            value += ", " + number(static_cast<int>(next() % 3000));
        line("clouds_color", value);
        line("clouds_texture", "sky\\sky_oblaka");
        line("far_plane", number(static_cast<int>(100000 + next() % 900000)));
        value = colour();
        line("fog_color", value);
        line("fog_density", number(static_cast<int>(next() % 1000)));
        line("fog_distance", number(static_cast<int>(50000 + next() % 2000000)));
        const bool hemisphere = next() % 3 == 0;
        value = colour() + ", 1.0";
        line(hemisphere ? "hemisphere_color" : "hemi_color", value);
        line("rain_density", number(static_cast<int>(next() % 1600) - 300));
        value = colour();
        line("sky_color", value);
        line("sky_rotation", number(static_cast<int>(next() % 360000)));
        if (next() % 3 == 0)
            line("clouds_rotation", number(static_cast<int>(next() % 360000)));
        line("sky_texture", std::string("sky\\sky_") + std::to_string(next() % 20) + "_cube");
        value = colour();
        line("sun_color", value);
        const std::uint32_t sun = next() % 4;
        if (sun == 0 || (old && sun != 1))
        {
            value = number(-static_cast<int>(next() % 90000));
            value += ", " + number(static_cast<int>(next() % 360000));
            line("sun_dir", value);
        }
        else if (sun != 1)
        {
            line("sun_altitude", number(-static_cast<int>(next() % 90000)));
            line("sun_longitude", number(static_cast<int>(next() % 360000)));
        }
        if (next() % 2 == 0)
            line("sun_azimuth", number(static_cast<int>(next() % 440000) - 40000));
        return text;
    };
    static const char* const hours[] = {"00:00:00", "03:00:00", "06:00:00", "9:30", "12:00:00", "15:00:00", "18:00:00", "21:00:00", "23:59:59",
        "bad", "12:00:00:00", "07:07"};
    auto ambientFiles = [&](std::string& sets, std::string& channelText, const char* listLine) {
        // The sets the hours name (one has no channels, one names one there is not), and the
        // channels: distances, periods and sounds in every form.
        sets += std::string("[day]\n") + listLine + " = ch_a, ch_b , ch_missing\n[night]\n" + listLine + " =\n";
        if (next() % 2 == 0)
            sets += "[amb_own]\nsounds = ambient\\own_1,ambient\\own_2\nsound_dist = 60, 15\nsound_period = 4, 9\n";
        else
            sets += std::string("[amb_own]\n") + listLine + " = ch_b\nsounds = not\\read\n";
        for (const char* name : {"ch_a", "ch_b"})
        {
            channelText += std::string("[") + name + "]\n";
            const std::uint32_t distances = next() % 3;
            if (distances != 1)
            {
                channelText += "sound_dist = " + number(static_cast<int>(next() % 90000));
                channelText += ", " + number(static_cast<int>(next() % 90000)) + "\n";
            }
            if (distances != 0)
            {
                channelText += "min_distance = " + number(static_cast<int>(next() % 30000));
                channelText += "\nmax_distance = " + number(static_cast<int>(30000 + next() % 60000)) + "\n";
            }
            // sound_period with two numbers (Shadow of Chernobyl), four, three, or not there.
            const std::uint32_t periods = next() % 4;
            if (periods != 3)
            {
                channelText += "sound_period = " + std::to_string(next() % 20);
                for (std::uint32_t k = 0; k < (periods == 0 ? 1u : periods == 1 ? 3u : 2u); ++k)
                    channelText += ", " + std::to_string(next() % 20);
                channelText += "\n";
            }
            for (int k = 0; k < 4; ++k)
                if (next() % 2 == 0)
                    channelText += "period" + std::to_string(k) + " = " + std::to_string(next() % 30000) + "\n";
            const std::uint32_t sounds = next() % 4;
            channelText += sounds == 0 ? "sounds =\n" : sounds == 1 ? "sounds = ambient\\one\n" : sounds == 2 ? "sounds = ambient\\a, ambient\\b,, ambient\\c ,\n"
                                                                                                             : "";
        }
    };
    static const char* const clocks[] = {"09:00:00", "6:30", "soon", "23:59:59", "0:0:0"};
    if (next() % 6 != 0)
    {
        const std::string factor = number(static_cast<int>(next() % 30000));
        WriteMadeUp(configs / "alife.ltx", "[alife]\ntime_factor = " + factor + " ; the clock\nstart_time = " + clocks[next() % 5] + "\n");
    }
    if (!older)
    {
        static const char* const names[] = {"default_clear", "default_cloudy", "Clear", "foggy", "Mixed_Case", "x.y", "ltx"};
        for (const char* name : names)
        {
            if (next() % 3 == 0)
                continue;
            std::string text;
            for (const char* hour : hours)
                if (next() % 3 != 0)
                {
                    const std::string lines = hourLines(false);
                    text += std::string("[") + hour + "]\n" + lines;
                }
            WriteMadeUp(configs / "environment" / "weathers" / (std::string(name) + (next() % 5 == 0 ? ".LTX" : ".ltx")), text);
        }
        WriteMadeUp(configs / "environment" / "weathers" / "notes.txt", "[00:00:00]\nfar_plane = 1\n");
        std::string sets, channelText;
        ambientFiles(sets, channelText, "sound_channels");
        WriteMadeUp(configs / "environment" / "ambients.ltx", sets);
        WriteMadeUp(configs / "environment" / "sound_channels.ltx", channelText);
        if (next() % 4 != 0)
        {
            const std::string cloudy = number(static_cast<int>(next() % 1000));
            const std::string dotted = number(static_cast<int>(next() % 1000));
            WriteMadeUp(configs / "environment" / "dynamic_weather_graphs.ltx",
                "[dynamic_default]\nclear = 0.4\ncloudy = " + cloudy + "\nfoggy = 0.2\nnothing = 0.1\nmixed_case\nx.y = " + dotted
                    + "\n[dynamic_other]\nclear = 1\n");
        }
        // (The older games' list, which is not read when there are weathers of the new kind.)
        if (next() % 2 == 0)
            WriteMadeUp(configs / "weathers" / "environment.ltx", "[weathers]\nold_one = sect_old\n[sect_old]\n00:00:00 = old_hour\n[old_hour]\nfar_plane = 5\n");
    }
    else
    {
        std::string text = "#include \"weather_*.ltx\"\n[weathers]\ndefault = sect_default\nFoggy = sect_foggy\nnovalue\nbroken = no_such_section\n";
        std::string cycles;
        std::string sections;
        int made = 0;
        for (const char* cycle : {"sect_default", "sect_foggy"})
        {
            cycles += std::string("[") + cycle + "]\n";
            for (const char* hour : hours)
            {
                const std::uint32_t chance = next() % 8;
                if (chance < 2)
                    continue;
                if (chance == 2)
                {
                    cycles += std::string(hour) + " = no_such_hour\n";
                    continue;
                }
                if (chance == 3)
                {
                    cycles += std::string(hour) + "\n";
                    continue;
                }
                const std::string name = "hour_" + std::to_string(made++);
                cycles += std::string(hour) + " = " + name + "\n";
                const bool inherits = made > 1 && next() % 4 == 0;
                const std::string lines = hourLines(true);
                sections += "[" + name + "]" + (inherits ? ":hour_0" : "") + "\n" + lines;
            }
        }
        std::string sets, channelText;
        ambientFiles(sets, channelText, "snd_channels");
        WriteMadeUp(configs / "weathers" / "environment.ltx", text + sets);
        WriteMadeUp(configs / "weathers" / "weather_default.ltx", cycles + sections);
        WriteMadeUp(configs / "weathers" / "weather_sounds.ltx", channelText);
    }
    const std::uint32_t ending = next() % 3;
    if (next() % 2 == 0)
        out += DumpWeatherOf(PathToUtf8(root));
    else
        out += DumpWeatherFolder(PathToUtf8(configs) + (ending == 0 ? "/" : ending == 1 ? "\\" : ""));
    std::error_code ec;
    fs::remove_all(root, ec);
    return out;
}

// --- the action planner

struct PlanWorld
{
    std::vector<bool> values;   // the properties as the world has them
    std::string log;            // what the evaluators and actions were asked to do, in order
};

struct DumpEvaluator : noolith::ai::PlannerEvaluator
{
    PlanWorld* world = nullptr;
    std::uint32_t property = 0, id = 0, kind = 0;
    int failAt = 0, calls = 0;
    bool Evaluate() override
    {
        ++calls;
        if (kind == 3 && calls == failAt)
        {
            world->log += "x" + std::to_string(id) + " ";
            throw std::runtime_error("evaluator " + std::to_string(id) + " failed");
        }
        bool value = world->values[property];
        if (kind == 2 && (calls / 5) % 2 == 1)
            value = !value;   // one that changes its mind every five askings
        world->log += "e" + std::to_string(id) + (value ? "+ " : "- ");
        return value;
    }
};

struct DumpAction : noolith::ai::PlannerAction
{
    PlanWorld* world = nullptr;
    std::uint32_t id = 0;
    bool odd = false, works = false;
    std::vector<std::pair<std::uint32_t, bool>> does;   // what it makes of the world when it works
    std::uint16_t Weight(const noolith::ai::WorldState& to, const noolith::ai::WorldState& from) const override
    {
        const std::uint16_t set = PlannerAction::Weight(to, from);
        return odd ? static_cast<std::uint16_t>(set + (to.Properties().size() + 2 * from.Properties().size()) % 3) : set;
    }
    void Initialize() override { world->log += "+" + std::to_string(id) + " "; }
    void Execute() override
    {
        world->log += "!" + std::to_string(id) + " ";
        if (works)
            for (const auto& [property, value] : does)
                world->values[property] = value;
    }
    void Finalize() override { world->log += "-" + std::to_string(id) + " "; }
};

struct DumpPlanner : noolith::ai::ActionPlanner
{
    PlanWorld* world = nullptr;
    ~DumpPlanner() override { Clear(); }
    void MissingEvaluator(std::uint32_t condition) const override { world->log += "?" + std::to_string(condition) + " "; }
};

std::string DumpPlannerSeed(const std::string& seedText)
{
    using namespace noolith::ai;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    PlanWorld world;
    DumpPlanner planner;
    planner.world = &world;
    planner.Reset();

    // Now and then a problem too large to search through, which no plan solves.
    const bool big = next() % 20 == 0;
    const std::uint32_t properties = big ? 16 : 4 + next() % 6;
    auto propertyId = [](std::uint32_t k) { return 1 + k * 3; };
    auto makeEvaluator = [&](std::uint32_t k, std::uint32_t kind) {
        DumpEvaluator* evaluator = new DumpEvaluator;
        evaluator->world = &world;
        evaluator->property = k;
        evaluator->id = propertyId(k);
        evaluator->kind = kind;
        if (kind == 3)
            evaluator->failAt = 4 + static_cast<int>(next() % 30);
        return evaluator;
    };
    for (std::uint32_t k = 0; k < properties; ++k)
    {
        world.values.push_back(next() % 2 == 0);
        const std::uint32_t kind = next() % 16;
        if (kind >= 2)   // (0 and 1: a property nothing evaluates)
            planner.AddEvaluator(propertyId(k), makeEvaluator(k, kind));
    }
    auto makeAction = [&](std::uint32_t index, std::uint32_t id) {
        DumpAction* action = new DumpAction;
        action->world = &world;
        action->id = id;
        const std::uint32_t conditions = big ? 0 : next() % 3;
        for (std::uint32_t c = 0; c < conditions; ++c)
        {
            const std::uint32_t k = next() % properties;
            action->AddCondition(WorldProperty(propertyId(k), next() % 2 == 0));
        }
        const std::uint32_t effects = big ? 1 : 1 + next() % 3;
        for (std::uint32_t e = 0; e < effects; ++e)
        {
            const std::uint32_t k = big ? index % properties : next() % properties;
            const bool value = next() % 2 == 0;
            action->AddEffect(WorldProperty(propertyId(k), value));
            action->does.emplace_back(k, value);
        }
        action->SetWeight(static_cast<std::uint16_t>(1 + next() % 4));
        action->odd = next() % 5 == 0;
        action->works = next() % 2 == 0;
        return action;
    };
    const std::uint32_t actions = big ? 40 : 6 + next() % 10;
    for (std::uint32_t i = 0; i < actions; ++i)
        planner.AddAction(10 + i * 7, makeAction(i, 10 + i * 7));
    auto makeTarget = [&](std::uint32_t count) {
        WorldState target;
        for (std::uint32_t t = 0; t < count; ++t)
        {
            // (Mostly something the world is not, so that there is something to plan.)
            const std::uint32_t k = next() % properties;
            target.Add(WorldProperty(propertyId(k), next() % 4 == 0 ? world.values[k] : !world.values[k]));
        }
        if (big)
            target.Add(WorldProperty(9999, true));
        return target;
    };
    planner.SetTarget(makeTarget(1 + next() % 3));

    std::string out = std::string(big ? "big" : "small") + " properties " + std::to_string(properties) + " actions " + std::to_string(actions) + "\n";
    const int steps = big ? 3 : 30;
    for (int step = 0; step < steps; ++step)
    {
        const std::uint32_t op = next() % 24;
        std::string said;
        try
        {
            if (op == 12)
            {
                const std::uint32_t k = next() % properties;
                world.values[k] = !world.values[k];
            }
            else if (op == 13)
                planner.SetTarget(makeTarget(next() % 3));
            else if (op == 14)
                planner.RemoveAction(10 + (next() % (actions + 2)) * 7);
            else if (op == 15)
            {
                const std::uint32_t index = next() % (actions + 4);
                DumpAction* action = makeAction(index, 10 + index * 7);
                if (!planner.AddAction(10 + index * 7, action))
                {
                    said = "taken";
                    delete action;
                }
            }
            else if (op == 16)
                planner.RemoveEvaluator(propertyId(next() % properties));
            else if (op == 17)
            {
                const std::uint32_t k = next() % properties;
                DumpEvaluator* evaluator = makeEvaluator(k, 4);
                if (!planner.AddEvaluator(propertyId(k), evaluator))
                {
                    said = "taken";
                    delete evaluator;
                }
            }
            else if (op == 18)
                planner.Finalize();
            else if (op == 19)
                planner.Reset();
            else if (op == 20)
            {
                const std::uint32_t id = 10 + (next() % actions) * 7;
                const std::uint16_t weight = static_cast<std::uint16_t>(1 + next() % 6);
                if (PlannerAction* action = planner.Action(id))
                    action->SetWeight(weight);
            }
            else if (op == 21)
            {
                const std::uint32_t id = next() % 5;
                planner.storage.Set(id, next() % 2 == 0);
            }
            else if (op == 22 && next() % 4 == 0)
                planner.Clear();
            else if (op == 23)
                said = planner.Actual() ? "actual" : "not actual";
            else
                planner.Update();
        }
        catch (const std::exception& e)
        {
            said = std::string("threw ") + e.what();
        }
        out += "step " + std::to_string(op) + " " + said + " | plan";
        for (const std::uint32_t id : planner.Solution())
            out += " " + std::to_string(id);
        out += std::string(" | ") + (planner.Failed() ? "failed" : "found") + (planner.SolutionChanged() ? " changed" : " kept") + " | running "
            + std::to_string(planner.CurrentActionId()) + (planner.Initialized() ? " started" : " idle") + " | world";
        for (const WorldProperty& p : planner.Current().Properties())
            out += " " + std::to_string(p.condition) + (p.value ? "+" : "-");
        out += " | target";
        for (const WorldProperty& p : planner.Target().Properties())
            out += " " + std::to_string(p.condition) + (p.value ? "+" : "-");
        out += " | actions " + std::to_string(planner.Actions().size()) + " evaluators " + std::to_string(planner.Evaluators().size()) + " | stored";
        for (std::uint32_t id = 0; id < 5; ++id)
            out += planner.storage.Has(id) ? (planner.storage.Get(id) ? " +" : " -") : " .";
        out += " | log " + Crc(world.log) + " " + std::to_string(world.log.size()) + " " + world.log.substr(0, 160) + "\n";
        world.log.clear();
    }
    return out;
}

// --- particles

// A float's bits for a comparison; every not-a-number as one (which of them an operation gives
// is the processor's business, not the simulation's).
void AddNumber(noolith::Bytes& to, float v)
{
    if (v != v)
        AddU32(to, 0x7FC00000u);
    else
        AddF32(to, v);
}

void AddPVec(noolith::Bytes& to, const noolith::PVec& v)
{
    AddNumber(to, v.x);
    AddNumber(to, v.y);
    AddNumber(to, v.z);
}

std::string ActionsCrc(const std::vector<noolith::PAction>& actions)
{
    noolith::Bytes all;
    for (const noolith::PAction& a : actions)
    {
        AddU32(all, a.type);
        AddU32(all, a.flags);
        AddU32(all, a.u);
        for (const float f : a.f)
            AddF32(all, f);
        for (const noolith::PVec& v : a.vec)
            for (const float f : {v.x, v.y, v.z})
                AddF32(all, f);
        for (const noolith::PDomain& d : a.domain)
        {
            AddU32(all, d.type);
            for (const noolith::PVec* v : {&d.p1, &d.p2, &d.u, &d.v})
                for (const float f : {v->x, v->y, v->z})
                    AddF32(all, f);
            for (const float f : {d.radius1, d.radius2, d.radius1Sqr, d.radius2Sqr})
                AddF32(all, f);
        }
    }
    return CrcOf(all);
}

// A particle library: every effect and group as read, the noise, and each of them played for
// 36 frames of uneven length (moved on the way, stopped, some started again) over a floor to
// collide with: how many particles there were and a CRC over every particle of every frame.
void DumpParticleLibrary(const noolith::ParticleLibrary& lib, std::string& out)
{
    using namespace noolith;
    out += "effects " + std::to_string(lib.EffectCount()) + " groups " + std::to_string(lib.GroupCount()) + "\n";
    for (std::size_t i = 0; i < lib.EffectCount(); ++i)
    {
        const ParticleEffectDef& e = lib.EffectAt(i);
        out += "effect ";
        Escape(e.name, out);
        out += " flags " + std::to_string(e.flags) + " max " + std::to_string(e.maxParticles) + " [";
        Escape(e.shader, out);
        out += "] [";
        Escape(e.texture, out);
        out += "] frames " + Bits(e.frameSize[0]) + " " + Bits(e.frameSize[1]) + " " + std::to_string(e.frameDimX) + " " + std::to_string(e.frameCount)
            + " " + Bits(e.frameSpeed) + " limit " + Bits(e.timeLimit) + " collide " + Bits(e.collideOneMinusFriction) + " " + Bits(e.collideResilience)
            + " " + Bits(e.collideSqrCutoff) + " scale " + Bits3(e.velocityScale) + " turn " + Bits3(e.apDefaultRotation) + " actions "
            + std::to_string(e.actions.size()) + " " + ActionsCrc(e.actions) + " at " + std::to_string(lib.IndexOf(e)) + "\n";
    }
    for (std::size_t i = 0; i < lib.GroupCount(); ++i)
    {
        const ParticleGroupDef& g = lib.GroupAt(i);
        out += "group ";
        Escape(g.name, out);
        out += " flags " + std::to_string(g.flags) + " limit " + Bits(g.timeLimit) + " items " + std::to_string(g.items.size()) + "\n";
        for (const ParticleGroupDef::Item& item : g.items)
        {
            out += "item";
            for (const std::string* name : {&item.effect, &item.onPlayChild, &item.onBirthChild, &item.onDeadChild})
            {
                out += " [";
                Escape(*name, out);
                out += "]";
            }
            out += " " + Bits(item.time0) + " " + Bits(item.time1) + " " + std::to_string(item.flags) + "\n";
        }
    }

    // Every group, then every effect, played.
    static const float turns[4][9] = {{1, 0, 0, 0, 1, 0, 0, 0, 1}, {0, 0, -1, 0, 1, 0, 1, 0, 0}, {1, 0, 0, 0, 0, 1, 0, -1, 0}, {-1, 0, 0, 0, -1, 0, 0, 0, 1}};
    static const std::uint32_t frames[8] = {33, 16, 50, 100, 7, 66, 33, 20};
    const std::size_t count = lib.GroupCount() + lib.EffectCount();
    for (std::size_t n = 0; n < count; ++n)
    {
        const bool isGroup = n < lib.GroupCount();
        std::string name = isGroup ? lib.GroupAt(n).name : lib.EffectAt(n - lib.GroupCount()).name;
        if (n % 3 == 1)   // (asked for in capitals and with the other slash)
            for (char& c : name)
                c = c == '\\' ? '/' : c >= 'a' && c <= 'z' ? static_cast<char>(c - 'a' + 'A') : c;
        const std::uint32_t seed = ParticleHash(static_cast<std::uint32_t>(n) + 1u);
        std::uint32_t state = seed;
        auto next = [&state] {
            state = state * 1664525u + 1013904223u;
            return state >> 8;
        };
        auto sane = [&next](float scale) {
            const int v = static_cast<int>(next() % 401) - 200;
            return static_cast<float>(v) / scale;
        };
        float floorY = 0.0f;
        auto place = [&](ParticlePlayer& player) {
            const float* turn = turns[next() % 4];
            float m[16] = {turn[0], turn[1], turn[2], 0, turn[3], turn[4], turn[5], 0, turn[6], turn[7], turn[8], 0, 0, 0, 0, 1};
            m[12] = sane(8.0f);
            m[13] = sane(8.0f);
            m[14] = sane(8.0f);
            PVec velocity;
            velocity.x = sane(32.0f);
            velocity.y = sane(32.0f);
            velocity.z = sane(32.0f);
            floorY = m[13] - 1.0f;
            player.UpdateParent(m, velocity);
        };
        ParticlePlayer player;
        if (!player.Create(lib, name, seed))
        {
            out += "play ";
            Escape(name, out);
            out += " none\n";
            continue;
        }
        // A floor a metre under where the player was last put, facing up.
        player.SetRayPick([&floorY](const PVec& start, const PVec& dir, float range, float& hitRange, PVec& normal) {
            if (!(dir.y < 0.0f))
                return false;
            const float t = (floorY - start.y) / dir.y;
            if (!(t >= 0.0f) || t > range)
                return false;
            hitRange = t;
            normal = PVec{0.0f, 1.0f, 0.0f};
            return true;
        });
        place(player);
        player.Play();
        std::uint32_t crc = 0;
        std::size_t peak = 0, sum = 0;
        for (int frame = 0; frame < 36; ++frame)
        {
            if (frame == 12)
                place(player);
            if (frame == 24)
                player.Stop(true);
            if (frame == 31)
            {
                const std::uint32_t then = next() % 3;
                if (then == 0)
                    player.Stop(false);
                else if (then == 1)
                    player.Play();
            }
            player.OnFrame(frames[next() % 8]);
            Bytes all;
            AddU32(all, crc);
            AddU32(all, player.IsPlaying() ? 1u : 0u);
            std::size_t particles = 0;
            player.ForEachEffect([&](const ParticleEffect& effect, std::size_t item) {
                AddU32(all, static_cast<std::uint32_t>(item));
                AddU32(all, effect.Seed());
                AddU32(all, effect.StepCount());
                AddU32(all, effect.IsPlaying() ? 1u : 0u);
                AddU32(all, static_cast<std::uint32_t>(effect.Particles().size()));
                particles += effect.Particles().size();
                for (const Particle& p : effect.Particles())
                {
                    AddNumber(all, p.rot);
                    AddPVec(all, p.pos);
                    AddPVec(all, p.posB);
                    AddPVec(all, p.vel);
                    AddPVec(all, p.size);
                    AddU32(all, p.color);
                    AddNumber(all, p.age);
                    AddU32(all, p.frame | (static_cast<std::uint32_t>(p.flags) << 16));
                    const ParticleSprite s = effect.Sprite(p);
                    AddU32(all, static_cast<std::uint32_t>(s.mode));
                    AddPVec(all, s.pos);
                    AddPVec(all, s.dir);
                    AddPVec(all, s.T);
                    AddPVec(all, s.R);
                    for (const float f : {s.rx, s.ry, s.sina, s.cosa, s.uv[0], s.uv[1], s.uv[2], s.uv[3]})
                        AddNumber(all, f);
                }
            });
            crc = Crc32(all.data(), all.size());
            peak = std::max(peak, particles);
            sum += particles;
        }
        char text[16];
        std::snprintf(text, sizeof(text), "%08x", crc);
        out += "play ";
        Escape(name, out);
        out += std::string(isGroup ? " group" : " effect") + (player.IsPlaying() ? " playing" : " stopped") + " peak " + std::to_string(peak) + " sum "
            + std::to_string(sum) + " " + text + "\n";
    }
}

std::string DumpParticles(const std::string& path)
{
    noolith::ParticleLibrary lib;
    lib.Load(ReadBytes(path));
    std::string out;
    DumpParticleLibrary(lib, out);
    return out;
}

// A made-up particles.xr, drawn from the sequence `state` is at: effects with actions of every
// kind over domains of every kind, groups with children, and faults.
std::string MadeUpParticlesFile(std::uint32_t& state)
{
    using namespace noolith;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto u16 = [](std::string& f, std::uint32_t v) {
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v)));
        f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> 8)));
    };
    auto u32 = [](std::string& f, std::uint32_t v) {
        for (int k = 0; k < 4; ++k)
            f.push_back(static_cast<char>(static_cast<std::uint8_t>(v >> (8 * k))));
    };
    auto f32 = [&u32](std::string& f, float v) {
        std::uint32_t bits;
        std::memcpy(&bits, &v, 4);
        u32(f, bits);
    };
    auto chunk = [&u32](std::string& to, std::uint32_t id, const std::string& data) {
        u32(to, id);
        u32(to, static_cast<std::uint32_t>(data.size()));
        to += data;
    };
    // Numbers a float holds exactly: a place (within six metres or so), and a small amount.
    auto place = [&next] {
        const int v = static_cast<int>(next() % 401) - 200;
        return static_cast<float>(v) / 32.0f;
    };
    auto amount = [&next] { return static_cast<float>(next() % 65) / 16.0f; };
    auto vec = [&](std::string& f) {
        for (int k = 0; k < 3; ++k)
            f32(f, place());
    };
    auto domain = [&](std::string& f) {
        const std::uint32_t type = next() % 12;   // (11: a kind there is not)
        u32(f, type);
        for (int k = 0; k < 12; ++k)
            f32(f, place());
        const float radius1 = static_cast<float>(next() % 64) / 8.0f;
        const float radius2 = static_cast<float>(next() % 32) / 8.0f;
        f32(f, radius1);
        f32(f, radius2);
        f32(f, radius1 * radius1);
        f32(f, radius2 * radius2);
    };
    auto amounts = [&](std::string& f, int count) {
        for (int k = 0; k < count; ++k)
            f32(f, amount());
    };
    // magnitude, epsilon, max_radius (often the "no limit" of the Particle System API)
    auto reach = [&](std::string& f) {
        f32(f, place());
        f32(f, amount() * 0.125f);
        const bool endless = next() % 3 == 0;
        f32(f, endless ? 1.0e16f : amount() * 2.0f);
    };
    auto action = [&](std::string& f, std::uint32_t type, bool soc) {
        static const std::uint32_t flagBits[] = {0, 0, 2, 2, 1u << 29, 1u << 31, 2u | (1u << 31), 1u << 30};
        u32(f, type);
        u32(f, flagBits[next() % 8]);
        u32(f, type);
        switch (type)
        {
        case 0: case 1: domain(f); amounts(f, 3); break;
        case 3: u32(f, next() % 2); break;
        case 4:
            for (int k = 0; k < 3; ++k)
                f32(f, static_cast<float>(next() % 33) / 32.0f);
            f32(f, 0.0f);
            f32(f, amount() * 100.0f);
            break;
        case 5: vec(f); amounts(f, 5); break;
        case 6: case 7: case 11: reach(f); break;
        case 8: vec(f); break;
        case 9: vec(f); domain(f); reach(f); break;
        case 10:
            f32(f, 0.25f + amount() * 0.5f);
            u32(f, next() % 8 == 0 ? 1u : 0u);
            break;
        case 12: break;
        case 13: case 29: vec(f); vec(f); reach(f); break;
        case 14: case 31: vec(f); reach(f); break;
        case 15: case 16: case 17: domain(f); break;
        case 18: f32(f, amount() - 1.0f); break;
        case 19: case 20: u32(f, next() % 2); domain(f); break;
        case 21:
            for (int k = 0; k < 5; ++k)
                domain(f);
            f32(f, amount() * 0.25f);            // alpha
            f32(f, amount() * 60.0f);            // particles a second
            f32(f, 0.0f);                        // age
            f32(f, next() % 2 == 0 ? 0.0f : 0.25f);   // and how far off it
            vec(f);
            f32(f, amount() * 0.25f);
            break;
        case 22: amounts(f, 2); break;
        case 23:
            vec(f);
            amounts(f, 2);
            if (!soc)
            {
                f32(f, amount() * 0.0625f);
                f32(f, 1.0f);
            }
            break;
        case 24: vec(f); vec(f); break;
        case 25: case 26: case 27: case 28: vec(f); amounts(f, 1); break;
        case 30:
            f32(f, amount() + 0.0625f);
            u32(f, 1 + next() % 3);
            f32(f, amount());
            f32(f, amount() * 0.0625f + 0.015625f);
            vec(f);
            break;
        default: amounts(f, 2); break;   // (2, and kinds there are not: the list does not read)
        }
    };
    const std::uint32_t effectCount = 4 + next() % 10;
    std::vector<std::string> names;
    std::string effects;
    for (std::uint32_t e = 0; e < effectCount; ++e)
    {
        static const char* const folders[] = {"fx\\", "Zones/", "", "a\\b\\"};
        const std::string name = std::string(folders[next() % 4]) + "Effect_" + std::to_string(e);
        names.push_back(name);
        const bool soc = next() % 4 == 0;
        const std::uint32_t fault = next() % 24;
        std::string list;
        const std::uint32_t others = next() % 6;
        u32(list, fault == 1 ? 300u : 3 + others);
        action(list, 21, soc);
        for (std::uint32_t k = 0; k < others; ++k)
        {
            const std::uint32_t type = next() % 32;
            action(list, type == 2 || type == 21 ? (fault == 2 ? 2u : 12u) : type, soc);
        }
        action(list, 12, soc);
        action(list, 10, soc);
        if (fault == 3)
            list.resize(list.size() - 1 - next() % 20);
        if (fault == 4)
            list.push_back('\0');
        static const std::uint32_t flagSets[] = {1, 1 | (1u << 10), 1 | (1u << 10) | (1u << 11), 1 | (1u << 10) | (1u << 11) | (1u << 12) | (1u << 13),
            1 | (1u << 14), 1 | (1u << 15), 1 | (1u << 15) | (1u << 20), 1 | (1u << 15) | (1u << 21), 1 | (1u << 16), 1 | (1u << 16) | (1u << 17),
            1 | (1u << 18), (1u << 12) | (1u << 16) | (1u << 18) | (1u << 14)};
        const std::uint32_t flags = flagSets[next() % 12];
        std::string body, part;
        u16(part, fault == 5 ? 2u : 1u);
        chunk(body, 1, part);
        if (fault != 6)
            chunk(body, 2, name + std::string(1, '\0'));
        part.clear();
        u32(part, 1 + next() % 60);
        chunk(body, 3, part);
        chunk(body, 4, list);
        part.clear();
        u32(part, flags);
        chunk(body, 5, part);
        if (next() % 4 != 0)
        {
            part.clear();
            f32(part, 0.25f);
            f32(part, 0.5f);
            f32(part, 0.0f);
            f32(part, 0.0f);
            u32(part, next() % 9 == 0 ? 0u : 1 + next() % 4);
            u32(part, 1 + next() % 8);
            f32(part, amount() * 8.0f);
            chunk(body, 6, part);
        }
        chunk(body, 7, std::string("particles\\add") + std::string(1, '\0') + "pfx\\pfx_" + std::to_string(e) + std::string(1, '\0'));
        part.clear();
        f32(part, 0.125f + amount() * 0.25f);
        chunk(body, 8, part);
        part.clear();
        f32(part, amount() * 0.25f);
        f32(part, amount() * 0.25f);
        f32(part, amount());
        chunk(body, 0x21, part);
        part.clear();
        vec(part);
        chunk(body, 0x22, part);
        part.clear();
        vec(part);
        chunk(body, 0x25, fault == 7 ? part.substr(0, 5) : part);
        chunk(effects, e, body);
    }
    const std::uint32_t groupCount = 2 + next() % 5;
    std::string groups;
    for (std::uint32_t g = 0; g < groupCount; ++g)
    {
        const std::uint32_t fault = next() % 16;
        std::string body, part;
        u16(part, fault == 1 ? 2u : 3u);
        chunk(body, 1, part);
        chunk(body, 2, "Groups\\Group_" + std::to_string(g) + std::string(1, '\0'));
        part.clear();
        u32(part, next() % 4);
        chunk(body, 3, fault == 2 ? part.substr(0, 2) : part);
        const std::uint32_t items = next() % 5;
        part.clear();
        u32(part, fault == 3 ? items + 2 : items);
        for (std::uint32_t i = 0; i < items; ++i)
        {
            // The item's effect and its three kinds of children: effects there are, mostly.
            for (int k = 0; k < 4; ++k)
            {
                const std::uint32_t pick = next() % (effectCount + 3);
                if (pick < effectCount)
                    part += names[pick];
                else if (pick == effectCount)
                    part += "no\\such_effect";
                part.push_back('\0');
            }
            f32(part, amount() * 0.125f);
            f32(part, 0.25f + amount() * 0.5f);
            static const std::uint32_t itemFlags[] = {4, 4 | 1, 4 | 2, 4 | 2 | 16, 4 | 32, 4 | 64, 4 | 2 | 32 | 64, 0, 4 | 1 | 2 | 16 | 32 | 64};
            u32(part, itemFlags[next() % 9]);
        }
        chunk(body, 4, part);
        if (next() % 2 == 0)
        {
            part.clear();
            f32(part, next() % 3 == 0 ? 0.0f : amount() * 0.5f);
            chunk(body, 5, part);
        }
        chunk(groups, g, body);
    }
    std::string file;
    chunk(file, 1, "x");
    chunk(file, 3, effects);
    chunk(file, 4, groups);
    if (next() % 30 == 0)
        file.resize(next() % (file.size() + 1));
    return file;
}

std::string DumpParticleSeed(const std::string& seedText)
{
    using namespace noolith;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    // Numbers a float holds exactly: a place (within six metres or so), and a small amount.
    auto place = [&next] {
        const int v = static_cast<int>(next() % 401) - 200;
        return static_cast<float>(v) / 32.0f;
    };
    auto amount = [&next] { return static_cast<float>(next() % 65) / 16.0f; };
    std::string out;

    // What needs no library: the hashes and seeds, colours, the noise.
    for (int i = 0; i < 8; ++i)
    {
        const std::uint32_t a = next() * 2654435761u;
        const std::uint32_t b = next();
        ParticleRandom random(a, b, static_cast<std::uint32_t>(i), b >> 3);
        const int first = random.I();
        const int below = random.I(7);
        out += "hash " + std::to_string(ParticleHash(a)) + " " + std::to_string(ParticleChildSeed(a, b, static_cast<std::uint32_t>(i) % 3, b >> 5)) + " "
            + std::to_string(ParticleItemSeed(a, b % 9)) + " " + std::to_string(first) + " " + std::to_string(below) + " " + Bits(random.F()) + "\n";
    }
    static const float channels[] = {0.0f, 1.0f, 0.5f, -0.25f, 1.5f, 0.999f, 255.0f, 1e20f, -1e20f, 0.0039f};
    for (int i = 0; i < 12; ++i)
    {
        const float a = channels[next() % 10];
        const float r = channels[next() % 10];
        const float g = channels[next() % 10];
        const float b = channels[next() % 10];
        out += "colour " + std::to_string(ParticleColor(a, r, g, b)) + "\n";
    }
    {
        Bytes tables;
        for (int i = 0; i < 514; ++i)
        {
            AddU32(tables, static_cast<std::uint32_t>(ParticleNoisePermutation()[i]));
            for (int k = 0; k < 3; ++k)
                AddF32(tables, ParticleNoiseGradients()[i * 3 + k]);
        }
        out += "noise tables " + CrcOf(tables) + "\n";
    }
    for (int i = 0; i < 40; ++i)
    {
        PVec v;
        v.x = place() * 5.0f;
        v.y = place();
        v.z = place() * 0.125f;
        const float frequency = amount() + 0.0625f;
        const int octaves = static_cast<int>(next() % 4);
        out += "noise " + Bits(ParticleNoise3(v)) + " " + Bits(ParticleFractalSum3(v, frequency, octaves)) + "\n";
    }

    const std::string file = MadeUpParticlesFile(state);
    ParticleLibrary lib;
    lib.Load(Bytes(file.begin(), file.end()));
    DumpParticleLibrary(lib, out);
    return out;
}

// The graphics card's records for a library: its tables, then a player built for every group and
// effect (some freed again on the way, so that ranges are used twice), commands, and a made-up
// piece of level to collide with and rays into it.
void DumpParticleGpu(const noolith::ParticleLibrary& lib, std::uint32_t& state, std::string& out)
{
    using namespace noolith;
    using namespace noolith::gpu;
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    auto sane = [&next](float scale) {
        const int v = static_cast<int>(next() % 401) - 200;
        return static_cast<float>(v) / scale;
    };
    const ParticleTables tables = BuildParticleTables(lib);
    {
        Bytes defs, actions, noise;
        for (const std::uint32_t v : tables.defs)
            AddU32(defs, v);
        for (const auto& row : tables.actions)
            for (const std::uint32_t v : row)
                AddU32(actions, v);
        for (const std::int32_t v : tables.noisePerm)
            AddU32(noise, static_cast<std::uint32_t>(v));
        for (const auto& row : tables.noiseGrad)
            for (const float v : row)
                AddF32(noise, v);
        out += "tables defs " + CrcOf(defs) + " actions " + CrcOf(actions) + " noise " + CrcOf(noise) + "\n";
    }
    ParticleAllocators alloc;
    std::vector<ParticlePlayerLayout> live;
    const std::size_t count = lib.GroupCount() + lib.EffectCount() + 1;
    for (std::size_t n = 0; n < count; ++n)
    {
        std::string name = n < lib.GroupCount() ? lib.GroupAt(n).name : n + 1 < count ? lib.EffectAt(n - lib.GroupCount()).name : "no such thing";
        if (n % 3 == 1)
            for (char& c : name)
                c = c == '\\' ? '/' : c >= 'a' && c <= 'z' ? static_cast<char>(c - 'a' + 'A') : c;
        std::vector<ParticleWrite> writes;
        ParticlePlayerLayout l;
        const bool made = BuildParticlePlayer(lib, name, ParticleHash(static_cast<std::uint32_t>(n) + 7u), alloc, l, writes);
        Bytes w, batches;
        for (const ParticleWrite& write : writes)
        {
            AddU32(w, write.buffer);
            AddU32(w, write.dword);
            AddU32(w, write.value);
        }
        for (const ParticleDrawBatch& batch : l.batches)
            for (const std::uint32_t v : {batch.def, batch.slotFirst, batch.slots, batch.item, batch.kind})
                AddU32(batches, v);
        out += "player ";
        Escape(name, out);
        out += std::string(made ? " made " : " none ") + std::to_string(l.player);
        for (const std::uint32_t v : {l.emitterFirst, l.emitterCount, l.mainEmitters, l.actionStateFirst, l.actionStateCount, l.itemFirst, l.itemCount,
                 l.poolFirst, l.poolCount, l.slotFirst, l.slotCount})
            out += " " + std::to_string(v);
        out += std::string(l.collides ? " collides" : " free") + " batches " + CrcOf(batches) + " writes " + CrcOf(w) + "\n";
        if (made)
            live.push_back(l);
        if (!live.empty() && next() % 3 == 0)
        {
            const std::size_t gone = next() % live.size();
            FreeParticlePlayer(alloc, live[gone]);
            live.erase(live.begin() + static_cast<std::ptrdiff_t>(gone));
        }
    }
    FreeParticlePlayer(alloc, ParticlePlayerLayout{});
    out += "sizes";
    for (const RangeAllocator* ranges : {&alloc.players, &alloc.emitters, &alloc.actionStates, &alloc.items, &alloc.pools, &alloc.slots})
        out += " " + std::to_string(ranges->Size());
    out += "\n";

    std::vector<std::array<std::uint32_t, 4>> commands;
    for (int i = 0; i < 3; ++i)
    {
        const std::uint32_t player = next() % 100;
        const std::uint32_t ops = next() % 32;
        const std::uint32_t ms = next() % 1000;
        float m[16];
        for (float& v : m)
            v = sane(16.0f);
        PVec velocity;
        velocity.x = sane(8.0f);
        velocity.y = sane(8.0f);
        velocity.z = sane(8.0f);
        PackParticleCommand(player, ops, ms, m, velocity, commands);
    }
    Bytes packed;
    for (const auto& row : commands)
        for (const std::uint32_t v : row)
            AddU32(packed, v);
    out += "commands " + CrcOf(packed) + "\n";

    // Two pieces of level, the second after the first in the tables; rays into the first.
    ParticleCollisionTables collision;
    ParticleCollisionRegion regions[2];
    for (ParticleCollisionRegion& region : regions)
    {
        static const float cellSizes[] = {2.0f, 0.5f, 4.0f};
        region.minX = sane(16.0f);
        region.minZ = sane(16.0f);
        region.cellSize = cellSizes[next() % 3];
        region.dimX = 1 + next() % 6;
        region.dimZ = 1 + next() % 6;
        const std::uint32_t triangles = next() % 40;
        for (std::uint32_t t = 0; t < triangles; ++t)
        {
            std::array<float, 9> corners;
            for (float& v : corners)
                v = sane(16.0f);
            region.triangles.push_back(corners);
        }
        AppendCollisionRegion(region, collision);
    }
    {
        Bytes all;
        for (const std::uint32_t v : collision.regions)
            AddU32(all, v);
        for (const auto& cell : collision.cells)
            for (const std::uint32_t v : cell)
                AddU32(all, v);
        for (const std::uint32_t v : collision.cellTris)
            AddU32(all, v);
        for (const auto& corner : collision.tris)
            for (const float v : corner)
                AddF32(all, v);
        out += "collision regions " + std::to_string(collision.regions.size()) + " cells " + std::to_string(collision.cells.size()) + " in cells "
            + std::to_string(collision.cellTris.size()) + " corners " + std::to_string(collision.tris.size()) + " " + CrcOf(all) + "\n";
    }
    static const float ways[6][3] = {{0, -1, 0}, {0, 1, 0}, {1, 0, 0}, {0, 0, -1}, {0.6f, -0.8f, 0}, {0, -0.6f, 0.8f}};
    for (int i = 0; i < 60; ++i)
    {
        PVec start;
        start.x = sane(16.0f);
        start.y = sane(16.0f);
        start.z = sane(16.0f);
        const float* way = ways[next() % 6];
        const float range = static_cast<float>(next() % 400) / 8.0f;
        float hit = -1.0f;
        PVec normal;
        if (RegionRayPick(regions[0], start, PVec{way[0], way[1], way[2]}, range, hit, normal))
        {
            Bytes n;
            AddPVec(n, normal);
            out += "ray " + Bits(hit) + " " + CrcOf(n) + "\n";
        }
        else
            out += "ray none\n";
    }
}

std::string DumpParticlesGpu(const std::string& path)
{
    noolith::ParticleLibrary lib;
    lib.Load(ReadBytes(path));
    std::uint32_t state = static_cast<std::uint32_t>(lib.EffectCount() * 31 + lib.GroupCount());
    std::string out;
    DumpParticleGpu(lib, state, out);
    return out;
}

std::string DumpParticleGpuSeed(const std::string& seedText)
{
    using namespace noolith;
    using namespace noolith::gpu;
    std::uint32_t state = static_cast<std::uint32_t>(std::strtoul(seedText.c_str(), nullptr, 10));
    auto next = [&state] {
        state = state * 1664525u + 1013904223u;
        return state >> 8;
    };
    std::string out;
    // Ranges taken and given back at random, and how large a pool of children comes out.
    RangeAllocator ranges;
    std::vector<std::pair<std::uint32_t, std::uint32_t>> taken;
    for (int i = 0; i < 80; ++i)
    {
        if (!taken.empty() && next() % 5 < 2)
        {
            const std::size_t gone = next() % taken.size();
            ranges.Free(taken[gone].first, taken[gone].second);
            taken.erase(taken.begin() + static_cast<std::ptrdiff_t>(gone));
            out += "freed, size " + std::to_string(ranges.Size()) + "\n";
        }
        else
        {
            const std::uint32_t count = next() % 9;
            const std::uint32_t at = ranges.Allocate(count);
            if (count != 0)
                taken.emplace_back(at, count);
            out += "range " + std::to_string(count) + " at " + std::to_string(at) + " size " + std::to_string(ranges.Size()) + "\n";
        }
    }
    static const std::uint32_t maxima[] = {0, 1, 3, 16, 100, 124, 1000, 16384, 65536, 70000};
    for (int i = 0; i < 12; ++i)
    {
        const std::uint32_t parent = maxima[next() % 10];
        const std::uint32_t child = maxima[next() % 10];
        out += "pool " + std::to_string(ParticlePoolSize(parent, child)) + "\n";
    }
    const std::string file = MadeUpParticlesFile(state);
    ParticleLibrary lib;
    lib.Load(Bytes(file.begin(), file.end()));
    DumpParticleGpu(lib, state, out);
    return out;
}
} // namespace

int main(int argc, char** argv)
{
    const std::string what = argc > 1 ? argv[1] : "";
    std::string out;
    if (what == "ini" && argc > 2)
        out = DumpIni(argv[2]);
    else if (what == "archive" && argc > 2)
        out = DumpArchive(argv[2]);
    else if (what == "text" && argc > 2)
        out = DumpText(argv[2]);
    else if (what == "json" && argc > 2)
        out = DumpJson(argv[2]);
    else if (what == "console" && argc > 2)
        out = DumpConsole(argv[2]);
    else if (what == "scheduler" && argc > 2)
        out = DumpScheduler(argv[2]);
    else if (what == "save" && argc > 2)
        out = DumpSave(argv[2]);
    else if (what == "lanims" && argc > 2)
        out = DumpLanims(argv[2]);
    else if (what == "gamemtl" && argc > 2)
        out = DumpGameMaterials(argv[2]);
    else if (what == "senv" && argc > 2)
        out = DumpSoundEnvironments(argv[2]);
    else if (what == "sndenv" && argc > 3)
        out = DumpSoundEnvironmentGeometry(argv[2], argv[3]);
    else if (what == "oggs" && argc > 2)
        out = DumpOggParams(argv[2]);
    else if (what == "sounds" && argc > 2)
        out = DumpSounds(argv[2]);
    else if (what == "levelspawn" && argc > 2)
        out = DumpLevelSpawn(argv[2]);
    else if (what == "psstatic" && argc > 2)
        out = DumpStaticParticles(argv[2]);
    else if (what == "allspawn" && argc > 2)
        out = DumpAllSpawn(argv[2]);
    else if (what == "mesh" && argc > 2)
        out = DumpMesh(argv[2]);
    else if (what == "shaders" && argc > 2)
        out = DumpShaders(argv[2]);
    else if (what == "ogf" && argc > 2)
        out = DumpOgf(argv[2]);
    else if (what == "motions" && argc > 2)
        out = DumpMotions(argv[2]);
    else if (what == "details" && argc > 2)
        out = DumpDetails(argv[2]);
    else if (what == "dds" && argc > 2)
        out = DumpDds(argv[2]);
    else if (what == "thm" && argc > 2)
        out = DumpThm(argv[2]);
    else if (what == "texture" && argc > 2)
        out = DumpTexture(argv[2]);
    else if (what == "enhance" && argc > 2)
        out = DumpEnhance(argv[2]);
    else if (what == "enhancer" && argc > 2)
        out = DumpEnhancer(argv[2]);
    else if (what == "vfs" && argc > 2)
        out = DumpVfs(argv[2]);
    else if (what == "texconv" && argc > 2)
        out = DumpTextureConversion(argv[2]);
    else if (what == "textures" && argc > 2)
        out = DumpTextures(argv[2]);
    else if (what == "level" && argc > 2)
        out = DumpLevelSeed(argv[2]);
    else if (what == "levels" && argc > 2)
        out = DumpLevels(argv[2]);
    else if (what == "levelai" && argc > 2)
        out = DumpLevelAi(argv[2]);
    else if (what == "gct" && argc > 2)
        out = DumpGct(argv[2]);
    else if (what == "gamegraph" && argc > 2)
        out = DumpGameGraphFile(argv[2]);
    else if (what == "aigraphs" && argc > 2)
        out = DumpAiGraphs(argv[2]);
    else if (what == "aigraph" && argc > 2)
        out = DumpAiGraphSeed(argv[2]);
    else if (what == "weathers" && argc > 2)
        out = DumpWeatherOf(argv[2]);
    else if (what == "weather" && argc > 2)
        out = DumpWeatherSeed(argv[2]);
    else if (what == "planner" && argc > 2)
        out = DumpPlannerSeed(argv[2]);
    else if (what == "particles" && argc > 2)
        out = DumpParticles(argv[2]);
    else if (what == "particle" && argc > 2)
        out = DumpParticleSeed(argv[2]);
    else if (what == "particlesgpu" && argc > 2)
        out = DumpParticlesGpu(argv[2]);
    else if (what == "video" && argc > 2)
        out = DumpVideo(argv[2]);
    else if (what == "particlegpu" && argc > 2)
        out = DumpParticleGpuSeed(argv[2]);
    else if (what == "items" && argc > 2)
        out = DumpItems(argv[2]);
    else if (what == "item" && argc > 2)
        out = DumpItemSeed(argv[2]);
    else if (what == "trades" && argc > 2)
        out = DumpTrades(argv[2]);
    else if (what == "trade" && argc > 2)
        out = DumpTradeSeed(argv[2]);
    else if (what == "upgrades" && argc > 2)
        out = DumpUpgrades(argv[2]);
    else if (what == "upgrade" && argc > 2)
        out = DumpUpgradeSeed(argv[2]);
    else if (what == "detectors" && argc > 2)
        out = DumpDetectors(argv[2]);
    else if (what == "detector" && argc > 2)
        out = DumpDetectorSeed(argv[2]);
    else if (what == "combats" && argc > 2)
        out = DumpCombats(argv[2]);
    else if (what == "combat" && argc > 2)
        out = DumpCombatSeed(argv[2]);
    else if (what == "ppe" && argc > 2)
        out = DumpPostProcess(argv[2]);
    else if (what == "envelope" && argc > 2)
        out = DumpPostProcessSeed(argv[2]);
    else if (what == "zones" && argc > 2)
        out = DumpServerEntities(argv[2]);
    else if (what == "zone" && argc > 2)
        out = DumpServerEntitySeed(argv[2]);
    else if (what == "walks" && argc > 2)
        out = DumpWalk(argv[2]);
    else if (what == "walk" && argc > 2)
        out = DumpWalkSeed(argv[2]);
    else if (what == "shape" && argc > 2)
        out = DumpShapeSeed(argv[2]);
    else if (what == "news" && argc > 2)
        out = DumpNewsSeed(argv[2]);
    else if (what == "xml" && argc > 2)
        out = DumpXml(argv[2]);
    else if (what == "xmltext" && argc > 2)
        out = DumpXmlSeed(argv[2]);
    else if (what == "anomalies" && argc > 2)
        out = DumpZones(argv[2]);
    else if (what == "anomaly" && argc > 2)
        out = DumpZoneSeed(argv[2]);
    else if (what == "weapons" && argc > 2)
        out = DumpWeapons(argv[2]);
    else if (what == "weapon" && argc > 2)
        out = DumpWeaponSeed(argv[2]);
    else if (what == "actors" && argc > 2)
        out = DumpActors(argv[2]);
    else if (what == "actor" && argc > 2)
        out = DumpActorSeed(argv[2]);
    else if (what == "world" && argc > 2)
        out = DumpWorldSeed(argv[2]);
    else if (what == "grenades" && argc > 2)
        out = DumpGrenades(argv[2]);
    else if (what == "grenade" && argc > 2)
        out = DumpGrenadeSeed(argv[2]);
    else if (what == "huds" && argc > 2)
        out = DumpHuds(argv[2]);
    else if (what == "hud" && argc > 2)
        out = DumpHudSeed(argv[2]);
    else if (what == "characters" && argc > 2)
        out = DumpCharacters(argv[2]);
    else if (what == "character" && argc > 2)
        out = DumpCharacterSeed(argv[2]);
    else if (what == "dialogs" && argc > 2)
        out = DumpDialogs(argv[2]);
    else if (what == "dialog" && argc > 2)
        out = DumpDialogSeed(argv[2]);
    else if (what == "tasks" && argc > 2)
        out = DumpTasks(argv[2]);
    else if (what == "task" && argc > 2)
        out = DumpTaskSeed(argv[2]);
    else if (what == "uicores" && argc > 2)
        out = DumpUiCores(argv[2]);
    else if (what == "uicore" && argc > 2)
        out = DumpUiCoreSeed(argv[2]);
    else if (what == "bindings" && argc > 2)
        out = DumpBindings(argv[2]);
    else if (what == "binding" && argc > 2)
        out = DumpBindingSeed(argv[2]);
    else if (what == "window" && argc > 2)
        out = DumpWindowSeed(argv[2]);
    else if (what == "control" && argc > 2)
        out = DumpControlSeed(argv[2]);
    else if (what == "layouts" && argc > 2)
        out = DumpLayouts(argv[2]);
    else if (what == "uidialog" && argc > 2)
        out = DumpUiDialogSeed(argv[2]);
    else if (what == "messageboxes" && argc > 2)
        out = DumpMessageBoxes(argv[2]);
    else if (what == "keybindings" && argc > 2)
        out = DumpKeyBindings(argv[2]);
    else if (what == "keybinding" && argc > 2)
        out = DumpKeyBindingSeed(argv[2]);
    else if (what == "dragdrops" && argc > 2)
        out = DumpDragDrops(argv[2]);
    else if (what == "dragdrop" && argc > 2)
        out = DumpDragDropSeed(argv[2]);
    else if (what == "messageswnds" && argc > 2)
        out = DumpMessagesWnds(argv[2]);
    else if (what == "messageswnd" && argc > 2)
        out = DumpMessagesSeed(argv[2]);
    else if (what == "mainhuds" && argc > 2)
        out = DumpMainHuds(argv[2]);
    else if (what == "mainhud" && argc > 2)
        out = DumpMainHudSeed(argv[2]);
    else if (what == "talkwnds" && argc > 2)
        out = DumpTalkWnds(argv[2]);
    else if (what == "talkwnd" && argc > 2)
        out = DumpDialogSeedWith(argv[2], true);
    else if (what == "mainmenus" && argc > 2)
        out = DumpMainMenus(argv[2]);
    else if (what == "mainmenu" && argc > 2)
        out = DumpMainMenuSeed(argv[2]);
    else if (what == "sequences" && argc > 2)
        out = DumpSequences(argv[2]);
    else if (what == "sequence" && argc > 2)
        out = DumpSequenceSeed(argv[2]);
    else if (what == "pdas" && argc > 2)
        out = DumpPdas(argv[2]);
    else if (what == "pda" && argc > 2)
        out = DumpPdaSeed(argv[2]);
    else if (what == "actormenus" && argc > 2)
        out = DumpActorMenus(argv[2]);
    else if (what == "actormenu" && argc > 2)
        out = DumpActorMenuSeed(argv[2]);
    else if (what == "gameuis" && argc > 2)
        out = DumpGameUis(argv[2]);
    else if (what == "gameui" && argc > 2)
        out = DumpGameUiSeed(argv[2]);
    else if (what == "convert" && argc > 2)
        out = DumpConvertSeed(argv[2]);
    else if (what == "conversion" && argc > 2)
        out = DumpConvertInstall(argv[2]);
    else
    {
        std::fprintf(stderr, "usage: NoolithParityDump <what> <file>   (see the top of NoolithParityDump.cpp)\n");
        return 2;
    }
    std::fwrite(out.data(), 1, out.size(), stdout);
    return 0;
}
