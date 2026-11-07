#include "NoolithData/GameInstall.h"
#include "NoolithData/FileIo.h"
#include "NoolithData/Paths.h"

#include <algorithm>
#include <cctype>
#include <fstream>
#include <regex>
#include <set>
#include <sstream>
#include <system_error>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#endif

namespace fs = std::filesystem;

namespace noolith
{
namespace
{
bool Exists(const fs::path& p)
{
    std::error_code ec;
    return fs::exists(p, ec);
}

std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

[[maybe_unused]] std::string ReadText(const fs::path& p)
{
    std::ifstream f(p, std::ios::binary);
    std::stringstream ss;
    ss << f.rdbuf();
    return ss.str();
}

Store DetectStore(const fs::path& root)
{
    std::error_code ec;
    Store found = Store::Unknown;
    ForEachDirectoryEntry(root, false, [&](const fs::directory_entry& entry) {
        const std::string name = ToLower(PathToUtf8(entry.path().filename()));
        if (found != Store::Unknown)
            return;
        if (name.rfind("goggame-", 0) == 0 || name == "galaxyconfig.json")
            found = Store::Gog;
        else if (name == "steam_api.dll" || name == "steam_api64.dll" || name == "steam_appid.txt")
            found = Store::Steam;
        else if (name == ".egstore")
            found = Store::Epic;
    }, ec);
    if (found != Store::Unknown)
        return found;
    if (Exists(root / "bin" / "steam_api.dll"))
        return Store::Steam;
    // Steam installs live under ...\steamapps\common\<game>
    if (ToLower(PathToUtf8(root.parent_path().filename())) == "common" &&
        ToLower(PathToUtf8(root.parent_path().parent_path().filename())) == "steamapps")
        return Store::Steam;
    return Store::Unknown;
}
} // namespace

namespace
{
// "changes152to153.txt" -> "1.5.3": the newest version Anomaly's update notes reach.
std::string AnomalyVersion(const fs::path& root)
{
    std::string best;
    int bestNumber = -1;
    std::error_code ec;
    for (fs::directory_iterator it(root, ec), end; !ec && it != end; it.increment(ec))
    {
        const std::string name = PathToUtf8(it->path().filename());
        const auto to = name.find("to");
        if (name.rfind("changes", 0) != 0 || to == std::string::npos || name.size() < to + 2 + 3 + 4)
            continue;
        const std::string digits = name.substr(to + 2, 3);
        if (!std::all_of(digits.begin(), digits.end(), [](unsigned char c) { return std::isdigit(c); }))
            continue;
        const int number = std::stoi(digits);
        if (number > bestNumber)
        {
            bestNumber = number;
            best = std::string(1, digits[0]) + "." + digits[1] + "." + digits[2];
        }
    }
    return best;
}
} // namespace

std::optional<GameInstall> IdentifyInstall(const fs::path& rootIn)
{
    std::error_code ec;
    if (!fs::is_directory(rootIn, ec))
        return std::nullopt;
    const fs::path root = fs::weakly_canonical(rootIn, ec);

    GameInstall install;
    install.root = root;

    // Enhanced Editions: 64-bit xrEngine.exe in the root, with a per-game fsgame_<id>.ltx.
    if (Exists(root / "xrEngine.exe") || Exists(root / "fsgame_soc.ltx") || Exists(root / "fsgame_cs.ltx") ||
        Exists(root / "fsgame_cop.ltx"))
    {
        install.edition = Edition::Enhanced;
        if (Exists(root / "fsgame_soc.ltx"))
            install.game = Game::ShadowOfChernobyl;
        else if (Exists(root / "fsgame_cs.ltx"))
            install.game = Game::ClearSky;
        else if (Exists(root / "fsgame_cop.ltx"))
            install.game = Game::CallOfPripyat;
        else
            return std::nullopt;
        install.fsgame = root / ("fsgame_" + std::string(ToShortString(install.game)) + ".ltx");
        install.store = DetectStore(root);
        return install;
    }

    if (!Exists(root / "fsgame.ltx"))
        return std::nullopt;
    install.edition = Edition::Original;
    install.fsgame = root / "fsgame.ltx";

    // Anomaly: its launcher, or its engine builds in bin\ (AnomalyDX11.exe and the others). Its
    // version is the newest of the changes<from>to<to>.txt notes shipped in the root ("1.5.3").
    if (Exists(root / "AnomalyLauncher.exe") || Exists(root / "bin" / "AnomalyDX11.exe") ||
        Exists(root / "bin" / "AnomalyDX11AVX.exe") || Exists(root / "bin" / "AnomalyDX9.exe"))
    {
        install.game = Game::Anomaly;
        install.patch = AnomalyVersion(root);
        install.store = DetectStore(root);
        return install;
    }

    // SoC original: archives gamedata.db* in the root, XR_3DA.exe launcher.
    if (Exists(root / "bin" / "XR_3DA.exe") || Exists(root / "gamedata.db0"))
    {
        install.game = Game::ShadowOfChernobyl;
        if (Exists(root / "gamedata.dbd"))
            install.patch = "1.0006";
    }
    // CoP original: Stalker-COP.exe launcher or DX11 renderer; CS shipped without either.
    else if (Exists(root / "Stalker-COP.exe") || Exists(root / "bin" / "xrRender_R4.dll") ||
        Exists(root / "patches" / "xpatch_02.db") || Exists(root / "patches" / "xpatch_01.db"))
    {
        install.game = Game::CallOfPripyat;
        if (Exists(root / "patches" / "xpatch_02.db"))
            install.patch = "1.6.02";
    }
    else if (Exists(root / "resources" / "configs.db") || Exists(root / "bin" / "xrEngine.exe"))
    {
        install.game = Game::ClearSky;
        if (Exists(root / "patches" / "xpatch_10.db"))
            install.patch = "1.5.10";
    }
    else
    {
        return std::nullopt;
    }

    install.store = DetectStore(root);
    return install;
}

#ifdef _WIN32
namespace
{
std::wstring RegString(HKEY key, const wchar_t* subKey, const wchar_t* value)
{
    DWORD size = 0;
    if (RegGetValueW(key, subKey, value, RRF_RT_REG_SZ, nullptr, nullptr, &size) != ERROR_SUCCESS || size == 0)
        return {};
    std::wstring s(size / sizeof(wchar_t), L'\0');
    if (RegGetValueW(key, subKey, value, RRF_RT_REG_SZ, nullptr, s.data(), &size) != ERROR_SUCCESS)
        return {};
    s.resize(wcsnlen(s.c_str(), s.size()));
    return s;
}

void AddCandidate(std::vector<fs::path>& out, const fs::path& p)
{
    if (!p.empty())
        out.push_back(p);
}

// GOG Galaxy: HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>\path
void FindGog(std::vector<fs::path>& out)
{
    const wchar_t* roots[] = {L"SOFTWARE\\WOW6432Node\\GOG.com\\Games", L"SOFTWARE\\GOG.com\\Games"};
    for (const wchar_t* root : roots)
    {
        HKEY games;
        if (RegOpenKeyExW(HKEY_LOCAL_MACHINE, root, 0, KEY_READ, &games) != ERROR_SUCCESS)
            continue;
        wchar_t name[256];
        for (DWORD i = 0;; ++i)
        {
            DWORD len = 256;
            if (RegEnumKeyExW(games, i, name, &len, nullptr, nullptr, nullptr, nullptr) != ERROR_SUCCESS)
                break;
            AddCandidate(out, RegString(games, name, L"path"));
        }
        RegCloseKey(games);
    }
}

// Steam: every library in libraryfolders.vdf, every folder under steamapps\common.
void FindSteam(std::vector<fs::path>& out)
{
    fs::path steam = RegString(HKEY_CURRENT_USER, L"Software\\Valve\\Steam", L"SteamPath");
    if (steam.empty())
        steam = RegString(HKEY_LOCAL_MACHINE, L"SOFTWARE\\WOW6432Node\\Valve\\Steam", L"InstallPath");
    if (steam.empty())
        return;

    std::vector<fs::path> libraries{steam};
    const std::string vdf = ReadText(steam / "steamapps" / "libraryfolders.vdf");
    const std::regex pathRe("\"path\"\\s*\"([^\"]+)\"");
    for (std::sregex_iterator it(vdf.begin(), vdf.end(), pathRe), end; it != end; ++it)
    {
        std::string p = (*it)[1].str();
        // VDF escapes backslashes
        for (std::size_t pos = 0; (pos = p.find("\\\\", pos)) != std::string::npos; ++pos)
            p.erase(pos, 1);
        libraries.push_back(PathFromUtf8(p));
    }

    std::error_code ec;
    for (const auto& lib : libraries)
        ForEachDirectoryEntry(lib / "steamapps" / "common", false, [&](const fs::directory_entry& entry) {
            std::error_code dirEc;
            if (entry.is_directory(dirEc))
                AddCandidate(out, entry.path());
        }, ec);
}

// Epic: %ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item (JSON with InstallLocation).
void FindEpic(std::vector<fs::path>& out)
{
    wchar_t programData[MAX_PATH];
    if (!GetEnvironmentVariableW(L"ProgramData", programData, MAX_PATH))
        return;
    const fs::path manifests = fs::path(programData) / "Epic" / "EpicGamesLauncher" / "Data" / "Manifests";
    const std::regex locRe("\"InstallLocation\"\\s*:\\s*\"([^\"]+)\"");
    std::error_code ec;
    ForEachDirectoryEntry(manifests, false, [&](const fs::directory_entry& entry) {
        if (ToLower(PathToUtf8(entry.path().extension())) != ".item")
            return;
        const std::string json = ReadText(entry.path());
        std::smatch m;
        if (std::regex_search(json, m, locRe))
        {
            std::string p = m[1].str();
            for (std::size_t pos = 0; (pos = p.find("\\\\", pos)) != std::string::npos; ++pos)
                p.erase(pos, 1);
            AddCandidate(out, PathFromUtf8(p));
        }
    }, ec);
}
} // namespace
#endif

std::vector<GameInstall> FindInstalls()
{
    std::vector<GameInstall> result;
#ifdef _WIN32
    struct Source
    {
        Store store;
        void (*find)(std::vector<fs::path>&);
    };
    const Source sources[] = {{Store::Gog, FindGog}, {Store::Steam, FindSteam}, {Store::Epic, FindEpic}};

    std::set<std::string> seen;
    for (const Source& source : sources)
    {
        std::vector<fs::path> candidates;
        source.find(candidates);
        for (const auto& candidate : candidates)
        {
            auto install = IdentifyInstall(candidate);
            if (!install)
                continue;
            const std::string key = ToLower(PathToUtf8(install->root));
            if (!seen.insert(key).second)
                continue;
            install->store = source.store;
            result.push_back(*install);
        }
    }
#endif
    return result;
}

const char* ToString(Game game)
{
    switch (game)
    {
    case Game::ShadowOfChernobyl: return "Shadow of Chernobyl";
    case Game::ClearSky: return "Clear Sky";
    case Game::CallOfPripyat: return "Call of Pripyat";
    case Game::Anomaly: return "Anomaly";
    }
    return "?";
}

const char* ToShortString(Game game)
{
    switch (game)
    {
    case Game::ShadowOfChernobyl: return "soc";
    case Game::ClearSky: return "cs";
    case Game::CallOfPripyat: return "cop";
    case Game::Anomaly: return "anomaly";
    }
    return "?";
}

std::string InstallName(const GameInstall& install)
{
    // Anomaly has one edition; the games have their 2007-2010 originals and the 2025 Enhanced Editions.
    if (install.game == Game::Anomaly)
        return ToShortString(install.game);
    return std::string(ToShortString(install.game)) + (install.edition == Edition::Enhanced ? "_ee" : "_original");
}

const char* ToString(Edition edition) { return edition == Edition::Enhanced ? "Enhanced Edition" : "Original"; }

const char* ToString(Store store)
{
    switch (store)
    {
    case Store::Gog: return "GOG";
    case Store::Steam: return "Steam";
    case Store::Epic: return "Epic";
    case Store::Unknown: return "unknown";
    }
    return "?";
}
} // namespace noolith
