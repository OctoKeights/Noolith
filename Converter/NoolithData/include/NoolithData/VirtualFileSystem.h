#pragma once

#include "NoolithData/Export.h"

// The game's view of its data: every auto-loaded archive in an install, mounted in X-Ray's
// order so that later archives (patches) override earlier ones, plus loose files in gamedata\.

#include "NoolithData/Archive.h"
#include "NoolithData/GameInstall.h"

#include <filesystem>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <vector>

namespace noolith
{
struct VfsFile
{
    std::string path;                 // lower-case, '\' separators, relative to gamedata\ (e.g. "levels\zaton\level.geom")
    const Archive* archive = nullptr; // nullptr for loose files
    const ArchiveEntry* entry = nullptr;
    std::filesystem::path loosePath;  // set for loose files
    std::uint64_t size = 0;
};

class VirtualFileSystem
{
public:
    // Mounts every archive of the install. Archives that fail to open are skipped and reported
    // in Warnings(). Throws only if nothing at all can be mounted.
    NOOLITH_DATA_API explicit VirtualFileSystem(const GameInstall& install);

    const GameInstall& Install() const { return m_install; }
    const std::vector<std::unique_ptr<Archive>>& Archives() const { return m_archives; }
    const std::vector<std::string>& Warnings() const { return m_warnings; }

    // Resolved files, sorted by path. Directories are not included.
    const std::map<std::string, VfsFile>& Files() const { return m_files; }

    NOOLITH_DATA_API const VfsFile* Find(std::string path) const;
    // Reads a file (thread-safe). An archived file whose CRC doesn't match is still returned, as
    // the game uses it too: crcMatches (if given) says whether it matched; without it the file is
    // remembered in CrcMismatches().
    NOOLITH_DATA_API Bytes Read(const VfsFile& file, bool* crcMatches = nullptr) const;
    // Game paths of the archived files read so far whose CRC didn't match, sorted.
    NOOLITH_DATA_API std::vector<std::string> CrcMismatches() const;

    // Archives in mount order, for an install. Public so tools can list archives the same way.
    // The order is fsgame.ltx's, as CLocatorAPI registers them: each path alias in file order,
    // its folder searched (with its subfolders if the line says so) for .db*/.xdb* archives, a
    // later registration of a file replacing an earlier one. Installs without a readable
    // fsgame.ltx use the three games' usual folders.
    NOOLITH_DATA_API static std::vector<std::filesystem::path> ArchivesInMountOrder(const GameInstall& install);
    // The install's gamedata folder ($game_data$ in fsgame.ltx), whose loose files override archives.
    NOOLITH_DATA_API static std::filesystem::path GameDataFolder(const GameInstall& install);
    // A fingerprint of what the install's data is made from, without opening any archive: the
    // size and modification time of fsgame.ltx, of each archive in mount order and of every loose
    // file under gamedata\ (16 hex digits). A patch, a mod or an edited loose file changes it.
    // Empty if the install can't be listed.
    NOOLITH_DATA_API static std::string SourceFingerprint(const GameInstall& install);

private:
    GameInstall m_install;
    std::vector<std::unique_ptr<Archive>> m_archives;
    std::map<std::string, VfsFile> m_files;
    std::vector<std::string> m_warnings;
    mutable std::mutex m_crcMutex;
    mutable std::set<std::string> m_crcMismatches;
};

// Lower-cases and converts '/' to '\'.
NOOLITH_DATA_API std::string NormalizeGamePath(std::string path);

// Case-insensitive wildcard match supporting '*' and '?'. '*' also matches '\'.
NOOLITH_DATA_API bool WildcardMatch(const std::string& pattern, const std::string& text);
} // namespace noolith
