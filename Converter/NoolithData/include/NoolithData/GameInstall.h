#pragma once

#include "NoolithData/Export.h"

// Finding and identifying S.T.A.L.K.E.R. installs (any store, any edition), and S.T.A.L.K.E.R.
// Anomaly, the standalone game built on Call of Pripyat's engine and data formats.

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
    CallOfPripyat,
    Anomaly // S.T.A.L.K.E.R. Anomaly (X-Ray Monolith engine): Call of Pripyat's formats, all three games' levels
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
    std::string patch; // e.g. "1.6.02" (Anomaly: "1.5.3") when it can be determined from the files, else empty
    std::filesystem::path fsgame; // the install's fsgame.ltx (fsgame_<game>.ltx in the Enhanced Editions)
};

// Identifies the game and edition from the files in a folder. Returns nothing if it isn't a
// recognised S.T.A.L.K.E.R. install. Store is set from store-specific files when present.
NOOLITH_DATA_API std::optional<GameInstall> IdentifyInstall(const std::filesystem::path& root);

// Finds installs through GOG Galaxy, Steam and the Epic Games Launcher. Windows only;
// returns an empty list elsewhere. Duplicate folders are removed.
NOOLITH_DATA_API std::vector<GameInstall> FindInstalls();

NOOLITH_DATA_API const char* ToString(Game game);
NOOLITH_DATA_API const char* ToShortString(Game game); // "soc", "cs", "cop", "anomaly"
// The install's converted data folder name: "soc_original", "cop_ee", ..., "anomaly".
NOOLITH_DATA_API std::string InstallName(const GameInstall& install);
NOOLITH_DATA_API const char* ToString(Edition edition);
NOOLITH_DATA_API const char* ToString(Store store);
} // namespace noolith
