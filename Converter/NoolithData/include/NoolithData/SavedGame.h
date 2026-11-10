#pragma once

// Saved games: Noolith's own format for now (JSON), named as the games name theirs ("<name>.scop" in
// Call of Pripyat, "<name>.sav" in Shadow of Chernobyl and Clear Sky), in a folder per game, so the
// games' own Load and Save dialogs list and show them (CSavedGameWrapper: level, game time, health).
// What's kept so far: the level, where the player stands and looks, the game's clock and difficulty,
// the player's inventory, money and condition. The A-Life objects and the scripts' own data (X-Ray's
// save packets) come later.

#include "NoolithData/Export.h"

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace noolith
{
struct SavedGame
{
    int version = 1;
    std::string game;  // "cop_original"
    std::string level; // "zaton"
    // The player, in Unreal space (cm, degrees): where the feet are and where the view looks.
    double position[3] = {0.0, 0.0, 0.0};
    double yaw = 0.0, pitch = 0.0;
    // The game's clock: X-Ray's game time (ms since 1 January of year 1) and the time of day (s).
    std::uint64_t gameTime = 0;
    double timeOfDay = 9.0 * 3600.0;
    std::string weather;    // the weather playing, if known
    int difficulty = 1;     // gd_novice .. gd_master
    double actorHealth = 1.0;
    std::string realTime;   // when it was saved, "2026-11-08 06:35:01"
    std::string actor;      // the player's inventory and condition (game::Actor::ToJson), a JSON object
    std::string world;      // the items in the levels (game::World::ToJson), a JSON object

    NOOLITH_DATA_API std::string ToJson() const;
    /** False if the text isn't a saved game (or one from a newer Noolith). */
    NOOLITH_DATA_API bool FromJson(const std::string& text);

    NOOLITH_DATA_API bool Write(const std::filesystem::path& file) const;
    NOOLITH_DATA_API bool Read(const std::filesystem::path& file);
};

/** A file in the saves folder as the load dialog lists it. */
struct SavedGameFile
{
    std::string name;      // with the extension: "zaton_1.scop"
    std::uint64_t size = 0;
    std::int64_t modified = 0; // seconds since 1970 (UTC)
};

/** The saved games' extension for a game ("cop_original" -> ".scop", others ".sav"). */
NOOLITH_DATA_API std::string SavedGameExtension(const std::string& game);
/** The files in a folder matching a mask ("*.scop", "name.dds", "*"), newest first. */
NOOLITH_DATA_API std::vector<SavedGameFile> ListSavedGames(const std::filesystem::path& folder, const std::string& mask);
/** The newest saved game's name (no extension) for an extension, or "". */
NOOLITH_DATA_API std::string LastSavedGame(const std::filesystem::path& folder, const std::string& extension);
} // namespace noolith
