// NoolithConverter: command-line front end for NoolithData.
//
// Commands:
//   detect                                 find installs (GOG, Steam, Epic)
//   identify <game-folder>                 show which game and edition a folder holds
#include "NoolithData/GameInstall.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <exception>
#include <fstream>
#include <iostream>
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
        "\n"
        "Patterns use * and ?, e.g. \"levels\\zaton\\*\" or \"*.ogf\". Matching ignores case.\n";
    return 2;
}

std::string Describe(const GameInstall& g)
{
    std::string s = std::string(ToString(g.game)) + " - " + ToString(g.edition);
    if (!g.patch.empty())
        s += " " + g.patch;
    s += " (" + std::string(ToString(g.store)) + ")";
    return s;
}

GameInstall RequireInstall(const std::string& folder)
{
    auto install = IdentifyInstall(fs::u8path(folder));
    if (!install)
        throw std::runtime_error("not a recognised S.T.A.L.K.E.R. install: " + folder);
    return *install;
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
        std::cout << Describe(g) << "\n    " << g.root.u8string() << "\n";
    return 0;
}

int CmdIdentify(const std::string& folder)
{
    const GameInstall g = RequireInstall(folder);
    std::cout << Describe(g) << "\n";
    return 0;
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
    return Usage();
}
} // namespace

#ifdef _WIN32
int wmain(int argc, wchar_t** argv)
{
    SetConsoleOutputCP(CP_UTF8);
    std::vector<std::string> args;
    for (int i = 1; i < argc; ++i)
        args.push_back(fs::path(argv[i]).u8string());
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
