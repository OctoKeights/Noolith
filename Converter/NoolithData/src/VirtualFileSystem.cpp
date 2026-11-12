#include "NoolithData/VirtualFileSystem.h"
#include "NoolithData/FileIo.h"
#include "NoolithData/Paths.h"

#include <algorithm>
#include <cctype>
#include <cstdint>
#include <cstdio>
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
    // A folder that can't be listed (fully) only loses its own archives.
    ForEachDirectoryEntry(dir, recursive, [&](const fs::directory_entry& e) {
        std::error_code fileEc;
        if (e.is_regular_file(fileEc) && IsArchiveFileName(e.path()))
            found.push_back(e.path());
    }, ec);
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
    // CLocatorAPI::LoadArchive: a bare "gamedata" means $fs_root$\gamedata\.
    if (entryPoint == "gamedata" || entryPoint == "gamedata\\")
        return {};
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

namespace
{
struct FsgamePath
{
    std::string alias; // "$arch_dir_levels$"
    fs::path path;
    bool recurse = false;
};

std::string TrimFsgame(const std::string& s)
{
    const auto a = s.find_first_not_of(" \t\r\n");
    if (a == std::string::npos)
        return {};
    const auto b = s.find_last_not_of(" \t\r\n");
    return s.substr(a, b - a + 1);
}

// CLocatorAPI::_initialize: fsgame.ltx's lines "$alias$ = recurse | notify | root | add | ...", in
// file order. root is $fs_root$ (the folder fsgame.ltx is in) or an alias defined above it; add
// is appended to it. Lines starting with ';' are comments; lines with fewer than three fields
// are skipped (X-Ray asserts on them).
std::vector<FsgamePath> ReadFsgame(const GameInstall& install)
{
    std::vector<FsgamePath> paths;
    std::error_code ec;
    if (install.fsgame.empty() || !fs::is_regular_file(install.fsgame, ec))
        return paths;
    std::ifstream in(install.fsgame, std::ios::binary);
    std::map<std::string, fs::path> resolved{{"$fs_root$", install.fsgame.parent_path()}};
    std::string line;
    while (std::getline(in, line))
    {
        if (line.empty() || line[0] == ';')
            continue;
        const auto eq = line.find('=');
        if (eq == std::string::npos)
            continue;
        const std::string alias = ToLower(TrimFsgame(line.substr(0, eq)));
        std::vector<std::string> fields;
        std::string rest = line.substr(eq + 1);
        const auto comment = rest.find(';');
        if (comment != std::string::npos)
            rest = rest.substr(0, comment);
        std::size_t start = 0;
        while (true)
        {
            const auto bar = rest.find('|', start);
            fields.push_back(TrimFsgame(rest.substr(start, bar == std::string::npos ? std::string::npos : bar - start)));
            if (bar == std::string::npos)
                break;
            start = bar + 1;
        }
        if (alias.empty() || fields.size() < 3)
            continue;
        const std::string rootAlias = ToLower(fields[2]);
        const auto root = resolved.find(rootAlias);
        if (root == resolved.end())
            continue; // a root X-Ray would treat as a literal folder: not something an install has
        std::string add = fields.size() >= 4 ? fields[3] : std::string();
        std::replace(add.begin(), add.end(), '\\', '/');
        while (!add.empty() && add.back() == '/')
            add.pop_back(); // "gamedata\" names the folder itself
        FsgamePath p;
        p.alias = alias;
        p.path = add.empty() ? root->second : root->second / PathFromUtf8(add);
        const std::string recurse = ToLower(fields[0]);
        p.recurse = recurse == "true" || recurse == "yes" || recurse == "on" || recurse == "1";
        resolved.emplace(alias, p.path);
        paths.push_back(std::move(p));
    }
    return paths;
}
} // namespace

std::vector<fs::path> VirtualFileSystem::ArchivesInMountOrder(const GameInstall& install)
{
    std::vector<fs::path> order;
    std::set<std::string> seen; // an archive is registered once (CLocatorAPI::ProcessArchive)
    auto append = [&](const std::vector<fs::path>& v) {
        for (const fs::path& p : v)
            if (seen.insert(ToLower(PathToUtf8(p.lexically_normal()))).second)
                order.push_back(p);
    };
    const fs::path& root = install.root;
    // The root's own archives first: Shadow of Chernobyl's engine scans it whatever fsgame.ltx says.
    append(ArchivesIn(root, false));

    const std::vector<FsgamePath> paths = ReadFsgame(install);
    if (!paths.empty())
    {
        for (const FsgamePath& p : paths)
            append(ArchivesIn(p.path, p.recurse));
    }
    else
    {
        // No fsgame.ltx to follow: the three games' folders in their fsgame.ltx order. languages
        // (CS) holds alternative localisations and isn't mounted by the game.
        for (const char* dir : {"mp", "levels", "resources", "localization", "patches"})
            append(ArchivesIn(root / dir, false));
    }
    // Noolith's own place for extra archives, last so they override the game's.
    append(ArchivesIn(root / "mods", true));
    return order;
}

fs::path VirtualFileSystem::GameDataFolder(const GameInstall& install)
{
    for (const FsgamePath& p : ReadFsgame(install))
        if (p.alias == "$game_data$")
            return p.path;
    return install.root / "gamedata";
}

std::string VirtualFileSystem::SourceFingerprint(const GameInstall& install)
{
    // FNV-1a over each source file's name, size and modification time. Names are relative to the
    // install (lower-case), so the same files give the same fingerprint wherever they are found.
    std::uint64_t hash = 0xcbf29ce484222325ull;
    auto add = [&hash](const std::string& text) {
        for (const unsigned char c : text)
        {
            hash ^= c;
            hash *= 0x100000001b3ull;
        }
        hash ^= 0xffu; // separator: "ab"+"c" and "a"+"bc" differ
        hash *= 0x100000001b3ull;
    };
    auto addFile = [&add](const fs::path& path, const std::string& name) {
        std::error_code sizeEc, timeEc;
        const std::uintmax_t size = fs::file_size(path, sizeEc);
        const fs::file_time_type time = fs::last_write_time(path, timeEc);
        add(name);
        add(sizeEc ? std::string("-") : std::to_string(size));
        add(timeEc ? std::string("-") : std::to_string(time.time_since_epoch().count()));
    };
    auto relative = [&install](const fs::path& path) { return ToLower(PathToUtf8(path.lexically_relative(install.root))); };
    try
    {
        if (!install.fsgame.empty())
            addFile(install.fsgame, relative(install.fsgame));
        for (const fs::path& archive : ArchivesInMountOrder(install))
            addFile(archive, relative(archive));

        const fs::path gamedata = GameDataFolder(install);
        std::error_code ec;
        if (fs::is_directory(gamedata, ec))
        {
            std::vector<std::pair<std::string, fs::path>> loose;
            const bool listed = ForEachDirectoryEntry(gamedata, true, [&](const fs::directory_entry& e) {
                std::error_code fileEc;
                if (e.is_regular_file(fileEc))
                    loose.emplace_back(relative(e.path()), e.path());
            }, ec);
            if (!listed)
                return {}; // a partial listing would give a fingerprint that changes by itself
            std::sort(loose.begin(), loose.end());
            for (const auto& [name, path] : loose)
                addFile(path, name);
        }
    }
    catch (const std::exception&)
    {
        return {};
    }
    char text[17];
    std::snprintf(text, sizeof(text), "%016llx", static_cast<unsigned long long>(hash));
    return text;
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
    const fs::path gamedata = GameDataFolder(install);
    std::error_code ec;
    if (fs::is_directory(gamedata, ec))
    {
        const bool listed = ForEachDirectoryEntry(gamedata, true, [&](const fs::directory_entry& e) {
            std::error_code fileEc;
            if (!e.is_regular_file(fileEc))
                return;
            const fs::path rel = fs::relative(e.path(), gamedata, fileEc);
            if (fileEc || rel.empty())
                return;
            VfsFile f;
            f.path = NormalizeGamePath(PathToUtf8(rel));
            f.loosePath = e.path();
            f.size = e.file_size(fileEc);
            m_files[f.path] = f;
        }, ec);
        if (!listed)
            m_warnings.push_back("cannot list all of " + PathToUtf8(gamedata) + ": " + ec.message());
    }

    if (m_archives.empty() && m_files.empty())
        throw std::runtime_error("no game data found in " + PathToUtf8(install.root));
}

const VfsFile* VirtualFileSystem::Find(std::string path) const
{
    const auto it = m_files.find(NormalizeGamePath(std::move(path)));
    return it == m_files.end() ? nullptr : &it->second;
}

Bytes VirtualFileSystem::Read(const VfsFile& file, bool* crcMatches) const
{
    if (crcMatches)
        *crcMatches = true;
    if (file.archive)
    {
        bool matches = true;
        Bytes data = file.archive->Read(*file.entry, &matches);
        if (crcMatches)
            *crcMatches = matches;
        else if (!matches)
        {
            std::lock_guard<std::mutex> lock(m_crcMutex);
            m_crcMismatches.insert(file.path);
        }
        return data;
    }

    std::ifstream in(file.loosePath, std::ios::binary);
    if (!in)
        throw std::runtime_error("cannot open " + PathToUtf8(file.loosePath));
    Bytes data(static_cast<std::size_t>(file.size));
    in.read(reinterpret_cast<char*>(data.data()), static_cast<std::streamsize>(data.size()));
    if (static_cast<std::uint64_t>(in.gcount()) != data.size())
        throw std::runtime_error("cannot read " + PathToUtf8(file.loosePath));
    return data;
}

std::vector<std::string> VirtualFileSystem::CrcMismatches() const
{
    std::lock_guard<std::mutex> lock(m_crcMutex);
    return {m_crcMismatches.begin(), m_crcMismatches.end()};
}
} // namespace noolith
