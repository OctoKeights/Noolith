#include "NoolithData/VirtualFileSystem.h"
#include "NoolithData/Paths.h"

#include <algorithm>
#include <cctype>
#include <fstream>
#include <stdexcept>

namespace fs = std::filesystem;

namespace noolith
{
namespace
{
std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

// Sort key for archive suffixes: db0 < db9 < dba (SoC, hex-style) and db9 < db10 (Enhanced Editions).
std::pair<std::string, long> ArchiveSortKey(const fs::path& p)
{
    const std::string name = ToLower(PathToUtf8(p.filename()));
    const auto dot = name.rfind('.');
    const std::string stem = name.substr(0, dot);
    std::string ext = name.substr(dot + 1);
    std::string suffix = ext.substr(ext[0] == 'x' ? 3 : 2);
    long order = -1; // plain ".db" first
    if (!suffix.empty())
    {
        if (std::all_of(suffix.begin(), suffix.end(), [](unsigned char c) { return std::isdigit(c); }))
            order = std::stol(suffix);
        else if (suffix.size() == 1)
            order = 10 + (suffix[0] - 'a');
        else
            order = 1000;
    }
    return {stem + "." + ext.substr(0, ext[0] == 'x' ? 3 : 2), order};
}

std::vector<fs::path> ArchivesIn(const fs::path& dir, bool recursive)
{
    std::vector<fs::path> found;
    std::error_code ec;
    if (!fs::is_directory(dir, ec))
        return found;
    auto consider = [&](const fs::directory_entry& e) {
        if (e.is_regular_file(ec) && IsArchiveFileName(e.path()))
            found.push_back(e.path());
    };
    if (recursive)
        for (const auto& e : fs::recursive_directory_iterator(dir, ec))
            consider(e);
    else
        for (const auto& e : fs::directory_iterator(dir, ec))
            consider(e);
    std::sort(found.begin(), found.end(), [](const fs::path& a, const fs::path& b) {
        if (a.parent_path() != b.parent_path())
            return a.parent_path() < b.parent_path();
        return ArchiveSortKey(a) < ArchiveSortKey(b);
    });
    return found;
}

// Converts an archive header entry_point into a prefix relative to gamedata\.
std::string EntryPointPrefix(std::string entryPoint)
{
    entryPoint = NormalizeGamePath(entryPoint);
    const char* gamedataAliases[] = {"$fs_root$\\gamedata\\", "$game_data$\\", "$fs_root$\\"};
    for (const char* alias : gamedataAliases)
        if (entryPoint.rfind(alias, 0) == 0)
            return entryPoint.substr(std::string(alias).size());
    const std::string levels = "$game_levels$\\";
    if (entryPoint.rfind(levels, 0) == 0)
        return "levels\\" + entryPoint.substr(levels.size());
    return entryPoint;
}
} // namespace

std::string NormalizeGamePath(std::string path)
{
    path = ToLower(std::move(path));
    std::replace(path.begin(), path.end(), '/', '\\');
    return path;
}

bool WildcardMatch(const std::string& patternIn, const std::string& textIn)
{
    const std::string pattern = NormalizeGamePath(patternIn);
    const std::string text = NormalizeGamePath(textIn);
    std::size_t p = 0, t = 0, star = std::string::npos, mark = 0;
    while (t < text.size())
    {
        if (p < pattern.size() && (pattern[p] == '?' || pattern[p] == text[t]))
        {
            ++p;
            ++t;
        }
        else if (p < pattern.size() && pattern[p] == '*')
        {
            star = p++;
            mark = t;
        }
        else if (star != std::string::npos)
        {
            p = star + 1;
            t = ++mark;
        }
        else
        {
            return false;
        }
    }
    while (p < pattern.size() && pattern[p] == '*')
        ++p;
    return p == pattern.size();
}

std::vector<fs::path> VirtualFileSystem::ArchivesInMountOrder(const GameInstall& install)
{
    // X-Ray registers archives folder by folder in fsgame.ltx order; a later registration of
    // the same file replaces the earlier one, so patches\ (last) overrides everything.
    // languages\ (CS) holds alternative localisations and isn't mounted by the game.
    std::vector<fs::path> order;
    auto append = [&](const std::vector<fs::path>& v) { order.insert(order.end(), v.begin(), v.end()); };
    const fs::path& root = install.root;
    append(ArchivesIn(root, false));
    for (const char* dir : {"mp", "levels", "resources", "localization", "patches"})
        append(ArchivesIn(root / dir, false));
    append(ArchivesIn(root / "mods", true));
    return order;
}

VirtualFileSystem::VirtualFileSystem(const GameInstall& install) : m_install(install)
{
    for (const fs::path& path : ArchivesInMountOrder(install))
    {
        std::unique_ptr<Archive> archive;
        try
        {
            archive = std::make_unique<Archive>(path);
        }
        catch (const std::exception& e)
        {
            m_warnings.push_back(e.what());
            continue;
        }
        if (!archive->AutoLoad())
            continue; // e.g. multiplayer map packs; the game only loads them on demand

        const std::string prefix = EntryPointPrefix(archive->EntryPoint());
        for (const ArchiveEntry& entry : archive->Entries())
        {
            if (entry.IsDirectory())
                continue;
            VfsFile f;
            f.path = prefix + entry.name;
            f.archive = archive.get();
            f.entry = &entry;
            f.size = entry.sizeReal;
            m_files[f.path] = f;
        }
        m_archives.push_back(std::move(archive));
    }

    // Loose files in gamedata\ override archives (this is how mods and the EE videos are shipped).
    const fs::path gamedata = install.root / "gamedata";
    std::error_code ec;
    if (fs::is_directory(gamedata, ec))
    {
        for (const auto& e : fs::recursive_directory_iterator(gamedata, ec))
        {
            if (!e.is_regular_file(ec))
                continue;
            VfsFile f;
            f.path = NormalizeGamePath(PathToUtf8(fs::relative(e.path(), gamedata, ec)));
            f.loosePath = e.path();
            f.size = e.file_size(ec);
            m_files[f.path] = f;
        }
    }

    if (m_archives.empty() && m_files.empty())
        throw std::runtime_error("no game data found in " + PathToUtf8(install.root));
}

const VfsFile* VirtualFileSystem::Find(std::string path) const
{
    const auto it = m_files.find(NormalizeGamePath(std::move(path)));
    return it == m_files.end() ? nullptr : &it->second;
}

Bytes VirtualFileSystem::Read(const VfsFile& file) const
{
    if (file.archive)
        return file.archive->Read(*file.entry);

    std::ifstream in(file.loosePath, std::ios::binary);
    if (!in)
        throw std::runtime_error("cannot open " + PathToUtf8(file.loosePath));
    Bytes data(static_cast<std::size_t>(file.size));
    in.read(reinterpret_cast<char*>(data.data()), static_cast<std::streamsize>(data.size()));
    return data;
}
} // namespace noolith
