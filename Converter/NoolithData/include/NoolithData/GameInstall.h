#pragma once

// Finding and identifying S.T.A.L.K.E.R. installs (any store, any edition).

#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace noolith
{
enum class Game
{
    ShadowOfChernobyl,
    ClearSky,
    CallOfPripyat
};

enum class Edition
{
    Original,  // 2007-2010 releases at their final patches
    Enhanced   // 2025 Enhanced Editions / Legends of the Zone Trilogy
};

enum class Store
{
    Unknown,
    Gog,
    Steam,
    Epic
};

struct GameInstall
{
    std::filesystem::path root;
    Game game = Game::CallOfPripyat;
    Edition edition = Edition::Original;
    Store store = Store::Unknown;
    std::string patch; // e.g. "1.6.02" when it can be determined from the files, else empty
};

// Identifies the game and edition from the files in a folder. Returns nothing if it isn't a
// recognised S.T.A.L.K.E.R. install. Store is set from store-specific files when present.
std::optional<GameInstall> IdentifyInstall(const std::filesystem::path& root);

// Finds installs through GOG Galaxy, Steam and the Epic Games Launcher. Windows only;
// returns an empty list elsewhere. Duplicate folders are removed.
std::vector<GameInstall> FindInstalls();

const char* ToString(Game game);
const char* ToShortString(Game game); // "soc", "cs", "cop"
const char* ToString(Edition edition);
const char* ToString(Store store);
} // namespace noolith
