// The scripts' profiler: LuaJIT's sampling profiler (luaJIT_profile_start, as `luajit -jp` uses it).
// Each sample's call stack is counted as it comes (in the VM, between instructions), then summed
// per function and per line when the profile stops.

#include "LuaInclude.h"
#include "ScriptCore.h"

#include <algorithm>
#include <cstdio>
#include <set>
#include <vector>

namespace noolith::script
{
namespace
{
std::string Percent(int part, int whole)
{
    char text[16];
    std::snprintf(text, sizeof(text), "%5.1f%%", whole > 0 ? 100.0 * part / whole : 0.0);
    return text;
}

// The entries with the most samples, as lines "  12.3%   456  name".
std::string Top(const std::map<std::string, int>& counts, int total, size_t top)
{
    std::vector<std::pair<std::string, int>> sorted(counts.begin(), counts.end());
    std::sort(sorted.begin(), sorted.end(), [](const auto& a, const auto& b) { return a.second > b.second; });
    std::string text;
    for (size_t i = 0; i < sorted.size() && i < top; ++i)
    {
        char count[16];
        std::snprintf(count, sizeof(count), "%6d", sorted[i].second);
        text += "  " + Percent(sorted[i].second, total) + " " + count + "  " + sorted[i].first + "\n";
    }
    return text;
}

std::vector<std::string> Frames(const std::string& stack)
{
    std::vector<std::string> frames;
    size_t start = 0;
    while (start <= stack.size())
    {
        const size_t end = stack.find(';', start);
        frames.push_back(stack.substr(start, end == std::string::npos ? std::string::npos : end - start));
        if (end == std::string::npos)
            break;
        start = end + 1;
    }
    return frames;
}
} // namespace

void Engine::ProfileSample(void* data, lua_State* state, int samples, int vmstate)
{
    Engine* self = static_cast<Engine*>(data);
    if (self->profileDropping)
        return;
    // The Lua functions, root first ('F': module:name, or module:line when it has no name).
    size_t length = 0;
    const char* text = luaJIT_profile_dumpstack(state, "F;", -64, &length);
    std::string stack(text ? text : "", text ? length : 0);
    while (!stack.empty() && stack.back() == ';')
        stack.pop_back();
    // Time spent beyond the Lua function itself: in C (the engine's functions, luabind), the
    // garbage collector or the JIT compiler.
    const char* beyond = vmstate == 'C' ? "[C]" : vmstate == 'G' ? "[GC]" : vmstate == 'J' ? "[JIT compiler]" : nullptr;
    if (beyond)
        stack += (stack.empty() ? "" : ";") + std::string(beyond);
    if (stack.empty())
        stack = "[no Lua]";
    self->profileStacks[stack] += samples;

    const char* line = luaJIT_profile_dumpstack(state, "l", 1, &length);
    self->profileLines[line && length ? std::string(line, length) : std::string("[no Lua]")] += samples;
    self->profileStates[static_cast<char>(vmstate)] += samples;
}

void Engine::StartProfile(int intervalMs)
{
    if (!L || profiling)
        return;
    profileStacks.clear();
    profileLines.clear();
    profileStates.clear();
    char mode[16];
    std::snprintf(mode, sizeof(mode), "li%d", std::max(1, intervalMs)); // line-level, every intervalMs
    luaJIT_profile_start(L, mode, &Engine::ProfileSample, this);
    profiling = true;
}

void Engine::DropProfileGap()
{
    if (!L || !profiling)
        return;
    // Any Lua instruction delivers the pending samples to ProfileSample, which drops them now.
    profileDropping = true;
    if (luaL_loadstring(L, "return") == 0)
        lua_pcall(L, 0, 0, 0);
    else
        lua_pop(L, 1);
    profileDropping = false;
}

Engine::ProfileReport Engine::StopProfile(size_t top)
{
    ProfileReport report;
    if (!L || !profiling)
        return report;
    luaJIT_profile_stop(L);
    profiling = false;

    std::map<std::string, int> self, total;
    for (const auto& [stack, count] : profileStacks)
    {
        report.samples += count;
        report.folded += stack + " " + std::to_string(count) + "\n";
        const std::vector<std::string> frames = Frames(stack);
        if (!frames.empty())
            self[frames.back()] += count;
        // Each function once per stack, however often it recurses.
        for (const std::string& frame : std::set<std::string>(frames.begin(), frames.end()))
            total[frame] += count;
    }

    const int n = report.samples;
    std::string states;
    const std::pair<char, const char*> names[] = {
        {'N', "compiled Lua"}, {'I', "interpreted Lua"}, {'C', "C (engine functions, luabind)"}, {'G', "garbage collector"}, {'J', "JIT compiler"}};
    for (const auto& [state, name] : names)
    {
        const auto it = profileStates.find(state);
        if (it != profileStates.end())
            states += std::string(states.empty() ? "" : ", ") + name + " " + Percent(it->second, n);
    }
    report.summary = std::to_string(n) + " samples: " + states + "\n" +
        "Functions by their own samples (C and the garbage collector apart):\n" + Top(self, n, top) +
        "Functions by samples with what they call:\n" + Top(total, n, top) +
        "Lines (the Lua line running, or calling into C):\n" + Top(profileLines, n, top);
    profileStacks.clear();
    profileLines.clear();
    profileStates.clear();
    return report;
}
} // namespace noolith::script
