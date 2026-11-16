// The script harness over the C interface: what noolith-script-harness does, through noolith.h
// alone, with the same words, so the two outputs can be compared line for line (the timings
// in parentheses aside).
//
//   harness <converted game folder> <level> [seconds] [--assume-sounds] [--quiet]
//           [--seed number] [--stub-marshal] [--new-game-lua code]... [--lua code]...
#include "noolith.h"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <sstream>
#include <string>
#include <vector>
#include <chrono>

namespace
{
// Game text as the Rust harness prints it: each byte a character, written as UTF-8.
std::string Shown(const char* data, size_t size)
{
    std::string out;
    for (size_t i = 0; i < size; ++i)
    {
        const unsigned char c = static_cast<unsigned char>(data[i]);
        if (c < 0x80)
        {
            out += static_cast<char>(c);
        }
        else
        {
            out += static_cast<char>(0xC0 | (c >> 6));
            out += static_cast<char>(0x80 | (c & 0x3F));
        }
    }
    return out;
}
std::string Shown(NoolithStr s) { return Shown(s.data, s.size); }
std::string Raw(NoolithStr s) { return std::string(s.data ? s.data : "", s.size); }

// A number as C++'s stream writes a double.
std::string G(double value)
{
    std::ostringstream out;
    out << value;
    return out.str();
}

std::string Error() { return Shown(noolith_last_error()); }

struct Harness
{
    bool quiet = false;
    uint32_t clock = 0;
    float timeOfDay = 9.0f * 3600.0f;
    int errors = 0;
    int warnings = 0;
    std::map<std::string, int> seen;
};

// The first 160 bytes of the text as the Rust harness counts them (its UTF-8), cut at a
// character.
std::string KeyOf(NoolithStr text)
{
    size_t length = 0;
    size_t end = 0;
    while (end < text.size)
    {
        const size_t width = static_cast<unsigned char>(text.data[end]) < 0x80 ? 1 : 2;
        if (length + width > 160)
        {
            break;
        }
        length += width;
        ++end;
    }
    return std::string(text.data, end);
}

void Log(void* user, int32_t level, NoolithStr text)
{
    Harness& h = *static_cast<Harness*>(user);
    if (level == NOOLITH_LOG_ERROR)
    {
        ++h.errors;
        if (++h.seen[KeyOf(text)] == 1)
        {
            std::printf("ERROR %s\n", Shown(text).c_str());
        }
    }
    else if (level == NOOLITH_LOG_WARNING)
    {
        ++h.warnings;
        if (++h.seen["W " + KeyOf(text)] == 1 && !h.quiet)
        {
            std::printf("warn  %s\n", Shown(text).c_str());
        }
    }
    else if (level == NOOLITH_LOG_INFO && !h.quiet)
    {
        std::printf("      %s\n", Shown(text).c_str());
    }
}

uint32_t TimeGlobal(void* user) { return static_cast<Harness*>(user)->clock; }

uint64_t GameTime(void* user)
{
    const Harness& h = *static_cast<Harness*>(user);
    return noolith_xray_generate_time(2012, 6, 1, 0, 0, 0, 0) + static_cast<uint64_t>(static_cast<double>(h.timeOfDay) * 1000.0);
}

void Collect(void* user, NoolithStr text) { static_cast<std::vector<std::string>*>(user)->push_back(Raw(text)); }

bool Run(NoolithEngine* engine, const std::string& code, std::vector<std::string>& results, std::string& error)
{
    results.clear();
    if (!noolith_engine_run_string(engine, noolith_str(code), Collect, &results))
    {
        error = Error();
        return false;
    }
    return true;
}

void RunLua(NoolithEngine* engine, const std::string& code)
{
    std::vector<std::string> results;
    std::string error;
    const bool ok = Run(engine, code, results, error);
    std::printf("lua> %s\n", code.c_str());
    if (ok)
    {
        for (const std::string& r : results)
        {
            std::printf("  %s\n", Shown(r.data(), r.size()).c_str());
        }
    }
    else
    {
        std::printf("  error: %s\n", error.c_str());
    }
}

struct Switches
{
    int online = 0;
    int offline = 0;
};

void CountSwitch(void* user, const NoolithALifeSwitch* change)
{
    Switches& s = *static_cast<Switches*>(user);
    (change->online ? s.online : s.offline)++;
}

void PrintTask(void*, NoolithStr id, int32_t state) { std::printf(" %s(%d)", Shown(id).c_str(), state); }

void PrintNews(void*, NoolithStr caption, NoolithStr text)
{
    std::printf(" [%s: %s]", Shown(caption).c_str(), Shown(text.data, text.size < 40 ? text.size : 40).c_str());
}

void PrintMissing(void*, NoolithStr name) { std::printf("  missing %s\n", Shown(name).c_str()); }
} // namespace

int main(int argc, char** argv)
{
    if (argc < 3)
    {
        std::fprintf(stderr, "harness <converted game folder> <level> [seconds] [--assume-sounds] [--quiet] [--seed number] [--stub-marshal] [--new-game-lua code]... [--lua code]...\n");
        return 2;
    }
    const std::string dataDir = argv[1];
    const std::string level = argv[2];
    const double seconds = argc > 3 && argv[3][0] != '-' ? std::atof(argv[3]) : 10.0;
    Harness h;
    bool assumeSounds = false, stubMarshal = false;
    std::vector<std::string> lua, newGameLua;
    std::string seed;
    bool hasSeed = false;
    for (int i = 3; i < argc; ++i)
    {
        const std::string a = argv[i];
        if (a == "--assume-sounds") assumeSounds = true;
        else if (a == "--quiet") h.quiet = true;
        else if (a == "--stub-marshal") stubMarshal = true;
        else if (a == "--lua" && i + 1 < argc) lua.push_back(argv[++i]);
        else if (a == "--new-game-lua" && i + 1 < argc) newGameLua.push_back(argv[++i]);
        else if (a == "--seed" && i + 1 < argc) { seed = argv[++i]; hasSeed = true; }
    }
    const auto startedAt = std::chrono::steady_clock::now();
    const auto elapsed = [&] { return G(std::chrono::duration<double>(std::chrono::steady_clock::now() - startedAt).count()); };

    NoolithScriptHost host = {};
    host.user = &h;
    host.log = Log;
    host.time_global = TimeGlobal;
    host.game_time = GameTime;
    NoolithEngine* engine = noolith_engine_new(noolith_str(dataDir), &host, assumeSounds ? NOOLITH_ENGINE_ASSUME_SOUNDS : 0);
    if (!engine)
    {
        std::printf("no engine: %s\n", Error().c_str());
        return 1;
    }
    std::vector<std::string> results;
    std::string error;
    if (stubMarshal)
    {
        // Anomaly's engine has marshal built in; for checking the rest, a stand-in that only fails when used.
        Run(engine, "package.preload.marshal = function() local function no() error('marshal is not ported') end return {encode = no, decode = no} end", results, error);
    }
    const bool started = noolith_engine_start(engine);
    std::printf("== start: %s (%s s)\n", started ? "ok" : "with errors", elapsed().c_str());
    noolith_engine_new_game_actor(engine);
    noolith_engine_set_level_name(engine, noolith_str(level));
    if (hasSeed && !Run(engine, "math.randomseed(" + std::to_string(std::strtoul(seed.c_str(), nullptr, 10)) + ")", results, error))
    {
        std::printf("--seed: %s\n", error.c_str());
    }
    const bool game = noolith_engine_start_game(engine);
    const std::string gameError = game ? std::string() : Error();
    std::printf("== new game: %s (%s s)\n", game ? "ok" : ("failed: " + gameError).c_str(), elapsed().c_str());
    for (const std::string& code : newGameLua)
    {
        RunLua(engine, code);
    }

    // The actor where the game puts it.
    float position[3] = {0.0f, 0.0f, 0.0f};
    const float direction[3] = {0.0f, 0.0f, 1.0f};
    if (Run(engine, "local a = alife():actor() local p = a.position return p.x, p.y, p.z", results, error))
    {
        if (results.size() == 3)
        {
            for (int k = 0; k < 3; ++k)
            {
                position[k] = static_cast<float>(std::atof(results[k].c_str()));
            }
        }
        else
        {
            std::printf("actor position: \n");
        }
    }
    else
    {
        std::printf("actor position: %s\n", error.c_str());
    }
    std::printf("== actor at %s %s %s\n", G(position[0]).c_str(), G(position[1]).c_str(), G(position[2]).c_str());
    NoolithObjectSpawn spawn = {};
    spawn.id = 0;
    spawn.name = noolith_str("actor");
    spawn.section = noolith_str("actor");
    spawn.clsid = -1;
    std::memcpy(spawn.position, position, sizeof position);
    std::memcpy(spawn.direction, direction, sizeof direction);
    const bool actorObject = noolith_engine_spawn_object(engine, &spawn);
    std::printf("== actor object: %s\n", actorObject ? "made" : "refused");

    const uint32_t dt = 33;
    const int frames = static_cast<int>(seconds * 1000.0 / static_cast<double>(dt));
    Switches switches;
    for (int f = 0; f < frames; ++f)
    {
        h.clock += dt;
        h.timeOfDay += static_cast<float>(dt) / 1000.0f * 10.0f;
        if (actorObject)
        {
            noolith_engine_update_object(engine, 0, dt, position, direction);
        }
        noolith_engine_update_alife(engine, dt);
        noolith_engine_update_post_effectors(engine, static_cast<float>(dt) / 1000.0f, nullptr);
        noolith_engine_take_alife_switches(engine, CountSwitch, &switches);
    }
    std::printf("== %d frames (%s s of game), %d came online, %d went offline (%s s)\n", frames, G(seconds).c_str(), switches.online, switches.offline, elapsed().c_str());
    std::printf("== %s\n", Shown(noolith_engine_describe_alife(engine)).c_str());

    std::printf("== tasks:");
    noolith_engine_each_task(engine, PrintTask, nullptr);
    std::printf("\n== news: %zu", noolith_engine_each_news(engine, nullptr, nullptr));
    noolith_engine_each_news(engine, PrintNews, nullptr);
    std::printf("\n");

    // (--lua runs as during play: the game's UI is the one dialogs go to.)
    if (!lua.empty())
    {
        noolith_engine_set_game_ui_active(engine, true);
    }
    for (const std::string& code : lua)
    {
        RunLua(engine, code);
    }

    // The post-process effectors left playing, half a second on.
    NoolithPostProcess now = {};
    for (int k = 0; k < 15; ++k)
    {
        noolith_engine_update_post_effectors(engine, static_cast<float>(dt) / 1000.0f, &now);
    }
    std::printf("== post-process: %zu effectors playing", noolith_engine_post_effectors_playing(engine));
    if (!now.identity)
    {
        std::printf("; base %s %s %s, add %s %s %s, gray %s, blur %s, duality %s %s, noise %s", G(now.color_base[0]).c_str(), G(now.color_base[1]).c_str(), G(now.color_base[2]).c_str(),
            G(now.color_add[0]).c_str(), G(now.color_add[1]).c_str(), G(now.color_add[2]).c_str(), G(now.gray).c_str(), G(now.blur).c_str(), G(now.duality_h).c_str(), G(now.duality_v).c_str(),
            G(now.noise_intensity).c_str());
    }
    std::printf("\n");

    if (assumeSounds)
    {
        std::printf("== sounds assumed present: %u\n", noolith_engine_sounds_assumed(engine));
    }
    std::printf("== script errors: %d (%zu different), warnings: %d\n", h.errors, h.seen.size(), h.warnings);
    std::printf("== engine functions asked for that aren't ported: %zu\n", noolith_engine_each_missing_api(engine, nullptr, nullptr));
    noolith_engine_each_missing_api(engine, PrintMissing, nullptr);
    std::fflush(stdout);
    noolith_engine_free(engine);
    return 0;
}
