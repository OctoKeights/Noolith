// NoolithConverter: command-line front end for NoolithData.
//
// Commands:
//   detect                                 find installs (GOG, Steam, Epic)
//   identify <game-folder>                 show which game and edition a folder holds
//   archives <game-folder>                 list the archives and how each is stored
//   list     <game-folder> [pattern]       list the game's files after patches are applied
//   index    <out-dir> [game-folder...]    write a .tsv file index per install (default: all detected installs)
//   extract  <game-folder> <pattern> <out-dir>
//   verify   <game-folder> [pattern]       read every matching file and check its CRC
//   textures <game-folder> <out-dir> [pattern]   convert textures to .ntex + textures.json
//   convert  <game-folder> <out-dir> [options]   the full install-time conversion (see Usage)

#include "NoolithData/Archive.h"
#include "NoolithData/Paths.h"
#include "NoolithData/Conversion.h"
#include "NoolithData/FileIo.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/Level.h"
#include "NoolithData/TextureConversion.h"
#include "NoolithData/VirtualFileSystem.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <exception>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

#ifdef _WIN32
#include <windows.h>
#endif

namespace fs = std::filesystem;
using namespace noolith;

namespace
{
int Usage()
{
    std::cerr <<
        "NoolithConverter - reads S.T.A.L.K.E.R. game data (all editions)\n"
        "\n"
        "Usage:\n"
        "  NoolithConverter detect\n"
        "  NoolithConverter identify <game-folder>\n"
        "  NoolithConverter archives <game-folder>\n"
        "  NoolithConverter list     <game-folder> [pattern]\n"
        "  NoolithConverter index    <out-dir> [game-folder...]\n"
        "  NoolithConverter extract  <game-folder> <pattern> <out-dir>\n"
        "  NoolithConverter verify   <game-folder> [pattern]\n"
        "  NoolithConverter textures <game-folder> <out-dir> [pattern]\n"
        "  NoolithConverter convert  <game-folder> <out-dir> [--steps textures,models,animations,physics,levels,text,copy]\n"
        "                            [--level <name>]... [--pattern <pattern>] [--glb] [--no-enhance] [--threads N]\n"
        "  NoolithConverter levels   <game-folder>\n"
        "\n"
        "Patterns use * and ?, e.g. \"levels\\zaton\\*\" or \"*.ogf\". Matching ignores case.\n";
    return 2;
}

std::string Hex8(std::uint32_t v)
{
    char buf[9];
    std::snprintf(buf, sizeof buf, "%08x", v);
    return buf;
}

std::string Describe(const GameInstall& g)
{
    std::string s = g.game == Game::Anomaly ? std::string(ToString(g.game)) : std::string(ToString(g.game)) + " - " + ToString(g.edition);
    if (!g.patch.empty())
        s += " " + g.patch;
    if (g.store != Store::Unknown) // a folder passed in by hand: no store to name
        s += " (" + std::string(ToString(g.store)) + ")";
    return s;
}

GameInstall RequireInstall(const std::string& folder)
{
    auto install = IdentifyInstall(PathFromUtf8(folder));
    if (!install)
        throw std::runtime_error("not a recognised S.T.A.L.K.E.R. install: " + folder);
    return *install;
}

std::string SourceOf(const VirtualFileSystem& vfs, const VfsFile& f)
{
    std::error_code ec;
    const fs::path p = f.archive ? f.archive->Path() : f.loosePath;
    return PathToUtf8(fs::relative(p, vfs.Install().root, ec));
}

void PrintWarnings(const VirtualFileSystem& vfs)
{
    for (const auto& w : vfs.Warnings())
        std::cerr << "warning: " << w << "\n";
}

int CmdDetect()
{
    const auto installs = FindInstalls();
    if (installs.empty())
    {
        std::cout << "No installs found through GOG, Steam or Epic. Pass a game folder to the other commands instead.\n";
        return 1;
    }
    for (const auto& g : installs)
        std::cout << Describe(g) << "\n    " << PathToUtf8(g.root) << "\n";
    return 0;
}

int CmdIdentify(const std::string& folder)
{
    const GameInstall g = RequireInstall(folder);
    std::cout << Describe(g) << "\n";
    return 0;
}

int CmdArchives(const std::string& folder)
{
    const GameInstall g = RequireInstall(folder);
    std::cout << Describe(g) << "\n";
    for (const fs::path& p : VirtualFileSystem::ArchivesInMountOrder(g))
    {
        std::error_code ec;
        const std::string rel = PathToUtf8(fs::relative(p, g.root, ec));
        try
        {
            const Archive a(p);
            std::size_t files = 0;
            for (const auto& e : a.Entries())
                files += e.IsDirectory() ? 0 : 1;
            std::printf("  %-36s %7zu files  %-26s %s%s\n", rel.c_str(), files, ToString(a.Encoding()),
                a.EntryPoint().empty() ? "(no header)" : a.EntryPoint().c_str(), a.AutoLoad() ? "" : "  [not auto-loaded]");
        }
        catch (const std::exception& e)
        {
            std::printf("  %-36s ERROR: %s\n", rel.c_str(), e.what());
        }
    }
    return 0;
}

int CmdList(const std::string& folder, const std::string& pattern)
{
    const VirtualFileSystem vfs(RequireInstall(folder));
    PrintWarnings(vfs);
    for (const auto& [path, f] : vfs.Files())
        if (pattern.empty() || WildcardMatch(pattern, path))
            std::cout << path << "\t" << f.size << "\t" << (f.entry ? Hex8(f.entry->crc) : "-") << "\t" << SourceOf(vfs, f) << "\n";
    return 0;
}

int CmdIndex(const std::string& outDir, const std::vector<std::string>& folders)
{
    std::vector<GameInstall> installs;
    if (folders.empty())
        installs = FindInstalls();
    else
        for (const auto& f : folders)
            installs.push_back(RequireInstall(f));
    if (installs.empty())
    {
        std::cerr << "No installs found. Pass game folders explicitly.\n";
        return 1;
    }

    fs::create_directories(PathFromUtf8(outDir));
    for (const auto& g : installs)
    {
        const VirtualFileSystem vfs(g);
        PrintWarnings(vfs);
        const std::string name = InstallName(g);
        const fs::path out = PathFromUtf8(outDir) / (name + ".tsv");
        std::ostringstream tsv;
        tsv << "path\tsize\tcrc32\tsource\n";
        for (const auto& [path, f] : vfs.Files())
            tsv << path << "\t" << f.size << "\t" << (f.entry ? Hex8(f.entry->crc) : "-") << "\t" << SourceOf(vfs, f) << "\n";
        const std::string text = tsv.str();
        WriteFileAtomic(out, text.data(), text.size());
        std::cout << Describe(g) << ": " << vfs.Files().size() << " files from " << vfs.Archives().size()
                  << " archives -> " << PathToUtf8(out) << "\n";
    }
    return 0;
}

int CmdExtract(const std::string& folder, const std::string& pattern, const std::string& outDir)
{
    const VirtualFileSystem vfs(RequireInstall(folder));
    PrintWarnings(vfs);
    std::size_t count = 0;
    for (const auto& [path, f] : vfs.Files())
    {
        if (!WildcardMatch(pattern, path))
            continue;
        std::string rel = path;
        for (char& c : rel)
            if (c == '\\')
                c = '/';
        const fs::path out = PathFromUtf8(outDir) / PathFromUtf8(rel);
        const Bytes data = vfs.Read(f);
        WriteFileAtomic(out, data.data(), data.size());
        ++count;
    }
    std::cout << "Extracted " << count << " files to " << outDir << "\n";
    return count ? 0 : 1;
}

int CmdVerify(const std::string& folder, const std::string& pattern)
{
    const VirtualFileSystem vfs(RequireInstall(folder));
    PrintWarnings(vfs);
    std::size_t ok = 0, failed = 0;
    std::uint64_t bytes = 0;
    const auto start = std::chrono::steady_clock::now();
    for (const auto& [path, f] : vfs.Files())
    {
        if (!pattern.empty() && !WildcardMatch(pattern, path))
            continue;
        try
        {
            bool crcMatches = true;
            bytes += vfs.Read(f, &crcMatches).size();
            if (!crcMatches)
                throw std::runtime_error("CRC mismatch (the game reads it anyway)");
            ++ok;
        }
        catch (const std::exception& e)
        {
            std::cerr << "FAILED " << path << ": " << e.what() << "\n";
            ++failed;
        }
    }
    const double secs = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
    std::printf("%zu files OK, %zu failed, %.1f MB in %.1f s\n", ok, failed, bytes / 1048576.0, secs);
    return failed ? 1 : 0;
}

int CmdTextures(const std::string& folder, const std::string& outDir, const std::string& pattern)
{
    const VirtualFileSystem vfs(RequireInstall(folder));
    PrintWarnings(vfs);
    std::cout << Describe(vfs.Install()) << "\n";

    TextureConversionOptions options;
    if (!pattern.empty())
        options.pattern = pattern;
    int lastPercent = -1;
    options.progress = [&](std::size_t done, std::size_t total) {
        const int percent = static_cast<int>(done * 100 / std::max<std::size_t>(1, total));
        if (percent != lastPercent)
        {
            lastPercent = percent;
            std::cout << "\r  converting textures: " << percent << "% (" << done << "/" << total << ")" << std::flush;
        }
    };

    const auto start = std::chrono::steady_clock::now();
    const TextureConversionReport r = ConvertTextures(vfs, PathFromUtf8(outDir), options);
    const double secs = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();

    std::cout << "\n";
    std::printf("  %zu converted, %zu failed, %.1f MB -> %.1f MB in %.1f s\n", r.converted, r.failed,
        r.bytesIn / 1048576.0, r.bytesOut / 1048576.0, secs);
    std::printf("  texture parameters: %zu from textures.ltx, %zu from .thm files\n", r.paramsFromLtx, r.paramsFromThm);
    std::cout << "  source formats:";
    for (const auto& [name, n] : r.sourceFormats)
        std::cout << " " << name << "=" << n;
    std::cout << "\n  roles:";
    for (const auto& [name, n] : r.roles)
        std::cout << " " << name << "=" << n;
    std::cout << "\n";
    for (std::size_t i = 0; i < r.errors.size() && i < 20; ++i)
        std::cerr << "  FAILED " << r.errors[i] << "\n";
    if (r.errors.size() > 20)
        std::cerr << "  ... and " << r.errors.size() - 20 << " more\n";
    return r.failed ? 1 : 0;
}

int CmdLevels(const std::string& folder)
{
    const VirtualFileSystem vfs(RequireInstall(folder));
    for (const std::string& name : ListLevels(vfs))
        std::cout << name << "\n";
    return 0;
}

int CmdConvert(const std::vector<std::string>& args)
{
    if (args.size() < 3)
        return Usage();
    ConversionOptions options;
    for (std::size_t i = 3; i < args.size(); ++i)
    {
        const std::string& a = args[i];
        const auto next = [&]() -> std::string {
            if (i + 1 >= args.size())
                throw std::runtime_error(a + " needs a value");
            return args[++i];
        };
        if (a == "--glb")
            options.writeGlb = true;
        else if (a == "--no-enhance")
            options.enhanceTextures = false;
        else if (a == "--pattern")
            options.pattern = next();
        else if (a == "--level")
            options.levels.push_back(next());
        else if (a == "--threads")
            options.threads = static_cast<unsigned>(std::stoul(next()));
        else if (a == "--steps")
        {
            options.steps = 0;
            std::string list = next() + ",";
            for (std::size_t start = 0, comma; (comma = list.find(',', start)) != std::string::npos; start = comma + 1)
            {
                const std::string step = list.substr(start, comma - start);
                if (step == "textures") options.steps |= StepTextures;
                else if (step == "models") options.steps |= StepModels;
                else if (step == "animations") options.steps |= StepAnimations;
                else if (step == "physics") options.steps |= StepPhysics;
                else if (step == "levels") options.steps |= StepLevels;
                else if (step == "text") options.steps |= StepText;
                else if (step == "copy") options.steps |= StepCopy;
                else if (!step.empty())
                    throw std::runtime_error("unknown step: " + step);
            }
        }
        else
            throw std::runtime_error("unknown option: " + a);
    }

    const VirtualFileSystem vfs(RequireInstall(args[1]));
    PrintWarnings(vfs);
    std::cout << Describe(vfs.Install()) << " -> " << args[2] << "\n";

    std::string currentStep;
    int lastPercent = -1;
    options.progress = [&](const std::string& step, std::size_t done, std::size_t total) {
        const int percent = static_cast<int>(done * 100 / std::max<std::size_t>(1, total));
        if (step != currentStep)
        {
            if (!currentStep.empty())
                std::cout << "\n";
            currentStep = step;
            lastPercent = -1;
        }
        if (percent != lastPercent)
        {
            lastPercent = percent;
            std::cout << "\r  " << step << ": " << percent << "% (" << done << "/" << total << ")" << std::flush;
        }
    };

    const ConversionReport report = ConvertInstall(vfs, PathFromUtf8(args[2]), options);
    std::cout << "\n";
    std::size_t failed = 0;
    for (const auto& [name, s] : report.steps)
    {
        std::printf("  %-11s %6zu converted, %4zu failed, %8.1f MB\n", name.c_str(), s.converted, s.failed, s.bytesOut / 1048576.0);
        for (std::size_t i = 0; i < s.errors.size() && i < 10; ++i)
            std::cerr << "    " << s.errors[i] << "\n";
        if (s.errors.size() > 10)
            std::cerr << "    ... and " << s.errors.size() - 10 << " more\n";
        failed += s.failed;
    }
    for (const std::string& file : report.warnings)
        std::cerr << "  warning: CRC mismatch (used anyway, as the game does): " << file << "\n";
    std::printf("  done in %.1f s\n", report.seconds);
    return failed ? 1 : 0;
}

int Run(const std::vector<std::string>& args)
{
    if (args.empty())
        return Usage();
    const std::string& cmd = args[0];
    const auto arg = [&](std::size_t i) { return i < args.size() ? args[i] : std::string(); };

    if (cmd == "detect")
        return CmdDetect();
    if (cmd == "identify" && args.size() == 2)
        return CmdIdentify(args[1]);
    if (cmd == "archives" && args.size() == 2)
        return CmdArchives(args[1]);
    if (cmd == "list" && (args.size() == 2 || args.size() == 3))
        return CmdList(args[1], arg(2));
    if (cmd == "index" && args.size() >= 2)
        return CmdIndex(args[1], std::vector<std::string>(args.begin() + 2, args.end()));
    if (cmd == "extract" && args.size() == 4)
        return CmdExtract(args[1], args[2], args[3]);
    if (cmd == "verify" && (args.size() == 2 || args.size() == 3))
        return CmdVerify(args[1], arg(2));
    if (cmd == "textures" && (args.size() == 3 || args.size() == 4))
        return CmdTextures(args[1], args[2], arg(3));
    if (cmd == "convert")
        return CmdConvert(args);
    if (cmd == "levels" && args.size() == 2)
        return CmdLevels(args[1]);
    return Usage();
}
} // namespace

#ifdef _WIN32
int wmain(int argc, wchar_t** argv)
{
    SetConsoleOutputCP(CP_UTF8);
    std::vector<std::string> args;
    for (int i = 1; i < argc; ++i)
        args.push_back(PathToUtf8(fs::path(argv[i])));
#else
int main(int argc, char** argv)
{
    std::vector<std::string> args(argv + 1, argv + argc);
#endif
    try
    {
        return Run(args);
    }
    catch (const std::exception& e)
    {
        std::cerr << "error: " << e.what() << "\n";
        return 1;
    }
}
