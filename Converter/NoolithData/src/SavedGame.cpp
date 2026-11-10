#include "NoolithData/SavedGame.h"

#include "NoolithData/FileIo.h"
#include "NoolithData/Json.h"
#include "NoolithData/Paths.h"
#include "NoolithData/Text.h"
#include "NoolithData/VirtualFileSystem.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <sstream>

namespace noolith
{
namespace fs = std::filesystem;

std::string SavedGame::ToJson() const
{
    std::ostringstream o;
    o.precision(17);
    o << "{\n";
    o << "  \"noolithSave\": " << version << ",\n";
    o << "  \"game\": \"" << JsonEscape(game) << "\",\n";
    o << "  \"level\": \"" << JsonEscape(level) << "\",\n";
    o << "  \"position\": [" << position[0] << ", " << position[1] << ", " << position[2] << "],\n";
    o << "  \"yaw\": " << yaw << ",\n";
    o << "  \"pitch\": " << pitch << ",\n";
    o << "  \"gameTime\": " << gameTime << ",\n";
    o << "  \"timeOfDay\": " << timeOfDay << ",\n";
    o << "  \"weather\": \"" << JsonEscape(weather) << "\",\n";
    o << "  \"difficulty\": " << difficulty << ",\n";
    o << "  \"actorHealth\": " << actorHealth << ",\n";
    o << "  \"realTime\": \"" << JsonEscape(realTime) << "\"" << (actor.empty() && world.empty() ? "\n" : ",\n");
    if (!actor.empty())
        o << "  \"actor\": " << actor << (world.empty() ? "\n" : ",\n");
    if (!world.empty())
        o << "  \"world\": " << world << "\n";
    o << "}\n";
    return o.str();
}

bool SavedGame::FromJson(const std::string& text)
{
    const std::optional<JsonValue> root = ParseJson(text);
    if (!root || root->type != JsonValue::Type::Object)
        return false;
    const int v = static_cast<int>(root->NumberOr("noolithSave", 0));
    if (v < 1 || v > 1)
        return false;
    version = v;
    game = root->StringOr("game");
    level = root->StringOr("level");
    if (const JsonValue* p = root->Find("position"); p && p->type == JsonValue::Type::Array && p->array.size() == 3)
        for (int i = 0; i < 3; ++i)
            position[i] = p->array[static_cast<std::size_t>(i)].number;
    yaw = root->NumberOr("yaw");
    pitch = root->NumberOr("pitch");
    // Game time is a 64-bit count of ms: a double holds it exactly up to 2^53 (285,000 years).
    gameTime = static_cast<std::uint64_t>(root->NumberOr("gameTime"));
    timeOfDay = root->NumberOr("timeOfDay", 9.0 * 3600.0);
    weather = root->StringOr("weather");
    difficulty = static_cast<int>(root->NumberOr("difficulty", 1));
    actorHealth = root->NumberOr("actorHealth", 1.0);
    realTime = root->StringOr("realTime");
    // The actor's object as it was written (its text, for game::Actor::FromJson).
    actor.clear();
    if (const JsonValue* a = root->Find("actor"); a && a->type == JsonValue::Type::Object && a->end > a->begin && a->end <= text.size())
        actor = text.substr(a->begin, a->end - a->begin);
    world.clear();
    if (const JsonValue* w = root->Find("world"); w && w->type == JsonValue::Type::Object && w->end > w->begin && w->end <= text.size())
        world = text.substr(w->begin, w->end - w->begin);
    return !level.empty();
}

bool SavedGame::Write(const fs::path& file) const
{
    try
    {
        std::error_code ec;
        fs::create_directories(file.parent_path(), ec);
        const std::string text = ToJson();
        WriteFileAtomic(file, text.data(), text.size());
        return true;
    }
    catch (const std::exception&)
    {
        return false;
    }
}

bool SavedGame::Read(const fs::path& file)
{
    std::ifstream in(file, std::ios::binary);
    if (!in)
        return false;
    std::ostringstream text;
    text << in.rdbuf();
    return FromJson(text.str());
}

std::string SavedGameExtension(const std::string& game)
{
    return game.rfind("cop", 0) == 0 || game.rfind("anomaly", 0) == 0 ? ".scop" : ".sav";
}

std::vector<SavedGameFile> ListSavedGames(const fs::path& folder, const std::string& mask)
{
    std::vector<SavedGameFile> files;
    std::error_code ec;
    for (fs::directory_iterator it(folder, ec), end; !ec && it != end; it.increment(ec))
    {
        std::error_code fileEc;
        if (!it->is_regular_file(fileEc))
            continue;
        const std::string name = PathToUtf8(it->path().filename());
        if (!mask.empty() && mask != "*" && !WildcardMatch(mask, name))
            continue;
        SavedGameFile f;
        f.name = name;
        f.size = static_cast<std::uint64_t>(it->file_size(fileEc));
        const auto written = it->last_write_time(fileEc);
        if (!fileEc)
        {
            // file_time_type's clock to system_clock (C++17 has no clock_cast).
            const auto system = std::chrono::time_point_cast<std::chrono::seconds>(
                written - fs::file_time_type::clock::now() + std::chrono::system_clock::now());
            f.modified = static_cast<std::int64_t>(std::chrono::duration_cast<std::chrono::seconds>(system.time_since_epoch()).count());
        }
        files.push_back(std::move(f));
    }
    std::sort(files.begin(), files.end(), [](const SavedGameFile& a, const SavedGameFile& b) {
        return a.modified != b.modified ? a.modified > b.modified : a.name < b.name;
    });
    return files;
}

std::string LastSavedGame(const fs::path& folder, const std::string& extension)
{
    const std::vector<SavedGameFile> files = ListSavedGames(folder, "*" + extension);
    if (files.empty())
        return std::string();
    return files.front().name.substr(0, files.front().name.size() - extension.size());
}
} // namespace noolith
