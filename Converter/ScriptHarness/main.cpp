// NoolithScriptHarness: runs a converted game's scripts outside Unreal, the way
// UNoolithScriptSubsystem drives the script engine (Source/NoolithScript/Private/Core): the
// engine's start, a new game, the actor's object, then frames of the actor and the A-Life
// simulation. It reports the new game, the people and monsters that came online, the tasks and
// news, who will talk, the script errors and the engine functions the scripts asked for that
// aren't ported. See README.md.
//
// NoolithScriptHarness <converted game folder> <level> [seconds] [options]
//   --at <object>      start the actor where a server object is (alife():object(name))
//   --talk             try a talk with every living person on the level
//   --tips             the tip under the crosshair for every person, body and box on the level
//   --search           search every body on the level: what it holds, one thing taken and given back
//   --trade            trade with every living person on the level who will: stock, prices, a sale and a purchase
//   --assume-sounds    take a sound set the data hasn't got as present (its first file)
//   --stub-marshal     a stand-in for Anomaly's built-in marshal library that fails when used
//   --quiet            only errors and the summary
//   --sequence <name>  play a sequence of game_tutorials.xml (intro_game, outro_game, credits_seq, ...) to its end
//   --upgrades <item>  the upgrade tree of an item section (wpn_ak74): its scheme, its upgrades, what installing them all does
//   --lua <code>       run Lua at the end and print what it returns (repeatable)
//   --seed <number>    seed the scripts' math.random with it once the engine has started (the engine
//                      seeds it from the clock): two runs then make the same new game
//   --new-game-lua <code>  run Lua as soon as the new game is made, before the actor's object and
//                      any frame, and print what it returns (repeatable)
#include "ScriptCore.h"
#include "GameObject.h"
#include "NoolithData/Ui/UiSequencer.h"
#include "NoolithData/Game/Upgrades.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Items.h"
#include "NoolithData/Game/Tasks.h"
#include "NoolithData/Game/News.h"
#include "NoolithData/Game/PostProcess.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiHud.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <map>
#include <sstream>
#include <unordered_map>

namespace fs = std::filesystem;
using namespace noolith;

static std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return (char)std::tolower(c); });
    return s;
}

struct HarnessHost : script::Host
{
    std::unordered_map<std::string, std::string> byLower; // lower-cased path -> real path (files and folders)
    std::map<std::string, int> errorCounts;
    int errors = 0, warnings = 0;
    bool quiet = false;
    bool assumeSounds = false; // the first sound of every set exists (the harness has no sound archives)
    int assumed = 0;
    uint32_t timeMs = 0;
    uint64_t gameStart = 0;
    float timeOfDay = 9 * 3600.0f;

    explicit HarnessHost(const std::string& root)
    {
        for (auto& e : fs::recursive_directory_iterator(root))
            byLower[Lower(e.path().generic_string())] = e.path().generic_string();
        byLower[Lower(root)] = root;
    }
    std::string Resolve(std::string path) const
    {
        std::replace(path.begin(), path.end(), '\\', '/');
        std::string out;
        // collapse double slashes
        for (char c : path)
            if (!(c == '/' && !out.empty() && out.back() == '/'))
                out += c;
        auto it = byLower.find(Lower(out));
        return it != byLower.end() ? it->second : out;
    }
    void Log(script::LogLevel level, const std::string& text) override
    {
        if (level == script::LogLevel::Error)
        {
            ++errors;
            std::string key = text.substr(0, 160);
            if (errorCounts[key]++ < 1)
                std::cout << "ERROR " << text << "\n";
        }
        else if (level == script::LogLevel::Warning)
        {
            ++warnings;
            std::string key = "W " + text.substr(0, 160);
            if (errorCounts[key]++ < 1 && !quiet)
                std::cout << "warn  " << text << "\n";
        }
        else if (level != script::LogLevel::Detail && !quiet)
            std::cout << "      " << text << "\n";
    }
    bool ReadFile(const std::string& path, std::string& text) override
    {
        std::ifstream f(Resolve(path), std::ios::binary);
        if (!f)
            return false;
        std::stringstream ss;
        ss << f.rdbuf();
        text = ss.str();
        return true;
    }
    bool FileExists(const std::string& path) override
    {
        if (fs::is_regular_file(Resolve(path)))
            return true;
        if (!assumeSounds)
            return false;
        const std::string l = Lower(path);
        if (l.find("/sounds/") == std::string::npos || l.size() < 5 || l.compare(l.size() - 4, 4, ".ogg") != 0)
            return false;
        // Only in folders the harness doesn't have at all: a folder that is here answers for itself.
        {
            std::string p = path;
            std::replace(p.begin(), p.end(), '\\', '/');
            const size_t slash = p.rfind('/');
            if (slash != std::string::npos && fs::is_directory(Resolve(p.substr(0, slash))))
                return false;
        }
        // A numbered set (name1, name2, ...) is asked for one after the other: its first file
        // exists, the rest don't. Any other name asked for on its own exists.
        const size_t end = l.size() - 4;
        size_t d = end;
        while (d > 0 && std::isdigit((unsigned char)l[d - 1]))
            --d;
        const std::string base = l.substr(0, d);
        const int n = d == end ? 0 : std::atoi(l.substr(d, end - d).c_str());
        if (n >= 2 && lastBase == base && lastNumber == n - 1)
        {
            lastBase.clear();
            return false;
        }
        lastBase = base;
        lastNumber = n;
        ++assumed;
        return true;
    }
    std::string lastBase;
    int lastNumber = -1;
    std::vector<std::string> ListFiles(const std::string& folder, const std::string& mask) override
    {
        std::vector<std::string> out;
        const std::string dir = Resolve(folder);
        if (!fs::is_directory(dir))
            return out;
        // "*.ltx", "*", "prefix*"
        const std::string m = Lower(mask);
        const auto star = m.find('*');
        const std::string pre = star == std::string::npos ? m : m.substr(0, star);
        const std::string post = star == std::string::npos ? "" : m.substr(star + 1);
        for (auto& e : fs::directory_iterator(dir))
        {
            if (!e.is_regular_file())
                continue;
            const std::string n = e.path().filename().string(), l = Lower(n);
            if (l.size() >= pre.size() + post.size() && l.compare(0, pre.size(), pre) == 0 && l.compare(l.size() - post.size(), post.size(), post) == 0)
                out.push_back(n);
        }
        std::sort(out.begin(), out.end());
        return out;
    }
    uint32_t TimeGlobal() override { return timeMs; }
    uint64_t GameTime() override
    {
        if (gameStart == 0)
            gameStart = script::XrayGenerateTime(2012, 6, 1, 0, 0, 0);
        return gameStart + (uint64_t)(timeOfDay * 1000.0);
    }
};

int main(int argc, char** argv)
{
    if (argc < 3)
    {
        std::cerr << "NoolithScriptHarness <converted game folder> <level> [seconds] [--at object] [--talk] [--assume-sounds] [--stub-marshal] [--quiet] [--sequence name] [--upgrades item] [--seed number] [--new-game-lua code]... [--lua code]...\n";
        return 2;
    }
    const std::string dataDir = argv[1], level = argv[2];
    double seconds = argc > 3 && argv[3][0] != '-' ? std::atof(argv[3]) : 10.0;
    bool talk = false, search = false, trade = false, tips = false;
    std::vector<std::string> sequences;
    std::vector<std::string> upgradeItems;
    std::vector<std::string> lua, newGameLua;
    std::string seed;
    std::string atObject;
    bool stubMarshal = false;
    HarnessHost host(dataDir);
    for (int i = 3; i < argc; ++i)
    {
        const std::string a = argv[i];
        if (a == "--talk")
            talk = true;
        else if (a == "--search")
            search = true;
        else if (a == "--tips")
            tips = true;
        else if (a == "--trade")
            trade = true;
        else if (a == "--assume-sounds")
            host.assumeSounds = true;
        else if (a == "--quiet")
            host.quiet = true;
        else if (a == "--stub-marshal")
            stubMarshal = true;
        else if (a == "--at" && i + 1 < argc)
            atObject = argv[++i];
        else if (a == "--upgrades" && i + 1 < argc)
            upgradeItems.push_back(argv[++i]);
        else if (a == "--sequence" && i + 1 < argc)
            sequences.push_back(argv[++i]);
        else if (a == "--lua" && i + 1 < argc)
            lua.push_back(argv[++i]);
        else if (a == "--new-game-lua" && i + 1 < argc)
            newGameLua.push_back(argv[++i]);
        else if (a == "--seed" && i + 1 < argc)
            seed = argv[++i];
    }
    const auto t0 = std::chrono::steady_clock::now();
    auto elapsed = [&] { return std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count(); };

    // The player as the persistent game makes them (MakeNewActor).
    const std::string configs = fs::is_directory(host.Resolve(dataDir + "/configs")) ? host.Resolve(dataDir + "/configs") : host.Resolve(dataDir + "/config");
    Ini systemIni = LoadIniFile(configs + "/system.ltx");
    game::ItemCatalogue catalogue(&systemIni);
    game::Actor actor;
    actor.NewGame(catalogue, [&](const std::string& path, std::string& text) { return host.ReadFile(configs + "/" + path, text); });

    script::Engine engine(host, dataDir);
    if (!engine.IsValid())
    {
        std::cout << "no Lua state\n";
        return 1;
    }
    if (stubMarshal)
    {
        // Anomaly's engine has marshal built in; for checking the rest, a stand-in that only fails when used.
        std::string e;
        engine.RunString("package.preload.marshal = function() local function no() error('marshal is not ported') end return {encode = no, decode = no} end", e);
    }
    const bool started = engine.Start();
    std::cout << "== start: " << (started ? "ok" : "with errors") << " (" << elapsed() << " s)\n";
    engine.SetGameActor(&actor);
    engine.SetLevelName(level);
    std::string error;
    if (!seed.empty() && !engine.RunString("math.randomseed(" + std::to_string(std::strtoul(seed.c_str(), nullptr, 10)) + ")", error))
        std::cout << "--seed: " << error << "\n";
    const bool game = engine.StartGame(error);
    std::cout << "== new game: " << (game ? "ok" : "failed: " + error) << " (" << elapsed() << " s)\n";
    for (const std::string& code : newGameLua)
    {
        std::vector<std::string> results;
        const bool ok = engine.RunString(code, error, &results);
        std::cout << "lua> " << code << "\n";
        if (!ok)
            std::cout << "  error: " << error << "\n";
        for (const auto& r : results)
            std::cout << "  " << r << "\n";
    }

    // The actor where the game puts it.
    script::ObjectSpawn spawn;
    spawn.id = 0;
    spawn.name = "actor";
    spawn.section = "actor";
    std::vector<std::string> pos;
    if (engine.RunString("local a = alife():actor() local p = a.position return p.x, p.y, p.z", error, &pos) && pos.size() == 3)
        for (int k = 0; k < 3; ++k)
            spawn.position[k] = std::stof(pos[k]);
    else
        std::cout << "actor position: " << error << "\n";
    if (!atObject.empty())
    {
        pos.clear();
        if (engine.RunString("local o = alife():object('" + atObject + "') local p = o.position return p.x, p.y, p.z", error, &pos) && pos.size() == 3)
            for (int k = 0; k < 3; ++k)
                spawn.position[k] = std::stof(pos[k]);
        else
            std::cout << "--at " << atObject << ": " << error << "\n";
    }
    spawn.direction[2] = 1.0f;
    std::cout << "== actor at " << spawn.position[0] << " " << spawn.position[1] << " " << spawn.position[2] << "\n";
    script::GameObject* actorObject = engine.SpawnObject(spawn);
    std::cout << "== actor object: " << (actorObject ? "made" : "refused") << "\n";

    const uint32_t dt = 33;
    const int frames = (int)(seconds * 1000 / dt);
    int online = 0, offline = 0;
    for (int f = 0; f < frames; ++f)
    {
        host.timeMs += dt;
        host.timeOfDay += dt / 1000.0f * 10.0f;
        if (actorObject)
            engine.UpdateObject(actorObject, dt, spawn.position, spawn.direction);
        engine.UpdateALife(dt);
        engine.UpdatePostEffectors(dt / 1000.0f);
        for (const auto& s : engine.TakeALifeSwitches())
            (s.online ? online : offline)++;
    }
    std::cout << "== " << frames << " frames (" << seconds << " s of game), " << online << " came online, " << offline << " went offline (" << elapsed() << " s)\n";
    std::cout << "== " << engine.DescribeALife() << "\n";

    std::cout << "== tasks:";
    for (const auto& t : engine.Tasks().Tasks())
        std::cout << " " << t->id << "(" << (int)t->state << ")";
    std::cout << "\n== news: " << engine.News().All().size();
    for (const auto& n : engine.News().All())
        std::cout << " [" << n.caption << ": " << n.text.substr(0, 40) << "]";
    std::cout << "\n";

    if (talk)
    {
        // Every person on the level the actor can talk to, and their first questions.
        std::vector<std::string> ids;
        engine.RunString(
            "local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and o:alive() and o:id() ~= 0 then t[#t+1] = tostring(id) end end return table.concat(t, ',')",
            error, &ids);
        if (ids.empty())
            std::cout << "  listing people: " << error << "\n";
        int people = 0, talks = 0;
        if (!ids.empty())
        {
            std::stringstream ss(ids[0]);
            std::string id;
            while (std::getline(ss, id, ','))
            {
                ++people;
                const uint16_t pid = (uint16_t)std::stoi(id);
                if (engine.StartTalk(pid))
                {
                    ++talks;
                    engine.Talk().Update();
                    std::vector<std::string> nm;
                    engine.RunString("return level.object_by_id(" + id + "):name()", error, &nm);
                    std::cout << "  talk " << (nm.empty() ? id : nm[0]) << ": " << engine.Talk().Questions().size() << " questions\n";
                    engine.StopTalk();
                }
            }
        }
        std::cout << "== talk: " << talks << " of " << people << " people on the level\n";
    }

    if (tips)
    {
        // What the HUD would say under the crosshair for every object of the simulation on the level.
        std::vector<std::string> ids;
        engine.RunString("local t = {} for id = 1, 65534 do if level.object_by_id(id) then t[#t+1] = tostring(id) end end return table.concat(t, ',')", error, &ids);
        engine.SetGameUiActive(true);
        std::map<std::string, int> counts;
        std::stringstream ss(ids.empty() ? std::string() : ids[0]);
        std::string id;
        while (std::getline(ss, id, ','))
        {
            const std::string tip = engine.UseTipOf((uint16_t)std::stoi(id));
            if (!tip.empty())
                ++counts[tip];
        }
        ui::Hud* hud = engine.HasGameUi() ? engine.GameUi().GetHud() : nullptr;
        for (const auto& [tip, count] : counts)
        {
            if (hud)
                hud->SetUseTip(tip);
            std::string text = engine.HasUiContext() ? engine.UiContext().strings.Translate(tip) : tip;
            for (char& c : text)
                if (c == '\n')
                    c = '|';
            std::cout << "  tip " << tip << " x" << count << ": \"" << text << "\"" << (hud && hud->UseTip() == tip ? "" : " (no HUD)") << "\n";
        }
        if (hud)
            hud->SetUseTip("");
        engine.SetGameUiActive(false);
        std::cout << "== tips: " << counts.size() << " kinds\n";
    }

    if (search)
    {
        // Every dead person on the level, searched as the use key would (with the game's UI on,
        // so the search window is opened from the game's own actor_menu.xml).
        std::vector<std::string> ids;
        engine.RunString(
            "local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and not o:alive() then t[#t+1] = tostring(id) end end return table.concat(t, ',')",
            error, &ids);
        if (ids.empty())
            std::cout << "  listing bodies: " << error << "\n";
        engine.SetGameUiActive(true);
        int bodies = 0, searched = 0;
        std::stringstream ss(ids.empty() ? std::string() : ids[0]);
        std::string id;
        while (std::getline(ss, id, ','))
        {
            ++bodies;
            if (!engine.StartSearch((uint16_t)std::stoi(id)))
                continue;
            ++searched;
            ui::SearchPartner* body = engine.Search();
            std::vector<game::Item*> things = body->Items();
            float weight = 0.0f;
            std::string list;
            for (const game::Item* i : things)
            {
                weight += i->Weight();
                list += " " + i->section;
            }
            const bool window = engine.HasGameUi() && engine.GameUi().IsSearchShown();
            std::cout << "  body " << body->name << " (" << body->community << ", " << body->icon << "): " << things.size() << " things, " << weight << " kg, window "
                      << (window ? "open" : "not open") << ":" << list << "\n";
            if (!things.empty())
            {
                const std::string section = things[0]->section;
                const size_t had = actor.inventory.Count();
                body->Take(things[0]);
                const size_t afterTake = actor.inventory.Count(), left = body->Items().size();
                game::Item* mine = nullptr;
                for (game::Item* i : actor.inventory.All())
                    if (i->section == section)
                        mine = i;
                const bool gave = mine && body->Give(mine);
                std::cout << "    took " << section << ": the actor " << had << " -> " << afterTake << ", the body " << things.size() << " -> " << left << "; gave it back: "
                          << (gave ? "yes" : "no") << ", the actor " << actor.inventory.Count() << ", the body " << body->Items().size() << "\n";
            }
            engine.StopSearch();
        }
        engine.SetGameUiActive(false);
        std::cout << "== search: " << searched << " of " << bodies << " bodies on the level\n";
    }

    if (trade)
    {
        // Every living person who trades: what they offer and for how much, what they'd pay for
        // the actor's things, then one sale and one purchase through the trade window's own deal.
        std::vector<std::string> ids;
        engine.RunString(
            "local t = {} for id = 1, 65534 do local o = level.object_by_id(id) if o and IsStalker(o) and o:alive() then t[#t+1] = tostring(id) end end "
            "local a = alife() local me = a and a:actor() "
            "local ok, trader = pcall(function() return clsid.script_trader end) "
            "if me and ok then for id = 1, 65534 do local s = a:object(id) if s and s:clsid() == trader "
            "and game_graph():vertex(s.m_game_vertex_id):level_id() == game_graph():vertex(me.m_game_vertex_id):level_id() then t[#t+1] = tostring(id) end end end "
            "return table.concat(t, ',')",
            error, &ids);
        engine.SetGameUiActive(true);
        int people = 0, traders = 0;
        std::stringstream ss(ids.empty() ? std::string() : ids[0]);
        std::string id;
        while (std::getline(ss, id, ','))
        {
            ++people;
            const uint16_t pid = (uint16_t)std::stoi(id);
            if (!engine.StartTrade(pid))
                continue;
            ui::TradePartner* partner = engine.Trade();
            std::vector<game::Item*> stock = partner->Items();
            int buys = 0;
            game::Item* toSell = nullptr;
            for (game::Item* i : actor.inventory.All())
                if (partner->Buys(i) && partner->Price(i, true) > 0)
                {
                    ++buys;
                    if (!toSell && i->place == game::Place::Ruck)
                        toSell = i;
                }
            if (stock.empty() && buys == 0)
            {
                engine.StopTrade();
                continue;
            }
            ++traders;
            const bool window = engine.HasGameUi() && engine.GameUi().IsTradeShown();
            std::cout << "  trader " << partner->name << " (" << partner->community << "): money " << partner->Money() << ", " << stock.size() << " things for sale, carries "
                      << partner->Weight() << " of " << partner->MaxWeight() << " kg, buys " << buys << " of the actor's " << actor.inventory.Count() << " things, window "
                      << (window ? "open" : "not open") << "\n";
            std::string sample;
            for (size_t k = 0; k < stock.size() && k < 5; ++k)
                sample += " " + stock[k]->section + "=" + std::to_string(partner->Price(stock[k], false));
            if (!sample.empty())
                std::cout << "    asks:" << sample << "\n";
            if (toSell)
            {
                const std::string section = toSell->section;
                const int price = partner->Price(toSell, true), before = actor.money;
                const size_t had = actor.inventory.Count();
                partner->Perform({toSell}, {}, price, 0);
                std::cout << "    sold " << section << " for " << price << ": money " << before << " -> " << actor.money << ", things " << had << " -> " << actor.inventory.Count()
                          << ", theirs " << partner->Money() << "\n";
            }
            stock = partner->Items();
            game::Item* toBuy = nullptr;
            for (game::Item* i : stock)
                if (partner->Price(i, false) > 0 && partner->Price(i, false) <= actor.money && (!toBuy || partner->Price(i, false) < partner->Price(toBuy, false)))
                    toBuy = i;
            if (toBuy)
            {
                const std::string section = toBuy->section;
                const int price = partner->Price(toBuy, false), before = actor.money;
                const size_t had = actor.inventory.Count();
                partner->Perform({}, {toBuy}, 0, price);
                std::cout << "    bought " << section << " for " << price << ": money " << before << " -> " << actor.money << ", things " << had << " -> " << actor.inventory.Count()
                          << ", their stock " << stock.size() << " -> " << partner->Items().size() << "\n";
            }
            engine.StopTrade();
        }
        engine.SetGameUiActive(false);
        std::cout << "== trade: " << traders << " of " << people << " people on the level trade\n";
    }

    for (const std::string& item : upgradeItems)
    {
        const Ini* system = engine.SystemIni();
        if (!system)
            break;
        game::UpgradeManager manager(*system);
        const auto all = manager.UpgradesOf(item);
        std::cout << "== upgrades of " << item << ": scheme " << manager.Scheme(item) << ", " << all.size() << " upgrades\n";
        // Install whatever can be, round after round (every one made known, the scripts' preconditions left out).
        std::vector<std::string> installed;
        manager.InitInstall(item, installed);
        const size_t came = installed.size();
        for (const auto* u : all)
            manager.MakeKnown(u->id);
        for (bool more = true; more;)
        {
            more = false;
            for (const auto* u : all)
                more = manager.Install(item, installed, u->id) || more;
        }
        std::cout << "  comes with " << came << ", " << installed.size() << " installed in the end;";
        for (const char* line : {"cost", "inv_weight", "cam_dispersion", "fire_dispersion_base", "rpm", "ammo_mag_size"})
            if (system->LineExist(item, line))
                std::cout << " " << line << " " << manager.Value(item, {}, line) << " -> " << manager.Value(item, installed, line) << ";";
        std::cout << "\n";
    }

    for (const std::string& sequence : sequences)
    {
        // A sequence played to its end with no key pressed (items waiting for a key get Enter
        // after a minute), a tenth of a second a frame: its items as they change.
        uint32_t clock = 1000;
        if (!engine.StartTutorial(sequence))
        {
            std::cout << "== sequence " << sequence << ": not in game_tutorials.xml\n";
            continue;
        }
        size_t left = 0;
        uint32_t itemSince = clock;
        int items = 0, films = 0, keys = 0;
        std::string film;
        while (engine.HasActiveTutorial() && clock < 3600u * 1000u)
        {
            engine.UiFrame(clock);
            ui::Sequencer* s = engine.Tutorial();
            if (!s || !s->IsActive())
                break;
            if (s->ItemsLeft() != left)
            {
                left = s->ItemsLeft();
                itemSince = clock;
                ++items;
            }
            if (s->PlayingVideo() != film)
            {
                film = s->PlayingVideo();
                if (!film.empty())
                {
                    ++films;
                    std::cout << "  " << (clock - 1000) / 1000.0f << " s: film " << film << "\n";
                }
            }
            if (clock - itemSince > 60000u)
            {
                engine.TutorialKey(28); // DIK_RETURN
                itemSince = clock;
                ++keys;
            }
            clock += 100;
        }
        std::cout << "== sequence " << sequence << ": " << items << " items in " << (clock - 1000) / 1000.0f << " s, " << films << " films played, " << keys
                  << " keys pressed for items that waited\n";
    }

    // (--lua runs as during play: the game's UI is the one dialogs go to.)
    if (!lua.empty())
        engine.SetGameUiActive(true);
    for (const std::string& code : lua)
    {
        std::vector<std::string> results;
        const bool ok = engine.RunString(code, error, &results);
        std::cout << "lua> " << code << "\n";
        if (!ok)
            std::cout << "  error: " << error << "\n";
        for (const auto& r : results)
            std::cout << "  " << r << "\n";
    }

    {
        // The post-process effectors left playing (the scripts', or --lua's), half a second on.
        game::PostProcessInfo now;
        for (int i = 0; i < 15; ++i)
            now = engine.UpdatePostEffectors(dt / 1000.0f);
        std::cout << "== post-process: " << engine.PostEffectors().Count() << " effectors playing";
        if (!now.IsIdentity())
            std::cout << "; base " << now.colorBase[0] << " " << now.colorBase[1] << " " << now.colorBase[2] << ", add " << now.colorAdd[0] << " " << now.colorAdd[1] << " "
                      << now.colorAdd[2] << ", gray " << now.gray << ", blur " << now.blur << ", duality " << now.dualityH << " " << now.dualityV << ", noise "
                      << now.noiseIntensity;
        std::cout << "\n";
    }

    if (host.assumeSounds)
        std::cout << "== sounds assumed present: " << host.assumed << "\n";
    std::cout << "== script errors: " << host.errors << " (" << host.errorCounts.size() << " different), warnings: " << host.warnings << "\n";
    const auto& missing = engine.MissingApi();
    std::cout << "== engine functions asked for that aren't ported: " << missing.size() << "\n";
    for (const auto& m : missing)
        std::cout << "  missing " << m << "\n";
    return 0;
}
