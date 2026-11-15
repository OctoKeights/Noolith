// Self-tests for NoolithData. No test framework needed: returns non-zero on failure.
// Set the environment variable NOOLITH_TEST_GAME to a game folder to also read and CRC-check
// every file in that install.

#include "NoolithData/Chunks.h"
#include "NoolithData/Compression.h"
#include "NoolithData/Conversion.h"
#include "NoolithData/FileIo.h"
#include "NoolithData/Json.h"
#include "NoolithData/Parallel.h"
#include "NoolithData/Paths.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/Text.h"
#include "NoolithData/Texture.h"
#include "NoolithData/Animation.h"
#include "NoolithData/Mesh.h"
#include "NoolithData/Ogf.h"

#include <cmath>
#include "NoolithData/VirtualFileSystem.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Weather.h"
#include "NoolithData/ActionPlanner.h"
#include "NoolithData/AiGraph.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/PlayerHud.h"
#include "NoolithData/Game/PostProcess.h"
#include "NoolithData/Game/Combat.h"
#include "NoolithData/Game/Weapon.h"
#include "NoolithData/Game/World.h"
#include "NoolithData/Game/Anomaly.h"
#include "NoolithData/Game/Detector.h"
#include "NoolithData/Game/Grenade.h"
#include "NoolithData/Game/AllSpawn.h"
#include "NoolithData/Game/Characters.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Game/News.h"
#include "NoolithData/Game/Shapes.h"
#include "NoolithData/Game/Tasks.h"
#include "NoolithData/Game/Trade.h"
#include "NoolithData/Game/Upgrades.h"
#include "NoolithData/Game/LevelWalker.h"
#include "NoolithData/Game/ServerEntities.h"
#include "NoolithData/LightAnimations.h"
#include "NoolithData/GameMaterials.h"
#include "NoolithData/SavedGame.h"
#include "NoolithData/Scheduler.h"
#include "NoolithData/Video.h"

#include <chrono>
#include <filesystem>
#include <fstream>
#include "NoolithData/Ui/UiDialog.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiSequencer.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiMainMenu.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <atomic>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <iostream>
#include <map>
#include <set>
#include <stdexcept>
#include <string>

using namespace noolith;

namespace
{
int g_failures = 0;

void Check(bool condition, const char* what)
{
    std::cout << (condition ? "  ok    " : "  FAIL  ") << what << "\n";
    if (!condition)
        ++g_failures;
}

void TestCrc()
{
    const char* s = "123456789";
    Check(Crc32(reinterpret_cast<const std::uint8_t*>(s), std::strlen(s)) == 0xCBF43926u, "CRC-32 check value");
}

void TestLzo()
{
    // "abc" x7 in LZO1X: 0x14 = 3 literals; 0x30 = M3 match of length 18 with distance 3 (0x08 0x00);
    // 0x11 0x00 0x00 = end-of-stream marker.
    const std::uint8_t stream[] = {0x14, 'a', 'b', 'c', 0x30, 0x08, 0x00, 0x11, 0x00, 0x00};
    auto out = Lzo1xDecompress(stream, sizeof stream, 21);
    Check(out && std::string(out->begin(), out->end()) == "abcabcabcabcabcabcabc", "LZO1X literal run + overlapping match");

    const std::uint8_t truncated[] = {0x14, 'a', 'b'};
    Check(!Lzo1xDecompress(truncated, sizeof truncated, 21), "LZO1X rejects truncated input");
}

void TestWildcards()
{
    Check(WildcardMatch("levels\\zaton\\*", "levels\\zaton\\level.geom"), "wildcard: folder");
    Check(WildcardMatch("*.OGF", "meshes\\dynamics\\a.ogf"), "wildcard: extension, case-insensitive");
    Check(WildcardMatch("configs/alife.ltx", "configs\\alife.ltx"), "wildcard: forward slashes");
    Check(!WildcardMatch("*.dds", "textures\\a.thm"), "wildcard: non-match");
}

Bytes MakeDds(std::uint32_t w, std::uint32_t h, std::uint32_t mips, const char* fourCC, std::uint32_t caps2, std::size_t payload)
{
    Bytes f(128 + payload, 0);
    auto put = [&](std::size_t o, std::uint32_t v) { std::memcpy(&f[o], &v, 4); };
    std::memcpy(&f[0], "DDS ", 4);
    put(4, 124);
    put(8, 0x1007 | (mips > 1 ? 0x20000 : 0));
    put(12, h);
    put(16, w);
    put(28, mips);
    put(76, 32);
    put(80, 0x4);
    std::memcpy(&f[84], fourCC, 4);
    put(112, caps2);
    for (std::size_t i = 0; i < payload; ++i)
        f[128 + i] = static_cast<std::uint8_t>(i);
    return f;
}

void TestDds()
{
    // 8x8 DXT1 with 4 mips: 32 + 8 + 8 + 8 bytes
    const TextureImage a = ReadDds(MakeDds(8, 8, 4, "DXT1", 0, 56));
    Check(a.format == PixelFormat::BC1 && a.mips.size() == 4 && a.mips[1].width == 4 && a.mips[3].width == 1 &&
              a.data.size() == 56, "DDS: DXT1 mip chain");

    // Truncated chain keeps complete mips only
    const TextureImage b = ReadDds(MakeDds(8, 8, 4, "DXT1", 0, 45));
    Check(b.mips.size() == 2, "DDS: truncated mip chain is cut");

    // Cube map is reordered from face-major to mip-major: 4x4 DXT5, 2 mips (16 + 16 bytes per face)
    const TextureImage c = ReadDds(MakeDds(4, 4, 2, "DXT5", 0x200 | 0xFC00, 6 * 32));
    // Mip 1 of face 0 starts at source offset 16; in the output it follows the six mip-0 faces.
    Check(c.kind == TextureKind::Cube && c.faces == 6 && c.data.size() == 192 && c.data[96] == 16 && c.data[16] == 32,
        "DDS: cube map mip-major layout");

    // An 8-bit luminance image is kept as it is (G8): 4x4 with one more mip, 16 + 4 bytes.
    Bytes luminance = MakeDds(4, 4, 2, "\0\0\0\0", 0, 20);
    const std::uint32_t luminanceFlag = 0x20000, luminanceBits = 8;
    std::memcpy(&luminance[80], &luminanceFlag, 4);
    std::memcpy(&luminance[88], &luminanceBits, 4);
    const TextureImage l = ReadDds(luminance);
    Check(l.format == PixelFormat::G8 && l.sourceFormat == "L8" && l.mips.size() == 2 && l.data.size() == 20 &&
              l.data[0] == 0 && l.data[5] == 5 && l.data[19] == 19, "DDS: L8 is passed through as G8");

    const Bytes ntex = WriteNtex(a, TextureRole::Diffuse);
    NtexHeader h;
    std::memcpy(&h, ntex.data(), sizeof h);
    Check(h.magic == kNtexMagic && h.mipCount == 4 && (h.flags & NtexFlagSrgb) &&
              ntex.size() == sizeof(NtexHeader) + 4 * sizeof(NtexMip) + 56, "NTEX: header and size");

    Check(GuessTextureRole("textures\\wood\\wood_board1_bump.dds", nullptr, TextureKind::Texture2D) == TextureRole::Bump &&
              GuessTextureRole("textures\\wood\\wood_board1_bump#.dds", nullptr, TextureKind::Texture2D) == TextureRole::BumpError &&
              GuessTextureRole("levels\\zaton\\lmap#1_1.dds", nullptr, TextureKind::Texture2D) == TextureRole::Lightmap,
        "texture roles from names");
}

void TestText()
{
    Check(Cp1251ToUtf8("\xCF\xF0\xE8\xEF\xFF\xF2\xFC") == "\xD0\x9F\xD1\x80\xD0\xB8\xD0\xBF\xD1\x8F\xD1\x82\xD1\x8C",
        "Windows-1251 -> UTF-8 (Pripyat in Cyrillic)");
    Check(ToUtf8("plain ascii") == "plain ascii", "ASCII stays as is");
    const Ltx ltx("[specification]\nwood\\wood_board1 = bump_mode[use:wood\\wood_board1_bump], material[2.00] ; comment\n");
    const auto* spec = ltx.Find("specification");
    Check(spec && spec->size() == 1 && (*spec)[0].first == "wood\\wood_board1", "LTX parsing");
}

bool Near(float a, float b) { return std::fabs(a - b) < 1e-4f; }

void TestCoordinates()
{
    // X-Ray (x right, y up, z forward, metres) -> Unreal (X forward, Y right, Z up, cm)
    const Vec3 p = ToUnreal(1, 2, 3);
    Check(Near(p.x, 300) && Near(p.y, 100) && Near(p.z, 200), "position X-Ray -> Unreal");

    const float identity[3][3] = {{1, 0, 0}, {0, 1, 0}, {0, 0, 1}};
    const auto qi = XrayRotationToUnrealQuat(identity);
    Check(Near(qi[0], 0) && Near(qi[1], 0) && Near(qi[2], 0) && Near(qi[3], 1), "identity rotation");

    // X-Ray yaw of +90 degrees (setHPB(h)): x axis -> +z (forward). In Unreal: Y (right) -> X (forward),
    // a rotation about Z by -90 degrees: quaternion (0, 0, -sin 45, cos 45).
    const float yaw[3][3] = {{0, 0, 1}, {0, 1, 0}, {-1, 0, 0}};
    const auto qy = XrayRotationToUnrealQuat(yaw);
    Check(Near(qy[0], 0) && Near(qy[1], 0) && Near(qy[2], -0.70710678f) && Near(qy[3], 0.70710678f), "yaw rotation X-Ray -> Unreal");

    // The same rotation as an X-Ray quaternion (rotation about +Y by 90 degrees in X-Ray's matrix convention)
    const float xq[4] = {0, -0.70710678f, 0, 0.70710678f};
    const auto uq = XrayQuatToUnreal(xq);
    Check(Near(std::fabs(uq[2]), 0.70710678f) && Near(std::fabs(uq[3]), 0.70710678f), "quaternion X-Ray -> Unreal");

    Check(BlendModeFromShader("def_shaders\\def_aref") == BlendMode::Masked &&
              BlendModeFromShader("models\\window") == BlendMode::Translucent &&
              BlendModeFromShader("models\\model") == BlendMode::Opaque,
        "blend modes from shader names");
    const ShaderBlend wallmark = ShaderBlendFromShader("effects\\wallmarkmult");
    const ShaderBlend lightplanes = ShaderBlendFromShader("effects\\lightplanes");
    Check(wallmark.blend == BlendMode::Translucent && (wallmark.flags & MaterialModulate) &&
              lightplanes.blend == BlendMode::Translucent && (lightplanes.flags & MaterialAdditive) &&
              BlendModeFromShader("effects\\wallmarkblend") == BlendMode::Translucent &&
              BlendModeFromShader("def_shaders\\def_refl_alpha") == BlendMode::Opaque &&
              BlendModeFromShader("flora\\leaf_wave") == BlendMode::Masked &&
              (ShaderBlendFromShader("mods\\my_wallmark").flags & MaterialModulate),
        "blend modes: wallmarks, light planes, table before name guesses");

    Mesh m;
    m.vertices.resize(3);
    m.indices = {0, 1, 2};
    m.sections.push_back({0, 3, 0});
    m.materials.push_back({});
    const Bytes data = WriteNmesh(m);
    Check(data.size() == sizeof(NmeshHeader) + 3 * sizeof(NmeshVertex) + 12 + 12 + 2 + 2 + 4 + 4, "NMESH size");
}

void TestRobustness()
{
    // Counts are checked against the data before anything is allocated.
    const std::uint8_t bytes[8] = {1, 0, 2, 0, 3, 0, 4, 0};
    ByteReader r(bytes, sizeof bytes);
    const auto four = r.Array<std::uint16_t>(4);
    bool threw = false;
    try
    {
        ByteReader big(bytes, sizeof bytes);
        big.Array<std::uint32_t>(0xFFFFFFFFu);
    }
    catch (const std::runtime_error&)
    {
        threw = true;
    }
    Check(four.size() == 4 && four[3] == 4 && threw, "checked array reads");

    // A worker's exception reaches the caller instead of ending the process.
    std::atomic<int> ran{0};
    bool caught = false;
    try
    {
        ParallelFor(1000, 4, [&](std::size_t i) {
            ++ran;
            if (i == 10)
                throw std::runtime_error("worker failure");
        });
    }
    catch (const std::runtime_error& e)
    {
        caught = std::string(e.what()) == "worker failure";
    }
    Check(caught && ran > 0, "ParallelFor rethrows a worker's exception");

    const auto json = ParseJson("{\"a\": [1, 2.5, \"x\\u00e9\"], \"b\": {\"c\": true}, \"d\": null}");
    Check(json && json->Find("a") && json->Find("a")->array.size() == 3 && json->Find("a")->array[2].string == "x\xC3\xA9" &&
              json->Find("b")->BoolOr("c") && !ParseJson("{\"a\": }"),
        "JSON reader");
}

// An archive with its header after the file table, "entry_point = gamedata" and a file whose CRC is wrong.
void TestArchive()
{
    namespace fs = std::filesystem;
    const fs::path root = fs::temp_directory_path() / "noolith_archive_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    Bytes db;
    auto u16 = [&](std::uint16_t v) { db.push_back(static_cast<std::uint8_t>(v)); db.push_back(static_cast<std::uint8_t>(v >> 8)); };
    auto u32 = [&](std::uint32_t v) { u16(static_cast<std::uint16_t>(v)); u16(static_cast<std::uint16_t>(v >> 16)); };
    auto bytes = [&](const std::string& t) { db.insert(db.end(), t.begin(), t.end()); };
    const std::string content = "[a]\nb = c\n", name = "configs\\x.ltx";
    u32(0); // chunk 0: file data
    u32(static_cast<std::uint32_t>(content.size()));
    const std::uint32_t offset = static_cast<std::uint32_t>(db.size());
    bytes(content);
    u32(1); // chunk 1: plain file table
    u32(static_cast<std::uint32_t>(2 + 16 + name.size()));
    u16(static_cast<std::uint16_t>(16 + name.size()));
    u32(static_cast<std::uint32_t>(content.size()));
    u32(static_cast<std::uint32_t>(content.size()));
    u32(Crc32(reinterpret_cast<const std::uint8_t*>(content.data()), content.size()) ^ 1u); // wrong CRC
    bytes(name);
    u32(offset);
    const std::string header = "[header]\nauto_load = true\nentry_point = gamedata\n";
    u32(666);
    u32(static_cast<std::uint32_t>(header.size()));
    bytes(header);
    WriteFileAtomic(root / "gamedata.db0", db.data(), db.size());

    GameInstall install;
    install.root = root;
    const VirtualFileSystem vfs(install);
    const VfsFile* f = vfs.Find("configs\\x.ltx");
    const Bytes data = f ? vfs.Read(*f) : Bytes{};
    Check(f && !vfs.Archives().empty() && vfs.Archives()[0]->EntryPoint() == "gamedata" &&
              std::string(data.begin(), data.end()) == content && vfs.CrcMismatches().size() == 1,
        "archive: header after the table, bare gamedata entry point, wrong CRC read anyway");
    fs::remove_all(root, ec);
}

// An archive holding one file, auto-loaded into gamedata\ (CLocatorAPI's layout: data, file table, header).
void WriteTestArchive(const std::filesystem::path& file, const std::string& name, const std::string& content)
{
    Bytes db;
    auto u16 = [&](std::uint16_t v) { db.push_back(static_cast<std::uint8_t>(v)); db.push_back(static_cast<std::uint8_t>(v >> 8)); };
    auto u32 = [&](std::uint32_t v) { u16(static_cast<std::uint16_t>(v)); u16(static_cast<std::uint16_t>(v >> 16)); };
    auto bytes = [&](const std::string& t) { db.insert(db.end(), t.begin(), t.end()); };
    const std::string header = "[header]\nauto_load = true\nentry_point = $fs_root$\\gamedata\\\n";
    u32(666);
    u32(static_cast<std::uint32_t>(header.size()));
    bytes(header);
    u32(0);
    u32(static_cast<std::uint32_t>(content.size()));
    const std::uint32_t offset = static_cast<std::uint32_t>(db.size());
    bytes(content);
    u32(1);
    u32(static_cast<std::uint32_t>(2 + 16 + name.size()));
    u16(static_cast<std::uint16_t>(16 + name.size()));
    u32(static_cast<std::uint32_t>(content.size()));
    u32(static_cast<std::uint32_t>(content.size()));
    u32(Crc32(reinterpret_cast<const std::uint8_t*>(content.data()), content.size()));
    bytes(name);
    u32(offset);
    std::filesystem::create_directories(file.parent_path());
    WriteFileAtomic(file, db.data(), db.size());
}

// Anomaly: recognised by its launcher, its version from the update notes, and its archives
// mounted in fsgame.ltx's order (db\ and its subfolders), so db\patches\ overrides db\configs\.
void TestAnomalyInstall()
{
    namespace fs = std::filesystem;
    const fs::path root = fs::temp_directory_path() / "noolith_anomaly_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "bin");
    const std::string fsgame =
        "; comment\n"
        "$app_data_root$   = true  | false | $fs_root$  | appdata\\\n"
        "$arch_dir$        = false | false | $fs_root$  | db\\\n"
        "$arch_dir_configs$ = false | false | $arch_dir$ | configs\\\n"
        "$arch_dir_patches$ = false | true  | $arch_dir$ | patches\\\n"
        "$game_data$       = true  | true  | $fs_root$  | gamedata\\\n";
    WriteFileAtomic(root / "fsgame.ltx", fsgame.data(), fsgame.size());
    WriteFileAtomic(root / "AnomalyLauncher.exe", "", 0);
    WriteFileAtomic(root / "changes151to152.txt", "", 0);
    WriteFileAtomic(root / "changes152to153.txt", "", 0);
    WriteTestArchive(root / "db" / "configs" / "configs.db0", "configs\\x.ltx", "base");
    WriteTestArchive(root / "db" / "patches" / "fix.db0", "configs\\x.ltx", "patched");
    WriteTestArchive(root / "db" / "files.db0", "files\\y.txt", "y");
    WriteTestArchive(root / "db" / "unlisted" / "skip.db0", "configs\\z.ltx", "z"); // no fsgame.ltx line

    const auto install = IdentifyInstall(root);
    Check(install && install->game == Game::Anomaly && install->patch == "1.5.3" && InstallName(*install) == "anomaly",
        "anomaly: recognised, version 1.5.3 from the update notes, data folder 'anomaly'");
    if (!install)
        return;
    const auto order = VirtualFileSystem::ArchivesInMountOrder(*install);
    auto name = [](const fs::path& p) { return PathToUtf8(p.filename()); };
    Check(order.size() == 3 && name(order[0]) == "files.db0" && name(order[1]) == "configs.db0" && name(order[2]) == "fix.db0",
        "anomaly: archives mounted in fsgame.ltx order, folders it doesn't name left out");
    const VirtualFileSystem vfs(*install);
    const VfsFile* f = vfs.Find("configs\\x.ltx");
    const Bytes data = f ? vfs.Read(*f) : Bytes{};
    Check(std::string(data.begin(), data.end()) == "patched" && vfs.Find("files\\y.txt") && !vfs.Find("configs\\z.ltx"),
        "anomaly: a later archive (patches) overrides an earlier one");
    Check(VirtualFileSystem::GameDataFolder(*install) == root / "gamedata", "anomaly: gamedata folder from $game_data$");
    fs::remove_all(root, ec);
}

// manifest.json: data is current only when every step ran completely at this version.
void TestManifest()
{
    namespace fs = std::filesystem;
    const fs::path root = fs::temp_directory_path() / "noolith_manifest_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "game" / "gamedata" / "configs");
    const std::string ltx = "[section]\nkey = value\n";
    WriteFileAtomic(root / "game" / "gamedata" / "configs" / "test.ltx", ltx.data(), ltx.size());
    GameInstall install;
    install.root = root / "game";
    const VirtualFileSystem vfs(install);
    const fs::path out = root / "out";

    Check(ReadDataStatus(out).state == DataState::Missing, "manifest: missing");

    ConversionOptions options;
    options.enhanceTextures = false;
    options.steps = StepText;
    ConvertInstall(vfs, out, options);
    DataStatus status = ReadDataStatus(out);
    Check(status.state == DataState::Outdated && status.outdatedSteps == (StepRequired & ~StepText) &&
              fs::exists(out / "configs" / "test.ltx"),
        "manifest: one step run is not current");

    options.steps = StepAll;
    ConvertInstall(vfs, out, options);
    status = ReadDataStatus(out);
    Check(status.state == DataState::Current && status.converter == kConverterVersion, "manifest: full run is current");

    options.steps = StepModels;
    options.pattern = "meshes\\dynamics\\*";
    ConvertInstall(vfs, out, options);
    Check(ReadDataStatus(out).state == DataState::Current, "manifest: pattern run over current data stays current");

    // The install changes (a patch, a mod): every step was converted from it as it was.
    const std::string before = VirtualFileSystem::SourceFingerprint(install);
    Check(before.size() == 16 && before == VirtualFileSystem::SourceFingerprint(install), "fingerprint: 16 hex digits, the same twice");
    Check(ReadDataStatus(out, before).state == DataState::Current, "fingerprint: unchanged install is current");
    const std::string modded = "[section]\nkey = modded value\n";
    WriteFileAtomic(root / "game" / "gamedata" / "configs" / "test.ltx", modded.data(), modded.size());
    const std::string after = VirtualFileSystem::SourceFingerprint(install);
    Check(!after.empty() && after != before, "fingerprint: an edited loose file changes it");
    status = ReadDataStatus(out, after);
    Check(status.state == DataState::Outdated && status.sourceChanged && status.outdatedSteps == StepRequired,
        "fingerprint: changed install makes every step outdated");
    Check(ReadDataStatus(out).state == DataState::Current && !ReadDataStatus(out).sourceChanged, "fingerprint: not compared when not given");
    {
        const VirtualFileSystem changed(install);
        options.steps = StepModels; // still limited to meshes\dynamics\*: the rest of the step is from before
        ConvertInstall(changed, out, options);
        status = ReadDataStatus(out, after);
        Check(status.state == DataState::Outdated && (status.outdatedSteps & StepModels), "fingerprint: a limited run over a changed install is not complete");
        options.steps = StepAll;
        options.pattern = "*";
        ConvertInstall(changed, out, options);
        status = ReadDataStatus(out, after);
        Check(status.state == DataState::Current && !status.sourceChanged, "fingerprint: a full run over the changed install is current");
        Check(ReadDataStatus(out, before).state == DataState::Outdated, "fingerprint: recorded per step");
        const std::string text = ReadTextFile(out / "configs" / "test.ltx");
        Check(text.find("modded") != std::string::npos, "fingerprint: the changed file was converted again");
    }
    // ConvertedFrom: the test folder isn't a recognised install.
    Check(!ConvertedFrom(out), "fingerprint: no install for a folder that isn't one");

    // An interrupted run: the steps it was redoing are out until they finish.
    const std::string inProgress = "{\"format\": \"noolith-converted-data\", \"manifestVersion\": 2, \"inProgress\": true, \"steps\": {"
        "\"text\": {\"converter\": \"" + std::string(kConverterVersion) + "\", \"complete\": true}}}";
    WriteFileAtomic(out / "manifest.json", inProgress.data(), inProgress.size());
    Check(ReadDataStatus(out).state == DataState::Outdated, "manifest: interrupted run is not current");

    // Manifests from before per-step versions.
    auto oldManifest = [&](const std::string& version, bool allSteps) {
        std::string text = "{\"format\": \"noolith-converted-data\", \"converter\": \"" + version + "\", \"steps\": {";
        const char* names[] = {"animations", "copy", "levels", "models", "physics", "text", "textures"};
        bool first = true;
        for (const char* name : names)
        {
            if (!allSteps && std::string(name) != "text")
                continue;
            text += std::string(first ? "" : ", ") + "\"" + name + "\": {\"converted\": 1, \"failed\": 0, \"bytes\": 1}";
            first = false;
        }
        text += "}}";
        WriteFileAtomic(out / "manifest.json", text.data(), text.size());
        return ReadDataStatus(out);
    };
    status = oldManifest("0.4.0", true);
    Check(status.state == DataState::Outdated && status.outdatedSteps == (StepModels | StepLevels | StepCopy),
        "manifest: old 0.4.0 data redoes only the steps whose output changed");
    Check(oldManifest(kConverterVersion, true).state == DataState::Current && oldManifest(kConverterVersion, false).state == DataState::Outdated,
        "manifest: old layout at this version");
    fs::remove_all(root, ec);
}

void TestIni()
{
    // #includes come from these files instead of the disk; wildcards list them.
    const std::map<std::string, std::string> files = {
        {"cfg/base.ltx", "[base]\nhealth = 100\nname = base\n"},
        {"cfg/items/b.ltx", "[item_b]:base\nname = b\n"},
        {"cfg/items/a.ltx", "[item_a]:base\nname = a\n"},
    };
    const Ini::ReadFileFn read = [&files](const std::string& path, std::string& text) {
        auto it = files.find(path);
        if (it == files.end())
            return false;
        text = it->second;
        return true;
    };
    const Ini::ListFilesFn list = [&files](const std::string& folder, const std::string& mask) {
        std::vector<std::string> names;
        for (const auto& [path, text] : files)
            if (path.rfind(folder, 0) == 0 && path.find('/', folder.size()) == std::string::npos &&
                WildcardMatch(mask, path.substr(folder.size())))
                names.push_back(path.substr(folder.size()));
        return names;
    };
    const std::string text =
        "#include \"base.ltx\"\n"
        "#include \"items\\*.ltx\"\n"
        "[Main] ; comment\n"
        "zeta = 1 // another comment\n"
        "alpha = 2, 3 , 4\n"
        "alpha = 5\n"
        "flag\n"
        "name = main\n"
        "empty =\n"
        "text = \"two\n"
        "lines\"\n"
        "[child]:main, base\n"
        "zeta = 9\n";
    const Ini ini(text, "cfg", read, list);

    Check(ini.SectionExist("MAIN") && ini.FindSection("main")->name == "main", "ini: section names in lower case");
    const Ini::Item* first = nullptr;
    const Ini::Item* last = nullptr;
    Check(ini.LineCount("main") == 6 && ini.ReadLine("main", 0, first) && first->name == "alpha" &&
              ini.ReadLine("main", 5, last) && last->name == "zeta",
        "ini: lines sorted by name, a repeated name once");
    Check(ini.ReadString("main", "alpha") && *ini.ReadString("main", "alpha") == "5", "ini: a repeated name keeps its last value");
    Check(ini.ReadString("main", "zeta") && *ini.ReadString("main", "zeta") == "1", "ini: ';' and '//' comments");
    Check(ini.LineExist("main", "flag") && !ini.ReadString("main", "flag") && !ini.ReadString("main", "empty"),
        "ini: lines without a value");
    Check(ini.ReadString("main", "text") && *ini.ReadString("main", "text") == "\"two\r\nlines\"", "ini: quoted value over two lines");
    Check(ini.ReadString("child", "zeta") && *ini.ReadString("child", "zeta") == "9" && ini.ReadString("child", "health") &&
              *ini.ReadString("child", "name") == "base",
        "ini: [s]:parents inheritance, the later parent wins");
    Check(ini.ReadString("item_a", "health") && *ini.ReadString("item_a", "name") == "a" && ini.SectionExist("item_b"),
        "ini: #include with a wildcard");
    Check(!ini.ReadString("main", "ALPHA"), "ini: line names are case-sensitive");
    Check(ItemCount("a, b,c") == 3 && GetItem("a, b,c", 1) == "b", "ini: _GetItemCount / _GetItem");
}

bool NearVec(const WeatherVec3& v, float x, float y, float z, float tolerance = 1e-3f)
{
    return std::fabs(v.x - x) < tolerance && std::fabs(v.y - y) < tolerance && std::fabs(v.z - z) < tolerance;
}

WeatherKey MakeTestKey(float hours, float fog, const char* sky, const char* ambient)
{
    WeatherKey k;
    k.time = hours * 3600.0f;
    k.fogDistance = fog;
    k.sunColor = {fog / 1000.0f, 0, 0};
    k.skyTexture = sky;
    k.ambient = ambient;
    k.ownSunDir = true;
    k.sunDir = DirectionFromHP(0, -1.0f);
    return k;
}

void TestWeatherBlending()
{
    float seconds = 0;
    Check(ParseGameTime("9:00:00", seconds) && seconds == 32400.0f && ParseGameTime("21:30", seconds) && seconds == 77400.0f &&
              !ParseGameTime("sky", seconds) && !ParseGameTime("1:2:3:4", seconds),
        "weather: hh:mm:ss times");
    Check(Near(WeatherTimeWeight(23.5f * 3600, 23 * 3600, 0), 0.5f) && Near(WeatherTimeWeight(6 * 3600, 9 * 3600, 10 * 3600), 0.0f),
        "weather: TimeWeight across midnight, 0 outside");

    WeatherCycle cycle;
    cycle.SetWeather("test", {MakeTestKey(0, 100, "sky0", "night"), MakeTestKey(12, 300, "sky12", "day"), MakeTestKey(23, 500, "", "late")}, true);
    WeatherMix m = cycle.Evaluate(3 * 3600);
    Check(Near(m.fogDistance, 150) && Near(m.blend, 0.25f) && m.skyTexture[0] == "sky0" && m.skyTexture[1] == "sky12" && m.ambient == "night",
        "weather: hours blended linearly, both skies");
    Check(Near(m.fogNear, 0.85f * 150) && Near(m.fogFar, 0.99f * 150) && Near(m.sunColor.x, 0.15f),
        "weather: fog_near / fog_far, own sun keeps its colour");
    Check(NearVec(m.sunDir, 0, std::sin(-1.0f), std::cos(-1.0f)), "weather: both hours' own sun_dir");
    m = cycle.Evaluate(9 * 3600);
    Check(m.ambient == "day", "weather: the nearer hour's ambient");

    cycle.Invalidate();
    m = cycle.Evaluate(23.5f * 3600);
    Check(Near(m.fogDistance, 300) && Near(m.blend, 0.5f) && m.skyTexture[0] == "sky0" && m.skyTexture[1] == "sky0",
        "weather: across midnight; one sky missing gives the nearer hour's in both");

    // A gradual change keeps the hour being blended to; the new weather's follow from there.
    cycle.Invalidate();
    cycle.Evaluate(6 * 3600); // blending 00:00 -> 12:00
    cycle.SetWeather("other", {MakeTestKey(0, 2000, "o0", "o"), MakeTestKey(18, 4000, "o18", "o")}, false);
    m = cycle.Evaluate(9 * 3600);
    Check(Near(m.fogDistance, 100 + 200 * 0.75f) && m.skyTexture[1] == "sky12", "weather: gradual change: the old hours until the next");
    m = cycle.Evaluate(15 * 3600);
    Check(Near(m.fogDistance, 300 + (4000 - 300) * 0.5f) && m.skyTexture[0] == "sky12" && m.skyTexture[1] == "o18",
        "weather: gradual change: from the old hour into the new weather's next");
    cycle.SetWeather("other", cycle.Keys(), true);
    m = cycle.Evaluate(15 * 3600);
    Check(Near(m.fogDistance, 2000 + 2000 * (15.0f / 18.0f)), "weather: forced change at once");

    const std::vector<std::pair<std::string, float>> graph = {{"a", 0.4f}, {"b", 0.4f}, {"c", 0.2f}};
    Check(*PickDynamicWeather(graph, 0.0f) == "a" && *PickDynamicWeather(graph, 0.5f) == "b" && *PickDynamicWeather(graph, 0.99f) == "c" &&
              !PickDynamicWeather({}, 0.5f),
        "weather: get_next_state by chance");
    Check(WeatherHourChanged(3599, 3601) && !WeatherHourChanged(3601, 7199) && WeatherHourChanged(86399, 1), "weather: new hour");
}

void TestSunDirection()
{
    // Fvector::setHP: heading 90 degrees turns forward (+z) to -x.
    Check(NearVec(DirectionFromHP(1.5707963f, 0), -1, 0, 0) && NearVec(DirectionFromHP(0, -1.5707963f), 0, -1, 0), "sun: setHP");

    // Worked out from calculate_dynamic_sun_dir in double precision (latitude 50.27, longitude -30.4).
    float blend = 0;
    WeatherVec3 d = DynamicSunDirection(12 * 3600, 0, blend);
    Check(NearVec(d, 0.476552f, -0.805422f, -0.352410f) && Near(blend, 1), "sun: dynamic sun at 12:00");
    d = DynamicSunDirection(18.5f * 3600, 0, blend);
    Check(NearVec(d, -0.841319f, -0.539538f, -0.032888f) && Near(blend, 1), "sun: dynamic sun at 18:30");
    d = DynamicSunDirection(3 * 3600, 0, blend);
    Check(NearVec(d, 0.227169f, -0.017452f, 0.973699f) && Near(blend, 0), "sun: below the horizon held at 1 degree, faded out");
    d = DynamicSunDirection(12 * 3600, 1.5707963f, blend);
    Check(NearVec(d, -0.352410f, -0.805422f, -0.476552f), "sun: sun_azimuth turns it");

    // Without their own sun_dir (Call of Pripyat), the hours use the dynamic sun, its colour faded.
    WeatherKey night = MakeTestKey(0, 1000, "", ""), day = MakeTestKey(12, 1000, "", "");
    night.ownSunDir = day.ownSunDir = false;
    WeatherCycle cycle;
    cycle.SetWeather("cop", {night, day}, true);
    const WeatherMix m = cycle.Evaluate(3 * 3600);
    Check(NearVec(m.sunDir, 0.227169f, -0.017452f, 0.973699f) && Near(m.sunColor.x, 0), "sun: dynamic sun in the blend");
}

void TestWeatherConfigs()
{
    namespace fs = std::filesystem;
    // Shadow of Chernobyl style, written here.
    const fs::path root = fs::temp_directory_path() / "noolith_weather_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "config" / "weathers");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    write(root / "config" / "weathers" / "environment.ltx",
        "#include \"weather_default.ltx\"\n"
        "[weathers]\nDefault = sect_default\n"
        "[amb_day]\nsounds = ambient\\a1, ambient\\a2\nsound_dist = 50, 20\nsound_period = 3, 6\n");
    write(root / "config" / "weathers" / "weather_default.ltx",
        "[sect_default]\n12:00:00 = w12\n00:00:00 = w0\n"
        "[w_base]\nsky_texture = sky\\sky_1\nsky_color = 1, 0.8, 0.6\nfog_distance = 400\nfog_density = 0.5\n"
        "hemi_color = 0.2, 0.3, 0.4\nclouds_color = 1, 1, 1, 0.5, 2\nsun_dir = -30, 45\n"
        "[w0]:w_base\nenv_ambient = Amb_Day\nsun_color = 0, 0, 0\n"
        "[w12]:w_base\nenv_ambient = amb_day\nsun_color = 1, 1, 1\nsky_rotation = 90\n");
    write(root / "config" / "alife.ltx", "[alife]\ntime_factor = 12 ; faster\nstart_time = 06:30:00\n");
    const WeatherConfigs soc(PathToUtf8(root / "config"));
    const std::vector<WeatherKey> keys = soc.Load("DEFAULT");
    Check(soc.Names() == std::vector<std::string>{"default"} && keys.size() == 2 && keys[0].time == 0 && keys[1].time == 43200,
        "weathers (ShoC style): [weathers] cycle, hours sorted");
    if (keys.size() == 2)
    {
        const WeatherKey& k = keys[1];
        Check(Near(k.skyColor.x, 0.5f) && Near(k.skyColor.z, 0.3f) && k.skyTexture == "sky\\sky_1" && Near(k.hemiColor.y, 0.3f) &&
                  Near(k.skyRotation, 1.5707963f) && Near(k.fogDistance, 400) && k.ambient == "amb_day" && keys[0].ambient == "amb_day",
            "weathers (ShoC style): hour values, inherited, sky_color halved");
        Check(Near(k.cloudsColor.x, 1.0f) && Near(k.cloudsColor.w, 0.5f), "weathers: clouds_color x 0.5 x multiplier");
        const float p = -30 * 3.14159265f / 180, h = 45 * 3.14159265f / 180;
        Check(k.ownSunDir && NearVec(k.sunDir, -std::cos(p) * std::sin(h), std::sin(p), std::cos(p) * std::cos(h)), "weathers: sun_dir = pitch, heading");
    }
    const std::vector<WeatherSoundChannel> channels = soc.AmbientChannels("amb_day");
    Check(channels.size() == 1 && channels[0].sounds.size() == 2 && channels[0].sounds[1] == "ambient\\a2" && Near(channels[0].minDistance, 20) &&
              Near(channels[0].maxDistance, 50) && channels[0].period[0] == 3000 && channels[0].period[3] == 6000,
        "ambient (ShoC style): the set is its channel, two-value period in seconds");
    const GameClock clock = soc.Clock();
    Check(Near(clock.timeFactor, 12) && Near(clock.startTime, 6.5f * 3600), "alife.ltx: time_factor, start_time");
    Check(soc.DynamicWeatherGraph().empty(), "weathers (ShoC style): no dynamic weather");
    fs::remove_all(root, ec);

    // Call of Pripyat: the converted sample configs, if they're here.
    const char* sample = std::getenv("NOOLITH_TEST_COP_CONFIGS");
    const std::string cop = sample ? sample : "/mnt/user-data/uploads/S.T.A.L.K.E.R ATOMIC mod development/Noolith/ConvertedData/cop_original/configs";
    if (!fs::exists(PathFromUtf8(cop + "/environment/weathers/default_clear.ltx"), ec))
    {
        std::cout << "  skip  Call of Pripyat sample configs (set NOOLITH_TEST_COP_CONFIGS)\n";
        return;
    }
    const WeatherConfigs configs(cop);
    const std::vector<std::string> names = configs.Names();
    Check(std::find(names.begin(), names.end(), "default_clear") != names.end(), "weathers (CoP): default_clear listed");
    const std::vector<WeatherKey> clear = configs.Load("default_clear");
    Check(clear.size() == 24 && std::is_sorted(clear.begin(), clear.end(), [](const WeatherKey& a, const WeatherKey& b) { return a.time < b.time; }),
        "weathers (CoP): 24 hours, sorted");
    if (clear.size() == 24)
    {
        const WeatherKey& k = clear[0];
        Check(k.time == 0 && k.ambient == "night" && Near(k.fogDistance, 350) && Near(k.fogDensity, 0.9f) && Near(k.hemiColor.x, 0.05f) &&
                  Near(k.skyColor.x, 0.175f) && k.skyTexture == "sky\\sky_13_cube_night" && k.cloudsTexture == "sky\\sky_oblaka" && !k.ownSunDir,
            "weathers (CoP): 00:00:00 values");
        Check(Near(clear[1].cloudsColor.w, 1.0f) && Near(clear[1].cloudsColor.x, 0.0f), "weathers (CoP): clouds_color without a multiplier");
    }
    const GameClock copClock = configs.Clock();
    Check(Near(copClock.timeFactor, 10) && Near(copClock.startTime, 9 * 3600), "alife.ltx (CoP): time_factor 10, start 9:00");
    const auto graph = configs.DynamicWeatherGraph();
    Check(!graph.empty() && std::find_if(graph.begin(), graph.end(), [](const auto& s) { return s.first == "default_clear" && Near(s.second, 0.4f); }) != graph.end(),
        "dynamic_weather_graphs (CoP): clear -> default_clear, 0.4");

    WeatherCycle cycle;
    cycle.SetWeather("default_clear", clear, true);
    const WeatherMix noon = cycle.Evaluate(12 * 3600);
    Check(noon.sunDir.y < 0 && noon.sunColor.x > 0 && !noon.skyTexture[0].empty(), "weathers (CoP): noon has a sun and a sky");
}

void TestGame(const char* folder)
{
    auto install = IdentifyInstall(PathFromUtf8(folder));
    Check(install.has_value(), "identify NOOLITH_TEST_GAME");
    if (!install)
        return;
    std::cout << "  " << ToString(install->game) << " - " << ToString(install->edition) << "\n";

    const VirtualFileSystem vfs(*install);
    std::size_t ok = 0, failed = 0;
    for (const auto& [path, file] : vfs.Files())
    {
        try
        {
            bool crcMatches = true;
            vfs.Read(file, &crcMatches);
            if (!crcMatches)
                throw std::runtime_error(path + ": CRC mismatch");
            ++ok;
        }
        catch (const std::exception& e)
        {
            if (failed++ < 10)
                std::cout << "    " << e.what() << "\n";
        }
    }
    std::cout << "  " << ok << " files read, " << failed << " failed\n";
    Check(failed == 0 && ok > 0, "every file decompresses with a matching CRC");
}
} // namespace

void TestUiSocTextures()
{
    // Shadow of Chernobyl's texture descriptions: no textures_descr folder, a file per texture in
    // configs/ui with <file_name> under the root (CUITextureMaster::ParseShTexInfo's other form).
    namespace fs = std::filesystem;
    using namespace noolith::ui;
    const fs::path root = fs::temp_directory_path() / "noolith_ui_soc_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "configs" / "ui");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    write(root / "configs" / "ui" / "ui_iconstotal.xml",
        "<ui_texture>\n    <file_name>ui\\ui_iconsTotal</file_name>\n"
        "    <texture id=\"ui_iconsTotal_found_money\" x=\"0\" y=\"0\" width=\"83\" height=\"47\" />\n"
        "    <texture id=\"ui_iconsTotal_locations\" x=\"83\" y=\"47\" width=\"83\" height=\"47\" />\n</ui_texture>\n");
    write(root / "configs" / "ui" / "ui_common.xml", "<ui_texture><file_name>ui\\ui_common</file_name><texture id=\"ui_iconsTotal_found_money\" x=\"5\" y=\"5\" width=\"1\" height=\"1\"/></ui_texture>\n");
    write(root / "configs" / "ui" / "inventory.xml", "<w><texture id=\"not_a_description\" x=\"0\" y=\"0\" width=\"1\" height=\"1\"/></w>\n");
    TextureMaster textures;
    textures.Load(DiskFileSystem(PathToUtf8(root)));
    const TextureInfo* locations = textures.Find("ui_iconsTotal_locations");
    Check(locations && locations->file == "ui\\ui_iconsTotal" && locations->rect.x1 == 83 && locations->rect.y1 == 47 && locations->rect.x2 == 166 &&
            locations->rect.y2 == 94,
        "ui textures (SoC): a description file of its own, file and rectangle");
    Check(textures.Find("ui_iconsTotal_found_money") && textures.Find("ui_iconsTotal_found_money")->file == "ui\\ui_common",
        "ui textures (SoC): the first file by name keeps an id another file also has");
    Check(!textures.Find("not_a_description"), "ui textures (SoC): a window layout is not a description");
    fs::remove_all(root, ec);
}

void TestUiSearch()
{
    // The search window (CUIActorMenu's dead body search mode) on a layout of its own.
    namespace fs = std::filesystem;
    using namespace noolith::ui;
    using namespace noolith::game;
    const fs::path root = fs::temp_directory_path() / "noolith_ui_search_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "configs" / "ui");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    write(root / "configs" / "ui" / "actor_menu.xml",
        "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>\n"
        "<left_background x=\"0\" y=\"0\" width=\"330\" height=\"768\"/>\n"
        "<partner_ch_info x=\"11\" y=\"10\" width=\"321\" height=\"89\"><name_static x=\"10\" y=\"18\" width=\"140\" height=\"16\"/>"
        "<community_static x=\"10\" y=\"36\" width=\"140\" height=\"14\"/><icon x=\"197\" y=\"1\" width=\"123\" height=\"87\"><deadbody r=\"255\" g=\"160\" b=\"160\" a=\"205\"/></icon></partner_ch_info>\n"
        "<partner_weight x=\"300\" y=\"738\" width=\"45\" height=\"14\"/>\n"
        "<dragdrop_trash x=\"0\" y=\"0\" width=\"340\" height=\"768\" cell_width=\"340\" cell_height=\"768\" rows_num=\"1\" cols_num=\"1\"/>\n"
        "<dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" cell_width=\"41\" cell_height=\"41\" rows_num=\"14\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/>\n"
        "<dragdrop_deadbody_bag x=\"20\" y=\"119\" width=\"306\" height=\"574\" cell_width=\"41\" cell_height=\"41\" rows_num=\"14\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/>\n"
        "<takeall_button x=\"16\" y=\"695\" width=\"312\" height=\"24\"/>\n<exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"/>\n</w>\n");
    const std::string ltx =
        "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n"
        "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\n"
        "[quest_papers]\nclass = II_DOC\ninv_grid_x = 1\ninv_grid_y = 1\nquest_item = true\ninv_weight = 0.1\n"
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);
    Actor actor;
    actor.NewGame(catalogue, nullptr);

    // A body with a box of rounds and a medkit; the test's host moves the items as a game would.
    struct Body : SearchPartner
    {
        Actor* actor = nullptr;
        const ItemCatalogue* catalogue = nullptr;
        std::vector<std::unique_ptr<Item>> held;
        bool takes = true;
        void Hold(const std::string& section)
        {
            auto item = std::make_unique<Item>();
            item->id = static_cast<std::uint32_t>(9000 + held.size());
            item->section = section;
            item->info = catalogue->Get(section);
            held.push_back(std::move(item));
        }
        std::vector<Item*> Items() override
        {
            std::vector<Item*> out;
            for (auto& i : held)
                out.push_back(i.get());
            return out;
        }
        void Take(Item* item) override
        {
            for (auto it = held.begin(); it != held.end(); ++it)
                if (it->get() == item)
                {
                    actor->inventory.Add(item->section, false);
                    held.erase(it);
                    return;
                }
        }
        bool Give(Item* item) override
        {
            if (!takes)
                return false;
            Hold(item->section);
            actor->inventory.Remove(item);
            return true;
        }
    } body;
    body.actor = &actor;
    body.catalogue = &catalogue;
    body.name = "Spartacus";
    body.Hold("ammo_9x18");
    body.Hold("medkit");

    Context ctx;
    ctx.Load(DiskFileSystem(PathToUtf8(root)), 1024.0f, 768.0f);
    DialogHolder* holder = CurrentDialogHolder();
    {
        GameUi game;
        game.Init();
        game.SetActor(&actor);
        ActorMenu* menu = game.GetActorMenu();
        Check(menu != nullptr, "ui search: the actor menu's layout loads");
        if (menu)
        {
            int closed = 0;
            game.onSearchClosed = [&closed] { ++closed; };
            const std::size_t before = actor.inventory.Count();
            auto doubleClick = [&](float x, float y) {
                ctx.cursor = Vec2(x, y);
                // As the mouse sends it, a frame after it moved there (the windows learn where the
                // cursor is in their update): the first click, then the second as a double click.
                game.OnFrame();
                menu->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_DOWN);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_UP);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_DB_CLICK);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_UP);
                game.OnFrame();
            };
            game.ShowInventory(true);
            Check(game.IsInventoryShown() && !game.IsSearchShown(), "ui search: the inventory is not a search");
            game.ShowSearch(&body);
            game.OnFrame();
            Check(game.IsSearchShown() && menu->Search() == &body, "ui search: a search opens over the inventory");
            // Their list: the box of rounds first (by section), then the medkit; a double click takes one.
            doubleClick(40.0f, 139.0f);
            Check(body.held.size() == 1 && body.held[0]->section == "medkit" && actor.inventory.Count() == before + 1 && actor.inventory.FindSection("ammo_9x18"),
                "ui search: a double click on their thing takes it");
            // The actor's backpack: a double click gives it back.
            doubleClick(722.0f, 139.0f);
            Check(body.held.size() == 2 && actor.inventory.Count() == before && !actor.inventory.FindSection("ammo_9x18"),
                "ui search: a double click in the backpack gives it to them");
            // A quest item stays with the actor (ToDeadBodyBag).
            actor.inventory.Add("quest_papers", false);
            menu->UpdateContents();
            doubleClick(722.0f, 139.0f);
            Check(body.held.size() == 2 && actor.inventory.FindSection("quest_papers"), "ui search: a quest item can't be given");
            // Take all.
            ctx.cursor = Vec2(172.0f, 707.0f);
            game.OnFrame();
            menu->OnMouseAction(172.0f, 707.0f, WINDOW_MOUSE_MOVE);
            menu->OnMouseAction(172.0f, 707.0f, WINDOW_LBUTTON_DOWN);
            menu->OnMouseAction(172.0f, 707.0f, WINDOW_LBUTTON_UP);
            game.OnFrame();
            Check(body.held.empty() && actor.inventory.FindSection("ammo_9x18") && actor.inventory.FindSection("medkit"), "ui search: Take all takes everything");
            // Someone who takes nothing.
            body.takes = false;
            doubleClick(722.0f, 139.0f);
            Check(body.held.empty(), "ui search: nothing goes to someone who takes nothing");
            Check(closed == 0, "ui search: not closed yet");
            game.ShowInventory(false);
            game.OnFrame();
            Check(closed == 1 && menu->Search() == nullptr && !game.IsSearchShown(), "ui search: closing ends the search, told once");
            game.OnFrame();
            game.ShowInventory(true);
            Check(closed == 1 && game.IsInventoryShown() && !game.IsSearchShown(), "ui search: the next opening is the inventory");
            game.ShowInventory(false);
        }
    }
    SetCurrentDialogHolder(holder);
    fs::remove_all(root, ec);
}

void TestPostProcess()
{
    // Post-process effectors: a .ppe's curves and the sum of those playing.
    using namespace noolith::game;
    std::vector<std::uint8_t> file;
    auto put = [&file](const void* data, std::size_t size) { file.insert(file.end(), static_cast<const std::uint8_t*>(data), static_cast<const std::uint8_t*>(data) + size); };
    auto u8 = [&](std::uint8_t v) { put(&v, 1); };
    auto u16 = [&](std::uint16_t v) { put(&v, 2); };
    auto u32 = [&](std::uint32_t v) { put(&v, 4); };
    auto f32 = [&](float v) { put(&v, 4); };
    // An envelope of line keys (shape 3; the seven packed floats are zero: 32768 of 65535 over -32..32).
    auto envelope = [&](std::initializer_list<std::pair<float, float>> keys) {
        u8(1);
        u8(1);
        u16(static_cast<std::uint16_t>(keys.size()));
        for (const auto& [time, value] : keys)
        {
            f32(value);
            f32(time);
            u8(3);
            for (int i = 0; i < 7; ++i)
                u16(32768);
        }
    };
    auto color = [&](std::initializer_list<std::pair<float, float>> keys) {
        f32(0.0f);
        envelope(keys);
        envelope(keys);
        envelope(keys);
    };
    u32(2);
    color({});                           // base
    color({{0.0f, 0.0f}, {2.0f, 0.5f}}); // add: up to half over two seconds
    color({});                           // grey colour
    envelope({{0.0f, 0.0f}, {2.0f, 1.0f}}); // gray
    envelope({});                           // blur
    envelope({{0.0f, 0.02f}});              // duality h
    envelope({});
    envelope({});
    envelope({});
    envelope({});
    envelope({});                           // colour map influence
    u8(0);

    auto animation = std::make_shared<PostProcessAnimation>();
    Check(animation->Load(file.data(), file.size()) && animation->Length() == 2.0f, "post-process: a .ppe file loads, its length is its longest curve's");
    Check(!PostProcessAnimation().Load(file.data(), 20), "post-process: a cut file doesn't load");
    const PostProcessInfo half = animation->Evaluate(1.0f);
    Check(std::fabs(half.colorAdd[0] - 0.25f) < 1e-3f && std::fabs(half.gray - 0.5f) < 1e-3f && half.colorBase[1] == 0.5f && std::fabs(half.dualityH - 0.02f) < 1e-3f &&
              half.noiseGrain == 1.0f && half.noiseFps == 10.0f,
        "post-process: the curves at a time, the identity for those without keys");
    Check(PostProcessInfo().IsIdentity() && !half.IsIdentity(), "post-process: the identity changes nothing");

    Envelope tcb;
    tcb.keys = {{0.0f, 0.0f, Envelope::Tcb}, {1.0f, 1.0f, Envelope::Tcb}, {0.0f, 2.0f, Envelope::Tcb}};
    Check(tcb.Evaluate(1.0f) == 1.0f && tcb.Evaluate(0.5f) > 0.5f && tcb.Evaluate(0.5f) < 1.0f && tcb.Evaluate(5.0f) == 0.0f, "post-process: a TCB envelope curves through its keys and holds its ends");
    tcb.behavior[1] = Envelope::Repeat;
    Check(std::fabs(tcb.Evaluate(3.0f) - 1.0f) < 1e-4f, "post-process: a repeating envelope wraps");

    PostProcessEffectors playing;
    playing.Add(7, animation, false);
    playing.Update(10.0f, 0.0f);
    const PostProcessInfo& now = playing.Update(11.0f, 1.0f);
    Check(std::fabs(now.colorAdd[2] - 0.25f) < 1e-3f && std::fabs(now.gray - 0.5f) < 1e-3f, "post-process: an effector plays from when it's first updated");
    playing.Add(8, animation, true);
    playing.SetCurrentFactor(8, 0.5f);
    const PostProcessInfo& both = playing.Update(11.0f, 0.0f);
    Check(std::fabs(both.gray - 0.5f) < 1e-3f && std::fabs(both.dualityH - 0.03f) < 1e-3f, "post-process: effectors add up, each by its factor");
    playing.Update(12.5f, 1.5f);
    Check(playing.Count() == 2, "post-process: a one-shot lasts its length");
    playing.Update(12.6f, 0.1f);
    Check(playing.Count() == 1 && playing.Has(8), "post-process: a one-shot goes at its end, a cyclic one stays");
    Check(playing.Stop(8) && !playing.Stop(99), "post-process: stopping one that's there");
    playing.Update(13.0f, 0.4f);
    Check(playing.Has(8) && playing.Current().dualityH < 0.01f, "post-process: a stopped effector fades");
    playing.Update(13.5f, 0.5f);
    Check(playing.Count() == 0 && playing.Update(14.0f, 0.5f).IsIdentity(), "post-process: faded out, it's gone and the picture is itself");
    playing.Add(9, animation, true);
    playing.SetCurrentFactor(9, 0.0f);
    playing.SetDesiredFactor(9, 1.0f, 1.0f);
    playing.Update(20.0f, 0.5f);
    const float rising = playing.Current().dualityH;
    playing.Update(20.5f, 0.5f);
    Check(rising > 0.005f && playing.Current().dualityH > rising && playing.Current().dualityH < 0.02f, "post-process: a factor moves towards the one wanted at its speed");
}

void TestUiScope()
{
    // The scope's picture over the screen while aiming (CWeapon::m_UIScope, scopes.xml).
    namespace fs = std::filesystem;
    using namespace noolith::ui;
    using namespace noolith::game;
    const fs::path root = fs::temp_directory_path() / "noolith_ui_scope_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "configs" / "ui");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    write(root / "configs" / "ui" / "scopes.xml",
        "<w><wpn_crosshair x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"0\" y=\"0\" width=\"1024\" height=\"768\" stretch=\"1\">"
        "<texture>wpn_crosshair</texture></auto_static></wpn_crosshair></w>\n");
    const std::string gun = "class = WP_AK74\ninv_grid_x = 0\nslot = 2\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nammo_class = ammo_545\nzoom_enabled = true\nzoom_rotate_time = 0.25\n";
    const std::string ltx =
        "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 30\n"
        "[wpn_svd]\n" + gun + "scope_status = 1\nscope_zoom_factor = 15\nscope_texture = wpn_crosshair\n"
        "[wpn_ak]\n" + gun + "scope_status = 2\nscope_zoom_factor = 50\nscopes_sect = scope_ak, scope_ak_27\n"
        "[scope_ak]\nscope_name = wpn_addon_scope\n[scope_ak_27]\nscope_name = wpn_addon_scope_27\n"
        "[wpn_addon_scope]\nscope_texture = wpn_crosshair\nscope_zoom_factor = 20\n[wpn_addon_scope_27]\nscope_texture = wpn_crosshair\nscope_zoom_factor = 30\n"
        "[wpn_old]\n" + gun + "scope_status = 2\nscope_zoom_factor = 45\nscope_name = wpn_addon_scope_old\n"
        "[wpn_addon_scope_old]\nscope_texture = wpn\\wpn_crosshair_old\nscope_zoom_factor = 25\n"
        "[wpn_pm]\n" + gun + "scope_status = 0\nironsight_zoom_factor = 60\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    const WeaponParams* svd = WeaponParams::Get(ini, "wpn_svd");
    const WeaponParams* ak = WeaponParams::Get(ini, "wpn_ak");
    const WeaponParams* old = WeaponParams::Get(ini, "wpn_old");
    const WeaponParams* pm = WeaponParams::Get(ini, "wpn_pm");
    Check(svd && svd->AttachedScope(0) && svd->AttachedScope(0)->texture == "wpn_crosshair" && svd->ZoomFov(0) == 15.0f * 0.75f,
        "scope: a built-in scope has the weapon's picture and zoom");
    Check(ak && ak->scopes.size() == 2 && !ak->AttachedScope(0) && ak->ZoomFov(0) == 50.0f * 0.75f, "scope: without its addon the weapon zooms by its own factor");
    Check(ak && ak->AttachedScope(1) && ak->AttachedScope(1)->item == "wpn_addon_scope" && ak->ZoomFov(1) == 20.0f * 0.75f,
        "scope: an attached scope of scopes_sect gives the addon's picture and zoom");
    Check(old && old->AttachedScope(5) && old->AttachedScope(5)->texture == "wpn\\wpn_crosshair_old" && old->ZoomFov(5) == 25.0f * 0.75f,
        "scope: an attached scope by scope_name (the older games)");
    Check(pm && !pm->AttachedScope(1) && pm->ZoomFov(1) == 60.0f * 0.75f, "scope: no scope, the iron sight's factor");

    ItemCatalogue catalogue(&ini);
    Actor actor;
    actor.NewGame(catalogue, nullptr);
    Item* rifle = actor.inventory.Add("wpn_ak");
    actor.SelectSlot(rifle->slot);
    const float eye[3] = {0.0f, 1.6f, 0.0f}, fwd[3] = {0.0f, 0.0f, 1.0f};
    ShooterState still;
    actor.UpdateWeapon(0.016f, eye, fwd, still, true, 0.0f);

    Context ctx;
    ctx.Load(DiskFileSystem(PathToUtf8(root)), 1024.0f, 768.0f);
    DialogHolder* holder = CurrentDialogHolder();
    {
        GameUi game;
        game.Init();
        game.SetActor(&actor);
        game.SetTimeGlobal(1000);
        actor.weapon.SetZoomed(true);
        game.OnFrame();
        Check(!game.IsScopeShown(), "ui scope: no picture without a scope on the weapon");
        rifle->addons = 1;
        game.OnFrame();
        Check(!game.IsScopeShown() && game.ScopeTexture() == "wpn_crosshair", "ui scope: the picture waits for the weapon to come up to the eye");
        game.SetTimeGlobal(1300);
        game.OnFrame();
        Check(game.IsScopeShown(), "ui scope: aiming a scoped weapon shows the scope's picture");
        ctx.draw.Clear();
        game.Render();
        bool drawn = false;
        for (const DrawQuad& q : ctx.draw.quads)
            drawn = drawn || q.texture.find("wpn_crosshair") != std::string::npos;
        Check(drawn, "ui scope: scopes.xml's static is drawn");
        actor.weapon.SetZoomed(false);
        game.OnFrame();
        Check(!game.IsScopeShown(), "ui scope: lowering the weapon takes the picture off");
        SetCurrentDialogHolder(holder);
    }
    fs::remove_all(root, ec);
}

void TestUiTrade()
{
    // The trade window (CUIActorMenu's trade mode) on a layout of its own.
    namespace fs = std::filesystem;
    using namespace noolith::ui;
    using namespace noolith::game;
    const fs::path root = fs::temp_directory_path() / "noolith_ui_trade_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "configs" / "ui");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    const std::string list = " cell_width=\"41\" cell_height=\"41\" cols_num=\"7\" unlimited=\"1\" group_similar=\"1\"/>\n";
    write(root / "configs" / "ui" / "actor_menu.xml",
        "<w><main x=\"0\" y=\"0\" width=\"1024\" height=\"768\"/>\n"
        "<partner_money_static x=\"66\" y=\"75\" width=\"130\" height=\"22\"/>\n"
        "<left_delimiter x=\"0\" y=\"226\" width=\"341\" height=\"163\"><trade_price x=\"207\" y=\"74\" width=\"16\" height=\"16\"/><trade_weight_max x=\"257\" y=\"74\" width=\"50\" height=\"16\"/></left_delimiter>\n"
        "<right_delimiter x=\"683\" y=\"226\" width=\"341\" height=\"163\"><trade_price x=\"207\" y=\"74\" width=\"50\" height=\"16\"/><trade_weight_max x=\"257\" y=\"74\" width=\"50\" height=\"16\"/></right_delimiter>\n"
        "<dragdrop_bag x=\"702\" y=\"119\" width=\"306\" height=\"574\" rows_num=\"14\"" + list +
        "<dragdrop_actor_trade x=\"703\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\"" + list +
        "<dragdrop_actor_trade_bag x=\"703\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\"" + list +
        "<dragdrop_partner_trade x=\"21\" y=\"114\" width=\"306\" height=\"164\" rows_num=\"4\"" + list +
        "<dragdrop_partner_bag x=\"21\" y=\"340\" width=\"306\" height=\"369\" rows_num=\"9\"" + list +
        "<trade_buy_button x=\"14\" y=\"295\" width=\"134\" height=\"26\"/>\n<trade_sell_button x=\"697\" y=\"295\" width=\"134\" height=\"26\"/>\n"
        "<exit_button x=\"353\" y=\"736\" width=\"320\" height=\"24\"/>\n</w>\n");
    const std::string ltx =
        "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n"
        "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\ncost = 60\n"
        "[bread]\nclass = S_FOOD\ninv_grid_x = 4\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\ncost = 20\n"
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\ninv_weight = 0.3\ncost = 100\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);
    Actor actor;
    actor.NewGame(catalogue, nullptr);
    actor.money = 100;
    actor.inventory.Add("bread", false);
    actor.inventory.Add("medkit", false);

    // A trader with a box of rounds and 500 to spend, who pays half an item's cost, asks twice
    // it, and doesn't buy bread.
    struct Trader : TradePartner
    {
        Actor* actor = nullptr;
        const ItemCatalogue* catalogue = nullptr;
        std::vector<std::unique_ptr<Item>> held;
        int money = 500, deals = 0;
        void Hold(const std::string& section)
        {
            auto item = std::make_unique<Item>();
            item->id = static_cast<std::uint32_t>(9000 + held.size() + deals * 100);
            item->section = section;
            item->info = catalogue->Get(section);
            item->ammo = item->info->kind == ItemKind::Ammo ? item->info->boxSize : 0; // a full box
            held.push_back(std::move(item));
        }
        std::vector<Item*> Items() override
        {
            std::vector<Item*> out;
            for (auto& i : held)
                out.push_back(i.get());
            return out;
        }
        int Money() override { return money; }
        int Price(const Item* item, bool theyBuy) override { return static_cast<int>(theyBuy ? item->Cost() * 0.5f : item->Cost() * 2.0f); }
        bool Buys(const Item* item) override { return item->section != "bread"; }
        float Weight() override { return 1.0f; }
        float MaxWeight() override { return 100.0f; }
        void Perform(const std::vector<Item*>& fromActor, const std::vector<Item*>& toActor, int actorGets, int actorPays) override
        {
            ++deals;
            for (Item* i : fromActor)
            {
                Hold(i->section);
                actor->inventory.Remove(i);
            }
            for (Item* i : toActor)
                for (auto it = held.begin(); it != held.end(); ++it)
                    if (it->get() == i)
                    {
                        actor->inventory.Add(i->section, false);
                        held.erase(it);
                        break;
                    }
            actor->money += actorGets - actorPays;
            money -= actorGets - actorPays;
        }
    } trader;
    trader.actor = &actor;
    trader.catalogue = &catalogue;
    trader.Hold("ammo_9x18");

    Context ctx;
    ctx.Load(DiskFileSystem(PathToUtf8(root)), 1024.0f, 768.0f);
    DialogHolder* holder = CurrentDialogHolder();
    {
        GameUi game;
        game.Init();
        game.SetActor(&actor);
        ActorMenu* menu = game.GetActorMenu();
        Check(menu != nullptr, "ui trade: the actor menu's layout loads");
        if (menu)
        {
            int closed = 0;
            std::string message;
            game.onTradeClosed = [&closed] { ++closed; };
            auto click = [&](float x, float y, bool twice) {
                ctx.cursor = Vec2(x, y);
                game.OnFrame();
                menu->OnMouseAction(x, y, WINDOW_MOUSE_MOVE);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_DOWN);
                menu->OnMouseAction(x, y, WINDOW_LBUTTON_UP);
                if (twice)
                {
                    menu->OnMouseAction(x, y, WINDOW_LBUTTON_DB_CLICK);
                    menu->OnMouseAction(x, y, WINDOW_LBUTTON_UP);
                }
                game.OnFrame();
            };
            game.ShowTrade(&trader);
            menu->showMessage = [&message](const std::string& text, const std::string&) { message = text; };
            game.OnFrame();
            Check(game.IsTradeShown() && !game.IsSearchShown(), "ui trade: the trade opens");
            // Their box of rounds onto the table: 120 asked, the actor has 100.
            click(41.0f, 360.0f, true);
            click(80.0f, 308.0f, false);
            Check(trader.deals == 0 && message == "not_enough_money_actor" && actor.money == 100, "ui trade: no deal without the money, and it says so");
            // The actor's bread isn't bought; the medkit is, for 50.
            click(723.0f, 360.0f, true);
            click(760.0f, 308.0f, false);
            Check(trader.deals == 0, "ui trade: what they don't buy doesn't go onto the table");
            click(764.0f, 360.0f, true);
            click(760.0f, 308.0f, false);
            Check(trader.deals == 1 && actor.money == 150 && trader.money == 450 && !actor.inventory.FindSection("medkit") && actor.inventory.FindSection("bread"),
                "ui trade: Sell sells what's on the actor's side of the table");
            // The rounds are still on the table: now there's the money.
            click(80.0f, 308.0f, false);
            Check(trader.deals == 2 && actor.money == 30 && trader.money == 570 && actor.inventory.FindSection("ammo_9x18") && trader.held.size() == 1 &&
                    trader.held[0]->section == "medkit",
                "ui trade: Buy buys what's on their side");
            // Onto the table and back off it.
            click(41.0f, 360.0f, true);
            click(41.0f, 134.0f, true);
            click(80.0f, 308.0f, false);
            Check(trader.deals == 2, "ui trade: a thing taken back off the table isn't bought");
            Check(closed == 0, "ui trade: not closed yet");
            game.ShowInventory(false);
            game.OnFrame();
            Check(closed == 1 && menu->Trade() == nullptr, "ui trade: closing ends the trade, told once");
        }
    }
    SetCurrentDialogHolder(holder);
    fs::remove_all(root, ec);
}

void TestUi()
{
    namespace fs = std::filesystem;
    using namespace noolith::ui;
    const fs::path root = fs::temp_directory_path() / "noolith_ui_test";
    std::error_code ec;
    fs::remove_all(root, ec);
    fs::create_directories(root / "configs" / "ui" / "textures_descr");
    fs::create_directories(root / "configs" / "text" / "eng");
    fs::create_directories(root / "textures" / "ui");
    auto write = [](const fs::path& path, const std::string& text) { WriteFileAtomic(path, text.data(), text.size()); };
    write(root / "configs" / "localization.ltx", "[string_table]\nlanguage = eng\nfont_prefix =\n");
    write(root / "configs" / "fonts.ltx", "[ui_font_graffiti22_russian]\nshader = hud\\font\ntexture = ui\\ui_font_test\n[ui_font_letterica18_russian]\nshader = hud\\font\ntexture = ui\\ui_font_test\n"
        "[stat_font]\nshader = hud\\font\ntexture = ui\\ui_font_grid\n");
    // A grid font as Call of Pripyat's HUD fonts are: 8 by 8 cells, 16 to a line, three quarters of a cell apart.
    write(root / "textures" / "ui" / "ui_font_grid.ini", "[font_size]\nheight = 8\nwidth = 8\ncpl = 16\ninterval = 0.75\n");
    // A 16-pixel font: every glyph 8 wide, in a row.
    std::string ini = "[symbol_coords]\nheight = 16\n";
    for (int c = 32; c < 128; ++c)
        ini += (c < 100 ? "0" : "") + std::to_string(c) + " = " + std::to_string((c - 32) * 8) + ", 0, " + std::to_string((c - 32) * 8 + 8) + ", 16\n";
    write(root / "textures" / "ui" / "ui_font_test.ini", ini);
    write(root / "configs" / "ui" / "textures_descr" / "ui_test.xml",
        "<w><file name=\"ui\\ui_test_atlas\"><texture id=\"ui_slider\" x=\"10\" y=\"20\" width=\"100\" height=\"30\"/>"
        "<texture id=\"ui_btn_e\" x=\"0\" y=\"0\" width=\"40\" height=\"20\"/><texture id=\"ui_btn_h\" x=\"40\" y=\"0\" width=\"40\" height=\"20\"/>"
        "<texture id=\"ui_box\" x=\"0\" y=\"100\" width=\"200\" height=\"100\"/></file></w>\n");
    write(root / "configs" / "text" / "eng" / "ui_st_mm.xml",
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><string_table><string id=\"ui_mm_newgame\"><text>New game</text></string>"
        "<string id=\"ui_mm_quit\"><text>Quit</text></string><string id=\"ask_quit\"><text>Really quit?</text></string></string_table>\n");
    write(root / "configs" / "ui" / "color_defs.xml", "<colors><color name=\"ui_red\" r=\"255\" g=\"0\" b=\"0\"/></colors>\n");
    write(root / "configs" / "ui" / "ui_mm_main.xml",
        "<w>\n<!-- a comment -->\n<background width=\"1024\" height=\"768\"><auto_static x=\"10\" y=\"20\" width=\"100\" height=\"50\" stretch=\"1\"><texture>ui\\back</texture></auto_static></background>\n"
        "<shniaga_wnd x=\"40\" y=\"320\" width=\"270\" height=\"380\"><buttons_region x=\"4\" y=\"0\" width=\"275\" height=\"380\" always_show_scroll=\"false\" vert_interval=\"12\"/>"
        "<shniaga x=\"8\" y=\"-20\" width=\"274\" height=\"61\"><texture>ui_slider</texture><magnifire x=\"32\" y=\"15\" width=\"207\" height=\"32\" stretch=\"1\"><texture>ui_slider</texture><y_offset>-5</y_offset></magnifire></shniaga></shniaga_wnd>\n"
        "<button h=\"25\"/>\n<menu_main btn_height=\"34\" font=\"graffiti22\"><btn name=\"btn_new_game\" caption=\"ui_mm_newgame\"/><btn name=\"btn_quit\" caption=\"ui_mm_quit\"/></menu_main>\n"
        "<menu_new_game btn_height=\"34\" font=\"graffiti22\"><btn name=\"btn_novice\" caption=\"ui_mm_newgame\"/><btn name=\"btn_new_back\" caption=\"ui_mm_quit\"/></menu_new_game>\n"
        "<static_version x=\"15\" y=\"740\" width=\"100\" height=\"30\"><text align=\"l\" font=\"graffiti22\" color=\"ui_red\"/></static_version>\n</w>\n");
    write(root / "configs" / "ui" / "ui_mm_main_16.xml", "<w><background width=\"1024\" height=\"768\"/></w>\n");
    write(root / "configs" / "ui" / "message_box.xml",
        "<w><message_box_quit type=\"quit_windows\" x=\"173\" y=\"256\" width=\"677\" height=\"255\" stretch=\"1\"><texture>ui_box</texture>"
        "<message_text x=\"62\" y=\"28\" width=\"577\" height=\"150\" complex_mode=\"1\"><text align=\"c\" vert_align=\"c\" font=\"letterica18\">ask_quit</text></message_text>"
        "<button_yes x=\"209\" y=\"212\" width=\"127\" height=\"28\"><text font=\"letterica18\">Btn_Yes</text><texture>ui_btn</texture></button_yes>"
        "<button_no x=\"341\" y=\"212\" width=\"127\" height=\"28\"><text font=\"letterica18\">Btn_No</text><texture>ui_btn</texture></button_no></message_box_quit></w>\n");
    write(root / "configs" / "default_controls.ltx", "bind quit kESCAPE\nbind forward kW\n");

    // XML reader
    XmlReader xml;
    Check(xml.LoadText("<a x=\"1\"><b>t1</b><b y=\"2.5\">t2</b><c><d>deep</d></c></a>"), "ui xml: parses");
    Check(xml.ReadAttribInt("", 0, "x") == 1, "ui xml: root attribute");
    Check(xml.Read("b", 1, "") == "t2" && xml.ReadAttribFlt("b", 1, "y") == 2.5f, "ui xml: indexed node and float attribute");
    Check(xml.Read("c:d", 0, "") == "deep" && xml.GetNodesNum("", 0, "b") == 2, "ui xml: path and node count");
    Check(xml.ReadAttrib("missing", 0, "x", "def") == "def", "ui xml: missing node gives the default");

    Context ctx;
    ctx.Load(DiskFileSystem(PathToUtf8(root)), 1024.0f, 768.0f);
    Check(!ctx.widescreen, "ui: 1024x768 isn't widescreen");
    Check(ctx.textures.Count() == 4 && ctx.textures.Find("ui_slider")->rect.x2 == 110.0f, "ui: texture descriptions read");
    const Font* font = ctx.fonts.Get("graffiti22");
    Check(font && font->height == 16.0f && font->Width("ab") == 16.0f, "ui: font table read, widths add up");
    const Font* grid = ctx.fonts.Get("small");
    const Font::Glyph* gridA = grid ? grid->GetGlyph('A') : nullptr; // 65: row 4, column 1
    Check(grid && grid->height == 8.0f && gridA && gridA->x == 8.0f && gridA->y == 32.0f && gridA->width == 8.0f,
        "ui: grid font ([font_size]) cells");
    Check(grid && grid->Width("ab") == 12.0f * grid->scale, "ui: grid font steps by its interval");
    Check(ctx.strings.Translate("ui_mm_newgame") == "New game" && ctx.strings.Translate("nope") == "nope", "ui: string table");
    Color red;
    Check(ctx.colors.Find("ui_red", red) && red == 0xFFFF0000, "ui: colour names");
    KeyBindings keys;
    keys.Load(ctx.fs);
    Check(keys.IsBinded("kQUIT", KeyCodeFromName("DIK_ESCAPE")) && keys.ActionOfKey(KeyCodeFromName("kW")) == "kFWD", "ui: key bindings");

    // The main menu from the XML, as the scripts build it.
    XmlReader menuXml;
    Check(ctx.LoadXml(menuXml, "ui_mm_main.xml") && menuXml.FileName() == "ui_mm_main.xml", "ui: menu xml loads (not the _16 one)");
    ScriptWnd menu;
    menu.SetWndRect(Rect(0, 0, 1024, 768));
    Static* background = new Static("background");
    background->SetAutoDelete(true);
    menu.AttachChild(background);
    XmlInit::InitStatic(menuXml, "background", 0, background);
    Check(background->GetChildWndList().size() == 1 && background->GetChildWndList()[0]->GetWndPos().x == 10.0f, "ui: auto statics of the background");
    MMShniaga* shniaga = new MMShniaga();
    shniaga->SetAutoDelete(true);
    menu.AttachChild(shniaga);
    MenuGameState state;
    shniaga->InitShniaga(menuXml, "shniaga_wnd", state);
    menu.Register(shniaga, "shniaga");
    Static* version = new Static("static_version");
    version->SetAutoDelete(true);
    menu.AttachChild(version);
    XmlInit::InitStatic(menuXml, "static_version", 0, version);
    Check(version->GetTextColor() == 0xFFFF0000, "ui: text colour by name");
    // Same-named nodes read by index keep their own children (a tab's buttons, each with its text).
    XmlReader tabXml;
    tabXml.LoadText("<w><tab x=\"1\" y=\"1\" width=\"100\" height=\"20\">"
                    "<button x=\"0\" y=\"0\" width=\"50\" height=\"20\" id=\"a\"><text>first</text></button>"
                    "<button x=\"50\" y=\"0\" width=\"50\" height=\"20\" id=\"b\"><text>second</text></button></tab></w>");
    TabControl tabs;
    XmlInit::InitTabControl(tabXml, "tab", 0, &tabs);
    Check(tabs.GetButtonById("b") && tabs.GetButtonById("b")->TextItemControl()->GetText() == "second" &&
            tabs.GetButtonById("b")->GetWndPos().x == 50.0f,
        "ui: a tab's second button has its own text and place");
    std::string clicked;
    menu.AddCallback("btn_quit", BUTTON_CLICKED, [&] { clicked = "quit"; });
    menu.AddCallback("btn_novice", BUTTON_CLICKED, [&] { clicked = "novice"; });

    MainMenu mm;
    mm.createStartDialog = [&] { return &menu; };
    mm.destroyStartDialog = [](DialogWnd*) {};
    mm.Activate(true);
    Check(mm.IsActive() && menu.IsShown() && mm.TopInputReceiver() == &menu, "ui: the start dialog is shown on the holder");
    Check(shniaga->SelectedButton() && shniaga->SelectedButton()->WindowName() == "btn_new_game", "ui: the first entry is selected");
    // Entries are stacked in the scroll view at the region's width.
    Window* first = shniaga->SelectedButton();
    Check(first->GetWidth() > 200.0f && first->GetHeight() == 25.0f, "ui: entries sized from the region and <button h>");
    for (int frame = 0; frame < 30; ++frame)
    {
        ctx.timeMs = 1000 + frame * 20;
        mm.OnFrame();
    }
    // Down moves the selection; Enter clicks it.
    mm.OnKey(KeyCodeFromName("kDOWN"), true);
    Check(shniaga->SelectedButton()->WindowName() == "btn_quit", "ui: down selects the next entry");
    for (int frame = 0; frame < 30; ++frame)
    {
        ctx.timeMs = 2000 + frame * 20;
        mm.OnFrame();
    }
    mm.OnKey(KeyCodeFromName("kRETURN"), true);
    Check(clicked == "quit", "ui: enter clicks the selected entry through the script callback");
    // btn_new_game shows the new game page inside the shniaga; back returns.
    clicked.clear();
    mm.OnKey(KeyCodeFromName("kUP"), true);
    mm.OnKey(KeyCodeFromName("kRETURN"), true);
    Check(shniaga->GetPage() == MMShniaga::epi_new_game && shniaga->SelectedButton()->WindowName() == "btn_novice", "ui: new game page");
    mm.OnKey(KeyCodeFromName("kESCAPE"), true);
    Check(shniaga->GetPage() == MMShniaga::epi_main, "ui: escape goes back to the main page");
    // The mouse: hovering an entry selects it, a click on the magnifier clicks it.
    const Rect quitRect = shniaga->FindChild("btn_quit")->GetAbsoluteRect();
    mm.OnMouseMove((quitRect.x1 + quitRect.x2) / 2.0f, (quitRect.y1 + quitRect.y2) / 2.0f);
    ctx.timeMs = 3000;
    mm.OnFrame();
    Check(shniaga->SelectedButton()->WindowName() == "btn_quit", "ui: hovering selects");
    for (int frame = 0; frame < 30; ++frame)
    {
        ctx.timeMs = 3000 + frame * 20;
        mm.OnFrame();
    }
    const Rect mag = shniaga->FindChild("magnifire")->GetAbsoluteRect();
    mm.OnMouseMove((mag.x1 + mag.x2) / 2.0f, (mag.y1 + mag.y2) / 2.0f);
    mm.OnMouseButton(MOUSE_1, true);
    mm.OnMouseButton(MOUSE_1, false);
    Check(clicked == "quit", "ui: a click on the magnifier clicks the entry");

    // A message box as a dialog: its Yes reaches the script callback and closes it.
    MessageBoxEx* box = new MessageBoxEx();
    box->SetAutoDelete(true);
    menu.AttachChild(box);
    box->InitMessageBox("message_box_quit");
    menu.Register(box, "msg_box");
    Check(box->Box()->GetStyle() == MessageBox::MESSAGEBOX_QUIT_WINDOWS && box->GetText() == "Really quit?", "ui: message box template and text");
    bool quitWin = false;
    menu.AddCallback("msg_box", MESSAGE_BOX_QUIT_WIN_CLICKED, [&] { quitWin = true; });
    box->ShowDialog(true);
    Check(mm.TopInputReceiver() == box && box->IsShown(), "ui: the message box is the top dialog");
    ctx.timeMs = 4000;
    mm.OnFrame();
    ctx.draw.Clear();
    mm.OnRender();
    Check(ctx.draw.quads.size() > 10, "ui: the frame draws quads");
    bool textQuad = false;
    for (const DrawQuad& q : ctx.draw.quads)
        textQuad |= q.texture == "ui\\ui_font_test";
    Check(textQuad, "ui: text draws from the font texture");
    const Rect yes = box->FindChild("button_yes")->GetAbsoluteRect();
    mm.OnMouseMove((yes.x1 + yes.x2) / 2.0f, (yes.y1 + yes.y2) / 2.0f);
    ctx.timeMs = 4100;
    mm.OnFrame();
    mm.OnMouseButton(MOUSE_1, true);
    mm.OnMouseButton(MOUSE_1, false);
    Check(quitWin && !box->IsShown() && mm.TopInputReceiver() == &menu, "ui: yes closes the box and reaches the callback");
    mm.Activate(false);
    Check(!menu.IsShown() && mm.TopInputReceiver() == nullptr, "ui: deactivating hides the menu");

    // The HUD's messages (get_hud():AddCustomStatic): laid out by ui_custom_msgs.xml, gone at their ttl.
    write(root / "configs" / "ui" / "ui_custom_msgs.xml",
        "<w><cs_radiation_danger x=\"10\" y=\"20\" width=\"100\" height=\"20\" ttl=\"3\"><text font=\"letterica18\"/></cs_radiation_danger>"
        "<main_task x=\"5\" y=\"6\" width=\"50\" height=\"10\"/>"
        "<gun_jammed x=\"200\" y=\"70\" width=\"600\" height=\"50\" ttl=\"3\"><text font=\"graffiti32\" align=\"c\">gun_jammed</text></gun_jammed></w>\n");
    {
        DialogHolder* holder = CurrentDialogHolder();
        GameUi game;
        SetCurrentDialogHolder(holder);
        game.SetTimeGlobal(10000);
        CustomStatic* danger = game.AddCustomStatic("cs_radiation_danger", true);
        Check(danger && danger->Wnd() && danger->Wnd()->GetWndPos().x == 10.0f && danger->endTime == 13.0f,
            "ui: a custom static from ui_custom_msgs.xml ends at its ttl");
        Check(game.AddCustomStatic("cs_radiation_danger", true) == danger && game.GetCustomStatic("cs_radiation_danger") == danger,
            "ui: a single-instance custom static is shown once");
        CustomStatic* task = game.AddCustomStatic("main_task", false);
        Check(task && task->endTime < 0.0f && game.CustomStaticCount() == 2, "ui: a custom static without a ttl stays");
        game.SetTimeGlobal(13500);
        game.OnFrame();
        Check(!game.GetCustomStatic("cs_radiation_danger") && game.GetCustomStatic("main_task") == task, "ui: a custom static past its end time goes");
        game.RemoveCustomStatic("main_task");
        Check(game.CustomStaticCount() == 0, "ui: RemoveCustomStatic takes it off");
        // The actor's weapon jamming says so for the message's ttl; a plain empty click doesn't.
        // A sequence of game_tutorials.xml (CUISequencer): a slide for its time, a film, an item waiting for a key.
        write(root / "configs" / "ui" / "game_tutorials.xml",
            "<window><intro_test><global_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><function_on_stop>seq.done</function_on_stop></global_wnd>"
            "<item><length_sec>4</length_sec><sound>intro\\voice</sound><function_on_start>seq.first</function_on_start>"
            "<main_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\">"
            "<auto_static start_time=\"1\" length_sec=\"2\" x=\"10\" y=\"10\" width=\"100\" height=\"20\"><text>slide</text></auto_static></main_wnd></item>"
            "<item><function_check_start>seq.skip</function_check_start><length_sec>100</length_sec><main_wnd/></item>"
            "<item type=\"video\"><sound>intro\\film</sound><video_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\" fullscreen=\"1\"><texture>intro\\film</texture></video_wnd></item>"
            "<item><length_sec>1</length_sec><guard_key>any</guard_key><grab_input>off</grab_input><main_wnd/></item>"
            "</intro_test></window>\n");
        {
            Sequencer seq;
            std::vector<std::string> calls, sounds;
            seq.host.call = [&](const std::string& f) { calls.push_back(f); };
            seq.host.check = [&](const std::string& f) { return f != "seq.skip"; };
            seq.host.playSound = [&](const std::string& snd) { sounds.push_back(snd); return snd.find("film") != std::string::npos ? 5.0f : 3.0f; };
            seq.host.stopSound = [&](const std::string& snd) { sounds.push_back("stop " + snd); };
            seq.host.videoLength = [](const std::string&) { return 6.0f; };
            Check(!seq.Start("no_such", 0.0f) && seq.Start("intro_test", 100.0f) && seq.IsActive() && seq.ItemsLeft() == 4 && calls.size() == 1 && calls[0] == "seq.first",
                "sequence: starts from game_tutorials.xml and runs the first item's start function");
            seq.OnFrame(100.0f);
            Window* slide = seq.MainWnd()->GetChildWndList().empty() ? nullptr : seq.MainWnd()->GetChildWndList().back()->FindChild("auto_static_0");
            Check(slide && !slide->IsShown() && sounds.size() == 1, "sequence: a slide's static waits for its start time");
            seq.OnFrame(101.5f);
            Check(slide && slide->IsShown(), "sequence: ... shows for its length");
            seq.OnFrame(103.5f);
            Check(slide && !slide->IsShown() && seq.GrabsInput(), "sequence: ... and goes");
            seq.OnFrame(104.5f);
            Check(seq.ItemsLeft() == 2 && seq.PlayingVideo() == "intro\\film", "sequence: the item whose check says no is skipped; the film plays");
            seq.OnFrame(109.0f);
            Check(seq.ItemsLeft() == 2, "sequence: the film lasts as long as its sound");
            seq.OnFrame(109.6f);
            seq.OnFrame(111.0f);
            Check(seq.ItemsLeft() == 1 && seq.PlayingVideo().empty() && !seq.GrabsInput(), "sequence: the next item follows the film");
            seq.OnFrame(120.0f);
            Check(seq.IsActive() && seq.ItemsLeft() == 1, "sequence: an item with a guard key waits for it");
            Check(!seq.OnKeyPress(28), "sequence: ... and doesn't take the key when it doesn't grab the input");
            seq.OnFrame(120.1f);
            seq.OnFrame(120.2f);
            Check(!seq.IsActive() && !calls.empty() && calls.back() == "seq.done", "sequence: ends after its last item and runs its stop function");
        }

        // The tasks' key: the storyline task and the additional one while it's held.
        {
            KeyBindings taskKeys;
            taskKeys.Load(ctx.fs);
            const int tab = taskKeys.Key("scores", 0);
            game.SetBindings(&taskKeys);
            game.SetActiveTaskTexts("Find the helicopters", "Three of them fell on Zaton", "", "");
            Check(tab == 0 || (game.OnGameKey(tab, true) && game.IsTaskShown() && game.GetCustomStatic("main_task") && game.GetCustomStatic("secondary_task")
                                  && game.GetCustomStatic("main_task")->Wnd()->GetText() == std::string("Find the helicopters")),
                "ui: the tasks' key shows the active task and its description");
            Check(tab == 0 || (game.OnGameKey(tab, false) && !game.IsTaskShown() && game.CustomStaticCount() == 0), "ui: letting the key go takes the task off");
            game.SetBindings(nullptr);
        }
        game.ShowWeaponFrame(false, true);
        Check(game.CustomStaticCount() == 0, "ui: an empty click without a jam shows nothing");
        game.ShowWeaponFrame(true, false);
        CustomStatic* jammed = game.GetCustomStatic("gun_jammed");
        Check(jammed && jammed->endTime == 16.5f, "ui: a jam shows gun_jammed for its ttl");
        game.ShowWeaponFrame(true, false);
        Check(game.CustomStaticCount() == 1, "ui: gun_jammed is shown once at a time");
        game.SetTimeGlobal(17000);
        game.OnFrame();
        Check(game.CustomStaticCount() == 0, "ui: gun_jammed goes at its ttl");
    }
    fs::remove_all(root, ec);
}

void TestVideo()
{
    // No game data here: what a file that isn't a video does (with or without Theora).
    TheoraVideo video;
    std::string error;
    const std::vector<std::uint8_t> junk(4096, 0x5a);
    Check(!video.Open(junk, &error) && !error.empty(), "video: not an Ogg file");
    Check(!video.Update(1000) && video.Width() == 0 && video.DurationMs() == 0, "video: nothing open");
}

void TestAiGraphs()
{
    using namespace noolith::ai;
    // Byte writers for the X-Ray layouts.
    std::vector<std::uint8_t> b;
    auto u8 = [&](std::uint8_t v) { b.push_back(v); };
    auto u16 = [&](std::uint16_t v) { u8(static_cast<std::uint8_t>(v)); u8(static_cast<std::uint8_t>(v >> 8)); };
    auto u32 = [&](std::uint32_t v) { u16(static_cast<std::uint16_t>(v)); u16(static_cast<std::uint16_t>(v >> 16)); };
    auto f32 = [&](float v) { std::uint32_t u; std::memcpy(&u, &v, 4); u32(u); };
    auto str = [&](const char* t) { for (; *t; ++t) u8(static_cast<std::uint8_t>(*t)); u8(0); };

    // A level graph (version 10): 3 x 3 cells of a metre on flat ground, the middle one not linked
    // (a hole to walk round), the others linked to their neighbours.
    const std::uint32_t none = 0x7FFFFFu;
    u32(10); u32(9); f32(1.0f); f32(1.0f);
    f32(0.0f); f32(0.0f); f32(0.0f); f32(2.0f); f32(1.0f); f32(2.0f);
    for (int i = 0; i < 16; ++i) u8(0);
    for (std::uint32_t xz = 0; xz < 9; ++xz)
    {
        const std::uint32_t x = xz / 3, z = xz % 3;
        std::uint32_t links[4] = {none, none, none, none};
        auto link = [&](int slot, int lx, int lz) {
            if (xz == 4 || lx < 0 || lz < 0 || lx > 2 || lz > 2 || (lx == 1 && lz == 1))
                return;
            links[slot] = static_cast<std::uint32_t>(lx * 3 + lz);
        };
        link(0, static_cast<int>(x) - 1, static_cast<int>(z));
        link(1, static_cast<int>(x) + 1, static_cast<int>(z));
        link(2, static_cast<int>(x), static_cast<int>(z) - 1);
        link(3, static_cast<int>(x), static_cast<int>(z) + 1);
        // Four 23-bit links packed into 12 bytes.
        std::uint8_t packed[12] = {};
        for (int l = 0; l < 4; ++l)
            for (int bit = 0; bit < 23; ++bit)
                if (links[l] & (1u << bit))
                {
                    const int at = l * 23 + bit;
                    packed[at / 8] |= static_cast<std::uint8_t>(1 << (at % 8));
                }
        for (std::uint8_t c : packed) u8(c);
        u16(0); u16(0);  // covers
        u16(126);        // the plane's normal, straight up (pvCompress of (0, 1, 0))
        u8(static_cast<std::uint8_t>(xz)); u8(0); u8(0); // xz in three bytes
        u16(0);          // y: the box's bottom
    }
    LevelGraph level;
    std::string error;
    Check(level.Read(b, &error), ("level graph: reads (" + error + ")").c_str());
    Check(level.VertexCount() == 9 && level.CellSize() == 1.0f, "level graph: 9 vertices of a metre");
    float p[3];
    level.Position(4, p);
    Check(std::fabs(p[0] - 1.0f) < 1e-4f && std::fabs(p[1]) < 1e-4f && std::fabs(p[2] - 1.0f) < 1e-4f, "level graph: the middle cell's position");
    level.Normal(4, p);
    Check(std::fabs(p[1] - 1.0f) < 1e-4f, "level graph: the ground's normal points up");
    const float inMiddle[3] = {1.2f, 0.1f, 0.9f}, farOff[3] = {10.0f, 0.0f, -5.0f};
    Check(level.VertexId(inMiddle) == 4, "level graph: vertex_id of a position in the middle cell");
    Check(level.VertexId(farOff) == kInvalidVertex && level.VertexNear(farOff) == 6, "level graph: outside the box, the nearest corner");
    Check(level.Vertices()[3].links[0] == 0 && level.Vertices()[3].links[1] == 6 && level.Vertices()[3].links[2] == kInvalidVertex && level.Vertices()[3].links[3] == kInvalidVertex,
          "level graph: links unpacked (the middle cell isn't linked)");
    const std::vector<std::uint32_t> path = level.FindPath(3, 5);
    Check(path.size() == 5 && path.front() == 3 && path.back() == 5 && std::find(path.begin(), path.end(), 4) == path.end(), "level graph: A* walks round the hole");

    // Walking it: straight lines only over linked cells, round the hole, to the point.
    {
        using noolith::game::LevelWalker;
        const float a[3] = {0.0f, 0.0f, 0.0f}, b[3] = {0.0f, 0.0f, 2.0f}, from[3] = {1.0f, 0.0f, 0.0f}, to[3] = {1.0f, 0.0f, 2.0f};
        Check(LevelWalker::Straight(level, 0, a, b), "walker: a straight line along linked cells");
        Check(!LevelWalker::Straight(level, 3, from, to), "walker: no straight line over the hole");
        LevelWalker walker;
        walker.Place(level, from, 0.0f);
        Check(walker.Vertex() == 3 && walker.GoTo(level, kInvalidVertex, to) && walker.Moving() && walker.CornersLeft() >= 2,
            "walker: a way round the hole, with corners");
        for (int i = 0; i < 100 && walker.Moving(); ++i)
            walker.Update(level, 0.1f, 1.0f);
        const float* at = walker.Position();
        Check(!walker.Moving() && std::fabs(at[0] - 1.0f) < 1e-3f && std::fabs(at[2] - 2.0f) < 1e-3f && walker.Vertex() == 5, "walker: it gets there");
        Check(std::fabs(std::fabs(walker.Heading()) - 1.5707963f) < 0.05f, "walker: facing the way it last went");
        const float here[3] = {1.0f, 0.0f, 2.0f};
        Check(walker.GoTo(level, 5, here) && walker.CornersLeft() == 1, "walker: a target where it stands");
    }
    Check(level.FindPath(4, 0).empty() && level.FindPath(2, 2).size() == 1, "level graph: no path from the hole, a path to oneself");
    Check(std::fabs(level.Distance(0, 8) - std::sqrt(8.0f)) < 1e-4f, "level graph: distance across the diagonal");

    // Its cross table (bare, as a game graph holds it): the left two columns on game vertex 0, the right on 1.
    std::vector<std::uint8_t> cross;
    std::swap(b, cross);
    u32(10); u32(9); u32(2);
    for (int i = 0; i < 32; ++i) u8(0);
    for (std::uint32_t xz = 0; xz < 9; ++xz) { u16(xz < 6 ? 0 : 1); f32(static_cast<float>(xz)); }
    std::swap(b, cross);
    CrossTable table;
    Check(table.Read(cross.data(), cross.size(), false, &error) && table.LevelVertexCount() == 9 && table.GameVertexCount() == 2, "cross table: reads bare");
    Check(table.Vertex(7).gameVertex == 1 && table.Vertex(2).gameVertex == 0 && table.Vertex(99).gameVertex == kInvalidGameVertex, "cross table: cells");

    // A game graph (version 10) of one level with two vertices joined both ways, the cross table after it.
    // Shadow of Chernobyl: the long header (u32 version) or, as the patched game ships it, the short one at version 8.
    auto gameGraph = [&](bool shadowOfChernobyl, bool longHeader) {
        b.clear();
        if (longHeader) { u32(8); u32(1); u32(2); u32(2); u32(0); for (int i = 0; i < 16; ++i) u8(0); }
        else { u8(shadowOfChernobyl ? 8 : 10); u16(2); u32(2); u32(0); for (int i = 0; i < 16; ++i) u8(0); u8(1); }
        str("Test_Level"); f32(100.0f); f32(0.0f); f32(0.0f); u8(7); str("level7"); for (int i = 0; i < 16; ++i) u8(0);
        const std::uint32_t edgesAt = 2 * 42;
        for (std::uint32_t v = 0; v < 2; ++v)
        {
            const float lp[3] = {v == 0 ? 0.5f : 2.0f, 0.0f, 1.0f};
            for (float c : lp) f32(c);
            f32(lp[0] + 100.0f); f32(lp[1]); f32(lp[2]);
            u32(7u | ((v == 0 ? 1u : 8u) << 8)); // level 7, level vertex 1 or 8
            u32(0);                               // vertex types
            u32(edgesAt + v * 6); u32(edgesAt + 12);
            u8(1); u8(0);
        }
        u16(1); f32(2.5f);
        u16(0); f32(2.5f);
        if (!shadowOfChernobyl) { u32(static_cast<std::uint32_t>(4 + cross.size())); for (std::uint8_t c : cross) u8(c); }
    };
    for (int variant = 0; variant < 3; ++variant)
    {
        const bool soc = variant != 0;
        gameGraph(soc, variant == 1);
        GameGraph graph;
        Check(graph.Read(b.data(), b.size(), &error), (std::string("game graph: reads ") + (variant == 1 ? "Shadow of Chernobyl's long header" : variant == 2 ? "Shadow of Chernobyl's short header" : "Call of Pripyat's header") + " (" + error + ")").c_str());
        Check(graph.Version() == (soc ? 8u : 10u) && graph.VertexCount() == 2 && graph.Levels().size() == 1, "game graph: header");
        const GameGraph::Level* found = graph.FindLevel("test_level");
        Check(found && found->id == 7 && found->section == "level7" && found->offset[0] == 100.0f && graph.LevelById(7) == found, "game graph: the level by name, lower case");
        Check(graph.Vertices()[1].levelId == 7 && graph.Vertices()[1].levelVertexId == 8 && graph.Vertices()[1].gamePoint[0] == 102.0f, "game graph: a vertex's level, node and points");
        std::uint32_t count = 0;
        const GameGraph::Edge* edges = graph.Edges(0, count);
        Check(count == 1 && edges && edges->vertex == 1 && edges->distance == 2.5f, "game graph: edges by their byte offsets");
        Check(graph.EdgeDistance(1, 0) == 2.5f && graph.EdgeDistance(0, 0) < 0.0f, "game graph: edge distance, none to oneself");
        const std::vector<std::uint32_t> way = graph.FindPath(0, 1);
        Check(way.size() == 2 && way[0] == 0 && way[1] == 1, "game graph: Dijkstra between neighbours");
        Check(graph.SomeVertexOfLevel(7) == 0 && graph.SomeVertexOfLevel(3) == kInvalidVertex, "game graph: a level's first vertex");
        const float near1[3] = {1.9f, 0.0f, 1.0f};
        Check(graph.NearestVertexOnLevel(7, near1) == 1, "game graph: the level's nearest vertex to a point");
        if (soc)
            Check(graph.CrossTableOf(7) == nullptr, "game graph: Shadow of Chernobyl keeps the cross tables in level.gct");
        else
        {
            const CrossTable* embedded = graph.CrossTableOf(7);
            Check(embedded && embedded->LevelVertexCount() == 9 && embedded->Vertex(8).gameVertex == 1, "game graph: the embedded cross table");
        }
    }
    b.assign(40, 0x11);
    GameGraph bad;
    Check(!bad.Read(b.data(), b.size(), &error) && !error.empty(), "game graph: junk is refused");
    LevelGraph badLevel;
    Check(!badLevel.Read(b, &error) && !error.empty(), "level graph: junk is refused");
}

void TestActor()
{
    using namespace noolith::game;
    const std::string ltx =
        "[inventory]\nmax_belt = 5\n[actor]\nmoney = 100\n[actor_condition]\nsatiety_v = 0.01\nmax_walk_weight = 60\n"
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\ninv_weight = 0.1\ncost = 250\nboost_time = 10\nboost_health_restore = 0.01\n"
        "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 4\ninv_grid_y = 26\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\ninv_weight = 0.5\n"
        "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\ninv_weight = 0.2\n"
        "[outfit]\nclass = E_STLK\ninv_grid_x = 6\ninv_grid_y = 15\ninv_grid_width = 2\ninv_grid_height = 3\nslot = 6\nartefact_count = 2\n"
        "default_to_ruck = false\n[af]\nclass = ARTEFACT\ninv_grid_x = 1\ninv_grid_y = 1\nhealth_restore_speed = 0.001\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);
    Actor actor;
    actor.NewGame(catalogue, nullptr);
    Item* pm = actor.inventory.Add("wpn_pm");
    actor.inventory.AddAmmo("ammo_9x18", 60);
    Item* outfit = actor.inventory.Add("outfit");
    Item* af = actor.inventory.Add("af");
    Check(pm && pm->place == Place::Slot && pm->slot == INV_SLOT_2 && pm->ammo == 8, "actor: a pistol goes in its slot, loaded");
    Check(outfit && outfit->slot == OUTFIT_SLOT && actor.inventory.BeltWidth() == 2, "actor: the outfit goes on, its belt has room for two");
    Check(actor.inventory.ToBelt(af) && af->place == Place::Belt, "actor: an artefact on the belt");
    Check(actor.inventory.AmmoCount("ammo_9x18") == 60 && actor.inventory.Ruck().size() == 2, "actor: 60 rounds in two boxes");
    Check(actor.Unload(pm) && pm->ammo == 0 && actor.inventory.AmmoCount("ammo_9x18") == 68, "actor: unloading puts the rounds in boxes");
    Check(actor.Reload(pm) && pm->ammo == 8 && actor.inventory.AmmoCount("ammo_9x18") == 60, "actor: reloading from the boxes");
    actor.inventory.ToRuck(outfit);
    Check(af->place == Place::Ruck, "actor: no outfit, no belt");
    actor.condition.health = 0.5f;
    Item* med = actor.inventory.Add("medkit");
    actor.quickSlots[0] = "medkit";
    Check(actor.UseQuickSlot(0) && !actor.inventory.FindSection("medkit"), "actor: a quick slot's medkit is used up");
    Motion still;
    for (int i = 0; i < 100; ++i)
        actor.Update(1.0f, 0.1f, still); // 10 s of real time at a time factor of 10
    Check(actor.condition.health > 0.95f && actor.condition.boosters.empty(), "actor: the medkit heals over its time, then stops");
    Check(actor.condition.satiety < 1.0f, "actor: hunger grows with the game's time");
    (void)med;
    Actor copy;
    Check(copy.FromJson(actor.ToJson(), catalogue) && copy.inventory.Count() == actor.inventory.Count() && copy.money == actor.money &&
              copy.inventory.ItemFromSlot(INV_SLOT_2),
        "actor: saved and read back");
}

void TestPlayerHud()
{
    using namespace noolith::game;
    const std::string ltx =
        "[actor_hud]\nvisual = dynamics\\weapons\\wpn_hand\\wpn_hand_01\nancor_0 = lead_gun ;r_hand\nancor_1 = l_hand\n"
        "[wpn_ak74]\nclass = WP_AK74\nhud = wpn_ak74_hud\nslot = 2\ninv_grid_x = 0\n"
        "[wpn_ak74_hud]\nattach_place_idx = 0\nitem_visual = dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud.ogf\n"
        "hands_position = -0.12,-0.18,0.13\nhands_orientation = -2.6,0,-2.55\nhands_position_16x9 = -0.1195,-0.199,0.091\nhands_orientation_16x9 = -0.75,1.7,-4.2\n"
        "item_position = 0.004,0.0085,-0.0059\nitem_orientation = -15.5,-3.3,367.2\nfire_point = 0,0.042,0.684\nfire_bone = wpn_body\n"
        "anm_show = ak74_draw\nanm_hide = ak74_holster\nanm_idle = ak74_idle\nanm_idle_sprint = ak74_idle_sprint\nanm_idle_moving = ak74_idle_moving\n"
        "anm_shots = ak74_shoot\nanm_reload = ak74_reload ;a comment\n"
        "[wpn_knife]\nclass = WP_KNIFE\nhud = wpn_knife_hud\nslot = 0\ninv_grid_x = 0\n"
        "[wpn_knife_hud]\nvisual = dynamics\\weapons\\wpn_knife\\wpn_knife_hud.ogf\nposition = 0,0,0\norientation = 0,0,0\n"
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 0\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);
    PlayerHud hud(&ini);
    Check(hud.HandsVisual() == "dynamics\\weapons\\wpn_hand\\wpn_hand_01" && hud.Anchors().size() == 2 && hud.Anchors()[0] == "lead_gun", "player hud: the hands and their anchors");
    const HudItemDesc* ak = hud.DescribeItem("wpn_ak74");
    Check(ak && ak->visual == "dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud" && !ak->monolithic && ak->attachPlace == 0, "player hud: the rifle's hud section and model");
    Check(ak && ak->measures[0].handsPosition[0] == -0.12f && ak->measures[1].handsOrientation[1] == 1.7f && ak->measures[1].itemOrientation[2] == 367.2f, "player hud: measures for both screen shapes");
    Check(ak && ak->fireBone == "wpn_body" && ak->firePoint[2] == 0.684f, "player hud: the fire point");
    Check(ak && ak->Anim("anm_reload") && *ak->Anim("anm_reload") == "ak74_reload" && !ak->Anim("anm_bore"), "player hud: motions by purpose, comments dropped");
    const HudItemDesc* knife = hud.DescribeItem("wpn_knife");
    Check(knife && knife->monolithic && knife->Anim("anm_show") && *knife->Anim("anm_show") == "draw", "player hud: a model with the hands inside, Shadow of Chernobyl's motion names");
    Check(!hud.DescribeItem("medkit") && !hud.Describe("nothing"), "player hud: items without a hud");

    // Drawing, idling with the walk, reloading, switching, holstering.
    Check(hud.GetState() == PlayerHud::State::Hidden && !hud.Visible() && hud.Motion().empty(), "player hud: starts hidden");
    int serial = hud.MotionSerial();
    hud.SetItem(catalogue.Get("wpn_ak74"));
    Check(hud.GetState() == PlayerHud::State::Showing && hud.Motion() == "ak74_draw" && hud.MotionSerial() != serial && hud.Current() == ak, "player hud: taking the rifle draws it");
    serial = hud.MotionSerial();
    hud.Update(5.0f, false, false);
    Check(hud.GetState() == PlayerHud::State::Showing && hud.MotionSerial() == serial, "player hud: the draw waits until the front end plays it");
    hud.SetMotionLength(1.0f);
    hud.Update(0.5f, false, false);
    Check(hud.GetState() == PlayerHud::State::Showing, "player hud: half way through the draw");
    hud.Update(0.6f, false, false);
    Check(hud.GetState() == PlayerHud::State::Idle && hud.Motion() == "ak74_idle" && hud.MotionLoops(), "player hud: then idle");
    hud.Update(0.1f, true, false);
    Check(hud.Motion() == "ak74_idle_moving", "player hud: walking idle");
    hud.Update(0.1f, true, true);
    Check(hud.Motion() == "ak74_idle_sprint", "player hud: sprinting idle");
    serial = hud.MotionSerial();
    hud.Update(10.0f, true, true);
    Check(hud.MotionSerial() == serial, "player hud: an idle loops without a clock");
    hud.Reload();
    Check(hud.GetState() == PlayerHud::State::Reloading && hud.Motion() == "ak74_reload", "player hud: reloading");
    hud.SetMotionLength(2.0f);
    hud.Update(2.5f, false, false);
    Check(hud.GetState() == PlayerHud::State::Idle && hud.Motion() == "ak74_idle", "player hud: idle after the reload");
    hud.Shoot();
    Check(hud.GetState() == PlayerHud::State::Shooting && hud.Motion() == "ak74_shoot", "player hud: a shot");
    hud.SetMotionLength(0.1f);
    hud.SetItem(catalogue.Get("wpn_knife"));
    Check(hud.GetState() == PlayerHud::State::Shooting, "player hud: the switch waits for the shot");
    hud.Update(0.2f, false, false);
    Check(hud.GetState() == PlayerHud::State::Hiding && hud.Motion() == "ak74_holster", "player hud: then the rifle holsters");
    hud.SetMotionLength(1.0f);
    hud.Update(1.1f, false, false);
    Check(hud.GetState() == PlayerHud::State::Showing && hud.Current() == knife && hud.Motion() == "draw", "player hud: and the knife comes out");
    hud.SetMotionLength(0.5f);
    hud.Update(0.6f, false, false);
    hud.SetItem(nullptr);
    Check(hud.GetState() == PlayerHud::State::Hiding && hud.Motion() == "holster", "player hud: empty hands holster the knife");
    hud.SetMotionLength(0.5f);
    hud.Update(0.6f, false, false);
    Check(hud.GetState() == PlayerHud::State::Hidden && !hud.Current() && hud.Motion().empty(), "player hud: hidden again");
    hud.SetItem(catalogue.Get("medkit"));
    Check(hud.GetState() == PlayerHud::State::Hidden, "player hud: an item without a hud shows nothing");
    const std::vector<std::string> variants = PlayerHud::MotionVariants("ak74_shoot");
    Check(variants.size() == 9 && variants[0] == "ak74_shoot" && variants[1] == "ak74_shoot0" && variants[8] == "ak74_shoot7", "player hud: a motion's numbered variants");
}

void TestCombat()
{
    using namespace noolith::game;
    SeedGameRandom(12345);
    const std::string ltx =
        "[inventory]\nmax_belt = 5\nmax_weight = 50\n"
        "[bullet_manager]\ngravity_const = 9.81\nair_resistance_k = 1\nmin_bullet_speed = 3\ncollision_energy_min = 0.8\ncollision_energy_max = 0.6\nhit_probability_max_dist = 3\n"
        "[actor]\nmoney = 0\ncondition_sect = actor_condition\ndamage = actor_damage\nhit_probability_gd_stalker = 0.5\n"
        "disp_base = 2.0\ndisp_aim = 0.0\ndisp_vel_factor = 2.0\ndisp_accel_factor = 0.0\ndisp_crouch_factor = -0.5\ndisp_crouch_no_acc_factor = -0.5\n"
        "[actor_condition]\nhealth_hit_part = 1.0\npower_hit_part = 0.1\nmin_wound_size = 0.0256\nbleeding_v = 0.002\nwound_incarnation_v = 0.0003\n"
        "[actor_damage]\ndefault = 1.0, -1, 1.0\nbip01_head = 1.0, 0, 1.0\nbip01_l_finger0 = 0.0, 4, 0.0\n"
        "[actor_immunities_gd_stalker]\nburn_immunity = 0.7\nstrike_immunity = 0.5\nshock_immunity = 0.7\nwound_immunity = 0.15\nradiation_immunity = 0.7\n"
        "telepatic_immunity = 0.7\nchemical_burn_immunity = 0.7\nexplosion_immunity = 0.15\nfire_wound_immunity = 0.5\n"
        "[actor_thd_gd_stalker]\nkilling_hit_treshold = 0.2\nlast_chance_health = 0.1\ninvulnerable_time = 500\n"
        "[stalker_damage]\ndefault = 1.0, -1, 1.0\nbip01_head = 4, 0, 1.0, 3\nbip01_l_hand = 0.1, -1, 0.2\n"
        "[outfit_bones]\nhit_fraction_actor = 0.1\ndefault = 0, 0.05, 0\nbip01_head = 0, 0.0, 0\n"
        "[stalker_outfit]\nclass = E_STLK\ninv_grid_x = 0\nslot = 6\nburn_protection = 0.1\nstrike_protection = 0.2\nshock_protection = 0.1\nwound_protection = 0.3\n"
        "radiation_protection = 0.1\ntelepatic_protection = 0\nchemical_burn_protection = 0.1\nexplosion_protection = 0.2\nhit_fraction_actor = 0.1\n"
        "bones_koeff_protection = outfit_bones\npower_loss = 0.5\nimmunities_sect = outfit_immunities\n"
        "[outfit_immunities]\nburn_immunity = 0.01\nstrike_immunity = 0.01\nshock_immunity = 0.01\nwound_immunity = 0.01\nradiation_immunity = 0.01\n"
        "telepatic_immunity = 0.01\nchemical_burn_immunity = 0.01\nexplosion_immunity = 0.01\nfire_wound_immunity = 0.01\n"
        "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\nk_dist = 1\nk_disp = 1\nk_hit = 1\nk_impulse = 1\nk_ap = 0.45\nimpair = 1\nbuck_shot = 1\ntracer = on\nwm_size = 0.05\nk_air_resistance = 1.6\n"
        "[ammo_buck]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 10\nk_ap = 0.0\nbuck_shot = 8\nk_disp = 2\n"
        "[wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = wpn_ak_hud\nhit_power = 0.31, 0.32, 0.33, 0.34\nhit_impulse = 100\nfire_distance = 200\n"
        "bullet_speed = 550\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nfire_modes = 1, -1\nammo_class = ammo_545\nfire_dispersion_base = 0.33\n"
        "fire_dispersion_condition_factor = 15\nmisfire_start_condition = 0.6\nmisfire_end_condition = 0.1\nmisfire_start_prob = 0.003\nmisfire_end_prob = 0.043\n"
        "condition_shot_dec = 0.001\ncondition_queue_shot_dec = 0.0012\ncam_return = 0\ncam_relax_speed = 10\ncam_dispersion = 1.0\ncam_dispersion_inc = 0.5\n"
        "cam_dispersion_frac = 1.0\ncam_max_angle = 50\ncam_max_angle_horz = 5\ncam_step_angle_horz = 0.35\nzoom_cam_dispersion = 0.9\n"
        "PDM_disp_base = 0.5\nsnd_shoot = weapons\\ak74_shot\nsnd_empty = weapons\\gen_empty, 0.5\nzoom_enabled = true\n"
        "[wpn_ak_hud]\nitem_visual = dynamics\\weapons\\wpn_ak74\\wpn_ak74_hud\nanm_show = ak_draw\nanm_idle = ak_idle\nanm_reload = ak_reload\nanm_shots = ak_shoot\n"
        "[wpn_knife]\nclass = WP_KNIFE\ninv_grid_x = 0\nslot = 0\nhit_power = 1.0\nhit_power_2 = 1.5\nhit_impulse = 10\nhit_impulse_2 = 50\nhit_type = wound\n"
        "hit_type_2 = wound\nfire_distance = 1.8\nbullet_speed = 1000\nrpm = 1000\nspash1_dist = 1.2\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);

    Check(HitTypeFromName("fire_wound") == HitType::FireWound && std::string(HitTypeName(HitType::ChemicalBurn)) == "chemical_burn" &&
              HitTypeFromName("wound_2") == HitType::Wound2,
        "combat: hit type names");
    Immunities imm;
    imm.Load(ini, "actor_immunities_gd_stalker");
    Check(imm[HitType::FireWound] == 0.5f && imm[HitType::LightBurn] == 0.7f && imm[HitType::PhysicStrike] == 1.0f, "combat: immunities (light burn as burn; physic strike optional)");

    BoneDamage bones;
    bones.Load(ini, "stalker_damage");
    float hs = 0, ws = 0;
    bones.Scale("bip01_head", false, hs, ws);
    Check(hs == 4.0f && ws == 1.0f, "combat: a head shot counts four times");
    bones.Scale("bip01_head", true, hs, ws);
    Check(hs == 3.0f, "combat: the aimed first bullet uses the bone's aim scale");
    bones.Scale("bip01_spine", false, hs, ws);
    Check(hs == 1.0f && ws == 1.0f && bones.AnimIndex("bip01_head") == 0, "combat: other bones the defaults");

    Wounds w;
    w.Add(0.2f, HitType::FireWound, "bip01_spine");
    w.Add(0.2f, HitType::FireWound, "BIP01_SPINE");
    w.Add(0.1f, HitType::Wound, "bip01_head");
    Check(w.List().size() == 2 && w.BleedingSpeed() > 0.0f, "combat: wounds per bone");
    w.Heal(10.0f, 0.0256f);
    Check(w.Empty() && w.BleedingSpeed() == 0.0f, "combat: wounds close");

    // A stalker hit in the head by a rifle bullet: health hit part 1, head x4.
    EntityCondition npc;
    npc.rules.immunities.Load(ini, "actor_immunities_gd_stalker");
    npc.bones = bones;
    Hit head;
    head.type = HitType::FireWound;
    head.power = 0.31f;
    head.bone = "bip01_head";
    HitEffect e = npc.ApplyHit(head);
    Check(std::fabs(e.health - 0.31f * 0.5f * 4.0f) < 1e-4f && npc.health < 0.4f && !npc.wounds.Empty(), "combat: a head shot takes most of a stalker's health");
    npc.ApplyHit(head);
    Check(!npc.Alive() && npc.lastHitter == 0xFFFF, "combat: a second one kills");
    // Bone armour (hit_fraction_npc): a bullet that doesn't pierce does a tenth and leaves no wound.
    BoneProtections armour;
    armour.formula = BoneProtections::Formula::Npc;
    armour.hitFraction = 0.1f;
    bool wound = true;
    const float through = BoneArmorHit(armour, 1.0f, "bip01_spine", 0.5f, wound);
    Check(through == 1.0f && wound, "combat: no bone armour, the whole hit");

    // Armour: Call of Pripyat's actor outfit.
    Armor outfit;
    outfit.Load(ini, "stalker_outfit");
    Check(outfit.bones.formula == BoneProtections::Formula::ActorCop && outfit.bones.hitFraction == 0.1f, "combat: the outfit's Call of Pripyat formula");
    bool add = true;
    const float stopped = outfit.HitThrough(1.0f, "bip01_spine", 0.01f, add, HitType::FireWound);
    Check(std::fabs(stopped - 0.1f) < 1e-5f && !add && outfit.condition < 1.0f, "combat: a bullet the armour stops does a tenth, no wound, the outfit wears");
    add = true;
    const float pierced = outfit.HitThrough(1.0f, "bip01_spine", 0.45f, add, HitType::FireWound);
    Check(pierced == 1.0f && add, "combat: a piercing bullet goes through whole");
    add = true;
    const float struck = outfit.HitThrough(1.0f, "bip01_spine", 0.0f, add, HitType::Strike);
    Check(struck < 1.0f && struck > 0.7f, "combat: protection takes a blow's part off");

    // Weapons
    const WeaponParams* ak = WeaponParams::Get(ini, "wpn_ak");
    Check(ak && std::fabs(ak->oneShotTime - 0.1f) < 1e-5f && ak->fireModes.size() == 2 && ak->magSize == 30, "weapon: rpm, fire modes, magazine");
    Check(ak && ak->hitPower[static_cast<int>(Difficulty::Master)] == 0.31f && ak->hitPower[static_cast<int>(Difficulty::Novice)] == 0.34f,
        "weapon: hit power by difficulty (master first)");
    Check(ak && std::fabs(ak->recoil.dispersion - 1.0f * 3.14159265f / 180.0f) < 1e-5f && !ak->recoil.returnMode &&
              std::fabs(ak->zoomRecoil.dispersion - 0.9f * 3.14159265f / 180.0f) < 1e-5f,
        "weapon: camera recoil and its zoom variant");
    Check(ak && ak->Sound("snd_empty") && ak->Sound("snd_empty")->volume == 0.5f && ak->Sound("snd_shoot")->file == "weapons\\ak74_shot",
        "weapon: sounds with volumes");
    Check(ak && std::fabs(ak->MisfireProbability(0.5f) - (0.003f + 0.1f * 0.04f / 0.5f)) < 1e-5f && ak->MisfireProbability(0.9f) == 0.0f,
        "weapon: misfire probability by condition");
    Check(!WeaponParams::Get(ini, "medkit") && !WeaponParams::Get(ini, "ammo_545"), "weapon: not every section is a weapon");

    Actor actor;
    actor.NewGame(catalogue, nullptr);
    Item* rifle = actor.inventory.Add("wpn_ak");
    actor.inventory.AddAmmo("ammo_545", 120);
    rifle->ammo = 30;
    actor.SelectSlot(rifle->slot);
    const float eye[3] = {0.0f, 1.6f, 0.0f}, fwd[3] = {0.0f, 0.0f, 1.0f};
    ShooterState still;
    Weapon::Frame f = actor.UpdateWeapon(0.016f, eye, fwd, still, true, 0.0f);
    Check(actor.weapon.Params() == ak && actor.weapon.FireMode() == -1 && f.shots.empty(), "weapon: the rifle in hand, automatic");
    actor.weapon.SetTrigger(true);
    int shots = 0;
    for (int i = 0; i < 60; ++i) // a second
        shots += static_cast<int>(actor.UpdateWeapon(1.0f / 60.0f, eye, fwd, still, true, i / 60.0f).shots.size());
    actor.weapon.SetTrigger(false);
    actor.UpdateWeapon(0.2f, eye, fwd, still, true, 1.2f);
    Check(shots >= 9 && shots <= 11 && rifle->ammo == 30 - shots, "weapon: 600 rpm is ten a second");
    Check(rifle->condition < 1.0f && rifle->condition > 0.98f, "weapon: shooting wears it");
    Check(std::fabs(actor.weapon.Recoil().Pitch()) > 0.0f, "weapon: the barrel climbs");
    actor.weapon.PrevFireMode();
    Check(actor.weapon.FireMode() == 1, "weapon: single shots");
    actor.weapon.SetTrigger(true);
    shots = 0;
    for (int i = 0; i < 60; ++i)
        shots += static_cast<int>(actor.UpdateWeapon(1.0f / 60.0f, eye, fwd, still, true, 2.0f + i / 60.0f).shots.size());
    actor.weapon.SetTrigger(false);
    Check(shots == 1, "weapon: one press, one shot");
    // Empty: a click, then the reload loads it from the boxes when the hands are done.
    rifle->ammo = 0;
    actor.weapon.SetTrigger(true);
    f = actor.UpdateWeapon(0.2f, eye, fwd, still, true, 3.0f);
    actor.weapon.SetTrigger(false);
    Check(f.emptyClick && f.wantReload && f.shots.empty(), "weapon: empty, it clicks");
    bool reloadEvent = false;
    actor.onItemEvent = [&](const Item&, const std::string& what) { reloadEvent = reloadEvent || what == "reload"; };
    Check(actor.StartReload() && reloadEvent && actor.Reloading() && rifle->ammo == 0, "weapon: reloading starts the hands' reload");
    actor.weapon.SetTrigger(true);
    f = actor.UpdateWeapon(0.2f, eye, fwd, still, true, 3.5f);
    actor.weapon.SetTrigger(false);
    Check(f.shots.empty() && !f.emptyClick, "weapon: no shooting while reloading");
    actor.FinishReload();
    Check(!actor.Reloading() && rifle->ammo == 30, "weapon: loaded when the reload is done");
    // The actor's accuracy: running spreads the shots.
    ShooterState running;
    running.velocity = 5.0f;
    Check(ActorAccuracy(actor.accuracy, ak, running) > ActorAccuracy(actor.accuracy, ak, still) && std::fabs(ActorAccuracy(actor.accuracy, ak, still) - 1.0f * 3.14159265f / 180.0f) < 1e-4f,
        "weapon: the actor's spread (half of disp_base standing still, more running)");

    // The knife: a swing, the blow a moment later.
    Weapon knife;
    Item knifeItem;
    knifeItem.section = "wpn_knife";
    knife.Bind(&knifeItem, WeaponParams::Get(ini, "wpn_knife"), &catalogue);
    knife.SetTrigger2(true);
    Weapon::FireContext kc;
    kc.direction[2] = 1.0f;
    Weapon::Frame k1 = knife.Update(0.1f, kc);
    Weapon::Frame k2 = knife.Update(0.25f, kc);
    Check(k1.shots.empty() && k2.shots.size() == 1 && k2.shots[0].power == 1.5f && k2.shots[0].maxDistance == 1.8f && k2.shots[0].type == HitType::Wound,
        "weapon: the knife's second attack lands after the swing");

    // Bullets
    BallisticsConfig ballistics;
    ballistics.Load(ini);
    Shot shot;
    shot.origin[1] = 1.0f;
    shot.speed = 550.0f;
    shot.power = 0.31f;
    shot.impulse = 100.0f;
    shot.maxDistance = 200.0f;
    shot.armorPiercing = 0.45f;
    Bullet b(shot, ballistics);
    float from[3], to[3];
    Check(b.Advance(0.1f, from, to) && to[2] > 45.0f && to[2] < 55.0f && to[1] < 1.0f, "bullet: slows in the air and drops");
    const float speed = b.Speed();
    Check(speed < 550.0f && speed > 400.0f, "bullet: the air takes its speed");
    noolith::GameMaterial wood;
    wood.shootFactor = 0.1f;
    const float hitPoint[3] = {to[0], to[1], to[2]};
    const float facing[3] = {0.0f, 0.0f, -1.0f};
    SeedGameRandom(7);
    Bullet::Impact wooden = b.HitSurface(hitPoint, facing, &wood);
    Check((wooden.pierced || wooden.ricochet) && !b.Done() && wooden.power > 0.0f && wooden.power < 0.31f, "bullet: through thin wood, the power left by its speed");
    noolith::GameMaterial steel;
    steel.shootFactor = 5.0f;
    steel.flags = noolith::GameMaterial::NoRicochet;
    Bullet b2(shot, ballistics);
    b2.Advance(0.05f, from, to);
    const Bullet::Impact stuck = b2.HitSurface(to, facing, &steel);
    Check(stuck.stopped && b2.Done() && stuck.impulse > 0.0f, "bullet: stops in steel, pushing it");
    Bullet b3(shot, ballistics);
    int stretches = 0;
    while (b3.Advance(0.05f, from, to) && stretches < 100)
        ++stretches;
    Check(b3.Done() && std::fabs(b3.FlyDistance() - 200.0f) < 0.5f, "bullet: done at its range");
    const Hit h = b.MakeHit(wooden, "bip01_spine");
    Check(h.type == HitType::FireWound && h.bone == "bip01_spine" && h.armorPiercing == 0.45f, "bullet: the hit it makes");

    // The actor hit: stalker difficulty (fire wound immunity 0.5), the two-hits death.
    actor.SetDifficulty(Difficulty::Stalker);
    Check(actor.HitProbability() == 0.5f && actor.condition.killHitThreshold == 0.2f, "actor: the difficulty's hit probability and two-hits death");
    Hit shotAtActor;
    shotAtActor.type = HitType::FireWound;
    shotAtActor.power = 0.4f;
    shotAtActor.armorPiercing = 0.45f;
    shotAtActor.bone = "bip01_spine";
    actor.condition.health = 1.0f;
    actor.TakeHit(shotAtActor);
    Check(std::fabs(actor.condition.health - 0.8f) < 1e-4f && actor.condition.bleeding > 0.0f, "actor: a bullet takes health and opens a wound");
    shotAtActor.power = 4.0f;
    actor.TakeHit(shotAtActor);
    Check(std::fabs(actor.condition.health - 0.1f) < 1e-4f && !actor.condition.IsDead(), "actor: a killing hit leaves the last chance");
    actor.TakeHit(shotAtActor);
    Check(std::fabs(actor.condition.health - 0.1f) < 1e-4f, "actor: invulnerable for a moment");
    Motion idle;
    actor.Update(0.6f, 0.6f, idle);
    actor.TakeHit(shotAtActor);
    Check(actor.condition.IsDead() && actor.justDied, "actor: then the next one kills");
    // The outfit protects.
    Actor armoured;
    armoured.NewGame(catalogue, nullptr);
    Item* worn = armoured.inventory.Add("stalker_outfit");
    armoured.inventory.ToSlot(worn, OUTFIT_SLOT);
    Hit weak = shotAtActor;
    weak.power = 0.4f;
    weak.armorPiercing = 0.01f;
    armoured.TakeHit(weak);
    Check(std::fabs(armoured.condition.health - (1.0f - 0.4f * 0.1f * 0.5f)) < 1e-4f && armoured.condition.wounds.Empty() && worn->condition < 1.0f,
        "actor: the outfit stops a weak bullet, no wound, it wears");
    // The hands follow: draw, then the reload plays and the magazine goes in when it's done.
    {
        Actor gunner;
        gunner.NewGame(catalogue, nullptr);
        Item* gun = gunner.inventory.Add("wpn_ak");
        gunner.inventory.AddAmmo("ammo_545", 60);
        gun->ammo = 5;
        gunner.SelectSlot(gun->slot);
        PlayerHud hands(&ini);
        Weapon::Frame none;
        hands.Follow(gunner, none);
        Check(hands.GetState() == PlayerHud::State::Showing && hands.Motion() == "ak_draw" && !hands.Ready(), "hands: the rifle is drawn");
        hands.SetMotionLength(0.5f);
        hands.Update(0.6f, false, false);
        Check(gunner.StartReload() && hands.Ready(), "hands: ready, the reload starts");
        hands.Follow(gunner, none);
        Check(hands.GetState() == PlayerHud::State::Reloading && hands.Motion() == "ak_reload" && gun->ammo == 5, "hands: the reload plays, the magazine not in yet");
        hands.SetMotionLength(2.0f);
        hands.Update(1.0f, false, false);
        hands.Follow(gunner, none);
        Check(gunner.Reloading() && gun->ammo == 5, "hands: half way");
        hands.Update(1.5f, false, false);
        hands.Follow(gunner, none);
        Check(!gunner.Reloading() && gun->ammo == 30 && hands.GetState() == PlayerHud::State::Idle, "hands: done, loaded");
        Weapon::Frame shotFrame;
        shotFrame.shotCount = 1;
        hands.Follow(gunner, shotFrame);
        Check(hands.GetState() == PlayerHud::State::Shooting && hands.Motion() == "ak_shoot", "hands: a shot plays anm_shots");
    }
    const std::string saved = actor.ToJson();
    Actor restored;
    Check(restored.FromJson(saved, catalogue) && restored.condition.wounds.List().size() == actor.condition.wounds.List().size(), "actor: wounds saved");
}

void TestWorldItems()
{
    using namespace noolith::game;
    const std::string ltx =
        "[inventory]\nmax_belt = 5\n[actor]\nmoney = 0\n"
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 6\ninv_grid_y = 14\nportions = 1\n"
        "[ammo_9x18]\nclass = AMMO_S\ninv_grid_x = 11\ninv_grid_y = 12\nbox_size = 50\n"
        "[wpn_pm]\nclass = WP_PM\ninv_grid_x = 4\ninv_grid_y = 26\nslot = 1\nammo_mag_size = 8\nammo_elapsed = 8\nammo_class = ammo_9x18\nrpm = 300\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    ItemCatalogue catalogue(&ini);
    World world;
    world.SetLevel("zaton");
    WorldItem medkit;
    medkit.section = "medkit";
    medkit.position[2] = 1.5f;
    medkit.position[1] = 0.1f;
    medkit.spawnKey = "zaton:5";
    const std::uint32_t id = world.AddSpawned(medkit);
    WorldItem far = medkit;
    far.spawnKey = "zaton:6";
    far.position[2] = 5.0f;
    world.AddSpawned(far);
    const float actorPos[3] = {0.0f, 0.0f, 0.0f}, eye[3] = {0.0f, 1.6f, 0.0f};
    float down[3] = {0.0f, -1.5f, 1.5f};
    const float l = std::sqrt(down[1] * down[1] + down[2] * down[2]);
    down[1] /= l;
    down[2] /= l;
    const float up[3] = {0.0f, 1.0f, 0.0f};
    Check(id != 0 && world.PickupCandidate(actorPos, eye, down, nullptr) == id, "world: the medkit at the feet is the one to pick up");
    Check(world.PickupCandidate(actorPos, eye, up, nullptr) == 0, "world: not when looking away");
    Check(world.PickupCandidate(actorPos, eye, down, [](const WorldItem&) { return false; }) == 0, "world: not when something's in the way");
    Actor actor;
    actor.NewGame(catalogue, nullptr);
    const std::size_t before = actor.inventory.Count();
    Check(actor.TakeWorldItem(*world.Find(id)) && world.Take(id) && actor.inventory.Count() == before + 1, "world: taken into the inventory");
    Check(world.AddSpawned(medkit) == 0, "world: a taken level item doesn't come back");
    WorldItem box;
    box.section = "ammo_9x18";
    box.ammo = 17;
    Check(actor.TakeWorldItem(box) && actor.inventory.AmmoCount("ammo_9x18") == 17, "world: an ammo box's rounds");
    Item* pistol = actor.inventory.Add("wpn_pm");
    pistol->ammo = 3;
    pistol->condition = 0.6f;
    const float there[3] = {1.0f, 0.0f, 2.0f};
    const std::uint32_t dropped = world.AddDropped(*pistol, there);
    world.SetLevel("jupiter");
    Check(world.Items().empty(), "world: another level's items");
    world.SetLevel("zaton");
    const WorldItem* back = nullptr;
    for (const WorldItem& w : world.Items())
        if (w.section == "wpn_pm")
            back = &w;
    Check(back && back->ammo == 3 && back->condition == 0.6f && back->position[2] == 2.0f, "world: a dropped pistol stays where it fell, as it was");
    (void)dropped;
    World restored;
    Check(restored.FromJson(world.ToJson()), "world: saved");
    restored.SetLevel("zaton");
    Check(restored.Items().size() == 1 && restored.AddSpawned(medkit) == 0, "world: read back (the dropped pistol, the taken medkit)");
}

void TestSavedGames()
{
    namespace fs = std::filesystem;
    const fs::path dir = fs::temp_directory_path() / "noolith_saves_test";
    fs::remove_all(dir);
    noolith::SavedGame save;
    save.game = "cop_original";
    save.level = "jupiter";
    save.position[0] = 1.5;
    save.position[2] = -300.25;
    save.yaw = 90.0;
    save.gameTime = 63478627200123ull;
    save.timeOfDay = 21.5 * 3600.0;
    save.weather = "default_rain";
    save.actor = "{\"money\": 2500, \"items\": [{\"section\": \"medkit\"}]}";
    Check(noolith::SavedGameExtension("cop_original") == ".scop" && noolith::SavedGameExtension("soc_ee") == ".sav", "saves: extensions as the games name them");
    Check(save.Write(dir / "first.scop"), "saves: written");
    noolith::SavedGame read;
    Check(read.Read(dir / "first.scop") && read.level == "jupiter" && read.position[2] == -300.25 && read.gameTime == save.gameTime &&
              read.weather == "default_rain",
        "saves: read back as written");
    Check(read.actor == save.actor, "saves: the actor's part as written");
    Check(!read.FromJson("{\"other\": 1}"), "saves: something else isn't a saved game");
    std::ofstream(dir / "notes.txt") << "x";
    save.level = "zaton";
    save.Write(dir / "second.scop");
    // The newest by time written (set it, so the test doesn't depend on the clock's resolution).
    fs::last_write_time(dir / "first.scop", fs::last_write_time(dir / "second.scop") - std::chrono::hours(1));
    const auto files = noolith::ListSavedGames(dir, "*.scop");
    Check(files.size() == 2 && files[0].name == "second.scop", "saves: listed by mask, newest first");
    Check(noolith::LastSavedGame(dir, ".scop") == "second", "saves: the last one by name");
    fs::remove_all(dir);
}

void TestAnomalies()
{
    using namespace noolith::game;
    SeedGameRandom(7);

    // An electric mine's state from Zaton's level.spawn (version 128).
    const std::uint8_t mine[] = {0xff, 0xff, 0, 0, 0, 0, 1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x3e, 0xff, 0xff, 0xff, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x40, 3, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0xf0, 0x41, 0x20, 0, 0, 0, 0, 0, 0};
    ZoneSpawnState spawn;
    Check(ReadZoneSpawnState(mine, sizeof(mine), 128, ZoneEntity::Anomalous, spawn), "zones: an anomaly's spawn state reads");
    Check(spawn.shapes.size() == 1 && spawn.shapes[0].type == SpawnShape::Type::Sphere && std::fabs(spawn.shapes[0].sphere[3] - 2.0f) < 1e-6f,
        "zones: its shape (a sphere of 2 m)");
    Check(spawn.restrictorType == 3 && std::fabs(spawn.offlineRadius - 30.0f) < 1e-6f && spawn.artefactSpawnCount == 32, "zones: its restrictor type and anomaly fields");
    ZoneSpawnState shortState;
    Check(!ReadZoneSpawnState(mine, 30, 128, ZoneEntity::Anomalous, shortState), "zones: a state that ends early doesn't read");

    ZoneKind kind = ZoneKind::Custom;
    ZoneEntity entity = ZoneEntity::Custom;
    Check(ZoneKindOf("ZS_MBALD", kind, entity) && kind == ZoneKind::MosquitoBald && entity == ZoneEntity::Anomalous, "zones: ZS_MBALD is a mosquito bald");
    Check(ZoneKindOf("Z_BFUZZ", kind, entity) && kind == ZoneKind::Hairs && entity == ZoneEntity::Visual, "zones: Z_BFUZZ is a visual hairs zone");
    Check(!ZoneKindOf("O_PHYSIC", kind, entity), "zones: a physic object isn't one");

    const std::string ltx =
        "[pp_electra]\npp_eff_name = electra.ppe\nradius_min = 0.5\nradius_max = 2\n"
        "[zone_mine_electric]\nclass = ZS_MBALD\nhit_impulse_scale = 0.5\neffective_radius = 1.0\nmax_start_power = 1.0\nattenuation = 1\n"
        "idle_particles = anomaly2\\electra_idle\nblowout_particles = anomaly2\\electra2_blast\nblowout_sound = anomaly\\electra_blast1\n"
        "hit_sound = anomaly\\electra_hit\nhit_big_particles = anomaly2\\electra_damage\nentrance_sound = anomaly\\electra_hit\n"
        "blowout_light = on\nlight_color = 0.8,0.9,1\nlight_range = 30\nlight_time = 1\nlight_height = 1.5\nidle_light = off\n"
        "hit_type = shock\ndisable_time = 50\ndisable_time_small = 500\ndisable_idle_time = 100\nawaking_time = 100\nblowout_time = 100\n"
        "accamulate_time = 1500\nignore_nonalive = false\nignore_small = false\nignore_artefacts = true\nblowout_wind = off\npostprocess = pp_electra\n"
        "[zone_field_radioactive]\nclass = ZS_RADIO\nhit_impulse_scale = .01\neffective_radius = 1\nmax_start_power = 0.02\nattenuation = 0.5\n"
        "hit_type = radiation\ndisable_time = -1\ndisable_time_small = -1\ndisable_idle_time = -1\nignore_nonalive = true\nignore_small = false\n"
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nawaking_time = 100\nblowout_time = 100\naccamulate_time = 100\nblowout_wind = off\n"
        "[zone_mine_gravitational]\nclass = ZS_MINCE\nmax_start_power = 1.6\nattenuation = 1\nhit_type = strike\nhit_impulse_scale = 0.1\n"
        "effective_radius = 1\ndisable_time = -1\ndisable_time_small = -1\ndisable_idle_time = 100\nignore_nonalive = false\nignore_small = true\n"
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nawaking_time = 50\nblowout_time = 10000\naccamulate_time = 4000\n"
        "blowout_explosion_time = 5999\nthrow_in_impulse = 4000\nthrow_out_impulse = 1500\nthrow_in_impulse_alive = 600\nthrow_in_atten = 1.2\n"
        "blowout_radius_percent = 0.6\nactor_blowout_radius_percent = 0.6\ntele_height = 10\ntime_to_tele = 7000\ntele_pause = 1000\nblowout_wind = off\n"
        "tearing_particles = anomaly2\\body_tear_00\ntorn_particles = anomaly2\\gravi_shield\nbody_tearing_sound = anomaly\\tear\n"
        "[zone_burning_fuzz]\nclass = ZS_BFUZZ\nmin_speed_to_react = 2.0\nhit_impulse_scale = 0\nmax_start_power = 0.4\nattenuation = 1\n"
        "hit_type = chemical_burn\ndisable_time = 500\ndisable_time_small = 500\ndisable_idle_time = 1000\nawaking_time = 0\nblowout_time = 1000\n"
        "accamulate_time = 5000\nattack_animation_start = 10\nattack_animation_end = 1000\nignore_nonalive = false\nignore_small = false\n"
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nblowout_wind = off\n"
        "[campfire]\nclass = Z_CFIRE\nhit_impulse_scale = 0\neffective_radius = 1.3\nmax_start_power = 0.4\nattenuation = 1\nhit_type = light_burn\n"
        "disable_time = 10000\ndisable_time_small = -1\ndisable_idle_time = 50000\nignore_nonalive = false\nignore_small = true\nignore_artefacts = true\n"
        "blowout_light = off\nidle_light = on\nidle_light_range = 8\nidle_light_anim = koster_00\nidle_light_height = 0.7\nawaking_time = 0\n"
        "blowout_time = 1000\naccamulate_time = 0\nblowout_wind = off\ndisabled_particles = explosions\\campfire_disabled\n"
        "enabling_particles = explosions\\campfire_enabled\ndisabled_sound = ambient\\fire2\n";
    noolith::Ini ini(ltx, "", [](const std::string&, std::string&) { return false; }, nullptr);
    const float origin[3] = {0.0f, 0.0f, 0.0f}, noAngles[3] = {0.0f, 0.0f, 0.0f};
    const float far[3] = {100.0f, 0.0f, 0.0f};

    ZoneObject actor;
    actor.id = 1;
    actor.actor = actor.creature = actor.alive = true;
    actor.radius = 0.9f;
    actor.mass = 80.0f;
    auto Place = [&](ZoneObject& o, float x, float z) {
        o.position[0] = x;
        o.position[1] = 0.0f;
        o.position[2] = z;
        o.centre[0] = x;
        o.centre[1] = 0.9f;
        o.centre[2] = z;
    };

    // An electric mine: the actor walks in, it wakes, blows out (a shock at full power) and gathers itself again.
    Zone electra;
    Check(electra.Setup(ini, "zone_mine_electric", ZoneKind::MosquitoBald, spawn, origin, noAngles), "zones: an electric mine is set up");
    Check(std::fabs(electra.Radius() - 2.0f) < 1e-6f && std::fabs(electra.MaxPower() - 1.0f) < 1e-6f, "zones: its radius and power (max_start_power)");
    Place(actor, 0.0f, 0.0f);
    ZoneFrame frame;
    std::vector<ZoneObject> nearby{actor};
    electra.Update(0.01f, nearby, far, frame);
    Check(frame.entered.size() == 1 && electra.State() == ZoneState::Awaking, "zones: something alive inside wakes it");
    Check(!frame.effects.empty() && frame.effects[0].sound == "anomaly\\electra_hit", "zones: the entrance sound");
    float shock = 0.0f;
    bool sawBlast = false, sawLight = false;
    for (int i = 0; i < 30; ++i)
    {
        electra.Update(0.01f, nearby, far, frame);
        for (const auto& h : frame.hits)
            if (h.id == 1 && h.hit.type == HitType::Shock)
                shock += h.hit.power;
        for (const auto& e : frame.effects)
            sawBlast |= e.particles == "anomaly2\\electra2_blast";
        sawLight |= frame.blowoutLightStarted;
    }
    Check(std::fabs(shock - 1.0f) < 1e-4f, "zones: one blowout, one shock at full power for the actor at its middle");
    Check(sawBlast && sawLight && electra.State() == ZoneState::Accumulate, "zones: the blast's particles and flash, then it gathers itself");
    float color[3], range = 0.0f;
    Check(electra.BlowoutLight(color, range) && range > 0.0f && range <= 30.0f, "zones: the flash fading");
    const float camera[3] = {0.0f, 0.9f + 1.5f, 0.0f};
    Check(electra.EffectorFactor(camera, 0.0f) > 0.0f, "zones: the camera's effector near the mine");
    Check(electra.EffectorFactor(far, 0.0f) == 0.0f, "zones: and none far away");
    // At the edge the power falls off.
    Place(actor, 1.9f, 0.0f);
    Check(electra.Power(1.9f - 0.9f, electra.Radius()) < 1.0f && electra.Power(3.0f, electra.Radius()) == 0.0f, "zones: power falls off to its radius");
    // Out of it: it's left alone and goes back to idle after the accumulation.
    Place(actor, 10.0f, 0.0f);
    nearby = {actor};
    electra.Update(0.01f, nearby, far, frame);
    Check(frame.left.size() == 1, "zones: the actor leaves it");
    for (int i = 0; i < 16; ++i)
        electra.Update(0.1f, nearby, far, frame);
    Check(electra.State() == ZoneState::Idle, "zones: nothing inside: idle again");

    // A radiation field: a steady dose, about its power each second at its middle.
    ZoneSpawnState field = spawn;
    field.shapes[0].sphere[3] = 15.0f;
    Zone radiation;
    Check(radiation.Setup(ini, "zone_field_radioactive", ZoneKind::Radioactive, field, origin, noAngles), "zones: a radiation field is set up");
    Place(actor, 0.0f, 0.0f);
    nearby = {actor};
    ZoneObject box;
    box.id = 2;
    box.radius = 0.5f;
    Place(box, 1.0f, 1.0f);
    nearby.push_back(box);
    float dose = 0.0f;
    bool boxHit = false;
    for (int i = 0; i < 300; ++i)
    {
        radiation.Update(0.01f, nearby, far, frame);
        for (const auto& h : frame.hits)
        {
            if (h.id == 1 && h.hit.type == HitType::Radiation)
                dose += h.hit.power;
            boxHit |= h.id == 2;
        }
    }
    Check(dose > 0.045f && dose < 0.065f, "zones: about 0.02 a second for 3 s in a radiation field");
    Check(!boxHit, "zones: a radiation field touches only the actor");

    // A gravitational mine: pulls the actor in, and the explosion hits it.
    Zone gravi;
    ZoneSpawnState graviSpawn = spawn;
    graviSpawn.shapes[0].sphere[3] = 4.0f;
    Check(gravi.Setup(ini, "zone_mine_gravitational", ZoneKind::Mincer, graviSpawn, origin, noAngles), "zones: a gravitational mine is set up");
    Place(actor, 3.0f, 0.0f);
    nearby = {actor};
    bool pulled = false, inward = false;
    for (int i = 0; i < 20; ++i)
    {
        gravi.Update(0.01f, nearby, far, frame);
        for (const auto& p : frame.pulls)
            if (p.id == 1 && p.velocity > 0.0f)
            {
                pulled = true;
                inward = p.direction[0] < 0.0f;
            }
    }
    Check(gravi.State() == ZoneState::Blowout && pulled && inward, "zones: the gravitational mine pulls the actor toward its middle");
    Place(actor, 0.5f, 0.0f);
    nearby = {actor};
    float strike = 0.0f;
    for (int i = 0; i < 700; ++i)
    {
        gravi.Update(0.01f, nearby, far, frame);
        for (const auto& h : frame.hits)
            if (h.id == 1 && h.hit.type == HitType::Strike)
                strike += h.hit.power;
    }
    Check(strike > 1.0f, "zones: the explosion strikes the actor near its middle");

    // Burning fuzz: only something moving fast wakes it; then it lashes out (its attack cycle).
    Zone fuzz;
    ZoneSpawnState fuzzSpawn = spawn;
    fuzzSpawn.startupAnimation = "idle";
    fuzzSpawn.attackAnimation = "attack";
    Check(fuzz.Setup(ini, "zone_burning_fuzz", ZoneKind::Hairs, fuzzSpawn, origin, noAngles), "zones: burning fuzz is set up");
    Place(actor, 0.5f, 0.0f);
    actor.speed = 1.0f;
    nearby = {actor};
    for (int i = 0; i < 10; ++i)
        fuzz.Update(0.01f, nearby, far, frame);
    Check(fuzz.State() == ZoneState::Idle, "zones: burning fuzz sleeps while you creep");
    actor.speed = 3.0f;
    nearby = {actor};
    std::string animation;
    float burn = 0.0f;
    for (int i = 0; i < 120; ++i)
    {
        fuzz.Update(0.01f, nearby, far, frame);
        if (!frame.animation.empty())
            animation += frame.animation + ";";
        for (const auto& h : frame.hits)
            burn += h.hit.type == HitType::ChemicalBurn ? h.hit.power : 0.0f;
    }
    Check(animation == "attack;idle;", "zones: burning fuzz lashes out and settles");
    Check(burn > 0.0f, "zones: and burns");

    // A box-shaped zone: inside the box and not beyond its faces.
    ZoneSpawnState boxSpawn = spawn;
    boxSpawn.shapes[0].type = SpawnShape::Type::Box;
    const float boxAxes[12] = {4, 0, 0, 0, 2, 0, 0, 0, 2, 0, 1, 0};
    std::copy(boxAxes, boxAxes + 12, boxSpawn.shapes[0].box);
    Zone boxZone;
    boxZone.Setup(ini, "zone_mine_electric", ZoneKind::MosquitoBald, boxSpawn, origin, noAngles);
    const float in[3] = {1.8f, 1.0f, 0.0f}, out[3] = {3.0f, 1.0f, 0.0f}, side[3] = {0.0f, 1.0f, 1.5f};
    Check(boxZone.Contact(in, 0.1f) && !boxZone.Contact(out, 0.5f) && boxZone.Contact(side, 0.6f) && !boxZone.Contact(side, 0.4f),
        "zones: a box shape's faces");

    // A campfire: lit, put out (its light fading over three seconds), lit again.
    Zone fire;
    Check(fire.Setup(ini, "campfire", ZoneKind::Campfire, spawn, origin, noAngles), "zones: a campfire is set up");
    float height = 0.0f;
    Check(fire.IsOn() && fire.IdleLight(range, height) && std::fabs(height - 0.7f) < 1e-6f, "zones: a campfire burns with its light");
    fire.TurnOff(frame);
    Check(!fire.Enabled() && frame.idleChanged, "zones: put out");
    std::vector<ZoneObject> nobody;
    fire.Update(1.5f, nobody, far, frame);
    Check(std::fabs(fire.CampfireFade() - 0.5f) < 0.01f && fire.IdleLight(range, height), "zones: its light fades out");
    fire.Update(2.0f, nobody, far, frame);
    Check(fire.CampfireFade() == 0.0f && !fire.IdleLight(range, height), "zones: and is gone");
    fire.TurnOn(frame);
    Check(fire.Enabled() && !frame.effects.empty() && frame.effects[0].particles == "explosions\\campfire_enabled", "zones: lit again");

    // Light animations (lanims.xr): colours keyed by frame, looping.
    noolith::Bytes la;
    auto U32 = [&](noolith::Bytes& b, std::uint32_t v) {
        for (int i = 0; i < 4; ++i)
            b.push_back(static_cast<std::uint8_t>(v >> (i * 8)));
    };
    auto Chunk = [&](noolith::Bytes& b, std::uint32_t id, const noolith::Bytes& data) {
        U32(b, id);
        U32(b, static_cast<std::uint32_t>(data.size()));
        b.insert(b.end(), data.begin(), data.end());
    };
    noolith::Bytes common{'f', 'i', 'r', 'e', 0};
    float fps = 10.0f;
    std::uint32_t fpsBits;
    std::memcpy(&fpsBits, &fps, 4);
    U32(common, fpsBits);
    U32(common, 10);
    noolith::Bytes keys;
    U32(keys, 2);
    U32(keys, 0);
    U32(keys, 0xFFFF0000u);
    U32(keys, 10);
    U32(keys, 0xFF0000FFu);
    noolith::Bytes item, list, file;
    Chunk(item, 1, common);
    Chunk(item, 2, keys);
    Chunk(list, 0, item);
    Chunk(file, 0, noolith::Bytes{1, 0});
    Chunk(file, 1, list);
    noolith::LightAnimationLibrary lanims;
    Check(lanims.Load(file) && lanims.Find("FIRE") != nullptr, "lanims: read, found by name");
    float rgba[4];
    lanims.Find("fire")->Color(0.5f, rgba);
    Check(std::fabs(rgba[0] - 0.5f) < 0.01f && std::fabs(rgba[2] - 0.5f) < 0.01f && rgba[1] == 0.0f, "lanims: halfway from red to blue");
    lanims.Find("fire")->Color(1.0f, rgba);
    Check(rgba[0] == 1.0f && rgba[2] == 0.0f, "lanims: it loops");
}

void TestActionPlanner()
{
    using namespace noolith::ai;
    struct Flag : PlannerEvaluator
    {
        bool* value;
        int* calls;
        Flag(bool* v, int* c) : value(v), calls(c) {}
        bool Evaluate() override
        {
            ++*calls;
            return *value;
        }
    };
    struct Step : PlannerAction
    {
        std::string* log;
        char name;
        Step(std::string* l, char n) : log(l), name(n) {}
        void Initialize() override { *log += std::string("+") + name; }
        void Execute() override { *log += name; }
        void Finalize() override { *log += std::string("-") + name; }
    };
    enum : std::uint32_t
    {
        HasWeapon = 1,
        Loaded = 2,
        EnemyDead = 3,
        Missing = 9
    };
    bool hasWeapon = false, loaded = false, enemyDead = false;
    int calls = 0;
    std::string log;
    auto Make = [&](char name, std::initializer_list<WorldProperty> conditions, std::initializer_list<WorldProperty> effects) {
        Step* step = new Step(&log, name);
        for (const WorldProperty& p : conditions)
            step->AddCondition(p);
        for (const WorldProperty& p : effects)
            step->AddEffect(p);
        return step;
    };

    ActionPlanner planner;
    planner.Reset();
    planner.AddEvaluator(HasWeapon, new Flag(&hasWeapon, &calls));
    planner.AddEvaluator(Loaded, new Flag(&loaded, &calls));
    planner.AddEvaluator(EnemyDead, new Flag(&enemyDead, &calls));
    planner.AddAction('p', Make('p', {{HasWeapon, false}}, {{HasWeapon, true}}));
    planner.AddAction('r', Make('r', {{HasWeapon, true}, {Loaded, false}}, {{Loaded, true}}));
    planner.AddAction('s', Make('s', {{HasWeapon, true}, {Loaded, true}}, {{EnemyDead, true}}));
    Step* duplicate = new Step(&log, 'x');
    Check(!planner.AddAction('s', duplicate), "planner: an action's id is taken once");
    delete duplicate;
    WorldState goal;
    goal.Add({EnemyDead, true});
    planner.SetTarget(goal);

    planner.Update();
    Check(planner.Solution() == std::vector<std::uint32_t>{'p', 'r', 's'}, "planner: pick up, reload, shoot");
    Check(log == "+pp" && planner.CurrentActionId() == 'p', "planner: the first action initialized and executed");
    const int before = calls;
    planner.Update();
    Check(!planner.SolutionChanged() && log == "+ppp", "planner: the plan holds while nothing changes");
    Check(calls - before == static_cast<int>(planner.Current().Properties().size()), "planner: only what it planned from is evaluated again");

    hasWeapon = true;
    planner.Update();
    Check(planner.SolutionChanged() && planner.Solution() == std::vector<std::uint32_t>{'r', 's'}, "planner: a property changed, a new plan");
    Check(log == "+ppp-p+rr", "planner: the old action finalized, the new one initialized");

    // A shortcut costs its weight.
    Step* knife = Make('k', {}, {{EnemyDead, true}});
    knife->SetWeight(5);
    planner.AddAction('k', knife);
    planner.Update();
    Check(planner.Solution() == std::vector<std::uint32_t>{'r', 's'}, "planner: the cheaper way (2 against 5)");
    knife->SetWeight(1);
    planner.RemoveAction('r');
    planner.Update();
    Check(planner.Solution() == std::vector<std::uint32_t>{'k'}, "planner: the only way left");

    enemyDead = true;
    planner.Update();
    Check(planner.Solution().empty() && !planner.Failed(), "planner: nothing to do when the goal holds");

    WorldState impossible;
    impossible.Add({Missing, true});
    planner.SetTarget(impossible);
    planner.Update();
    Check(planner.Failed(), "planner: no plan for a property nothing gives");

    WorldState a, b;
    a.Add({2, true});
    a.Add({1, false});
    a.Add({2, false});
    b.Add({1, false});
    Check(a.Properties().size() == 2 && a.Properties()[0].condition == 1 && !a.Property(2)->value, "world_state: sorted, one per id");
    Check(a.Includes(b) && !b.Includes(a) && a.Property(7) == nullptr, "world_state: includes, property");
    PropertyStorage storage;
    storage.Set(4, true);
    storage.Set(4, false);
    Check(storage.Has(4) && !storage.Get(4) && !storage.Has(5), "property_storage");
}

void TestCharacters()
{
    using namespace noolith;
    using namespace noolith::game;
    const std::map<std::string, std::string> files = {
        {"configs/gameplay/chars.xml",
            "<xml>"
            "<specific_character id=\"novice_a\"><class>sim_novice</class><rank>10</rank><reputation>0</reputation>"
            "<community>Stalker</community><visual>actors\\a</visual><name>st_a</name><money min=\"50\" max=\"20\"/></specific_character>"
            "<specific_character id=\"novice_b\"><class>sim_novice</class><rank>12</rank><community>stalker</community><visual>actors\\b</visual></specific_character>"
            "<specific_character id=\"veteran\"><class>sim_novice</class><rank>90</rank><community>stalker</community></specific_character>"
            "<specific_character id=\"fallback\" team_default=\"1\"><class>sim_novice</class><rank>500</rank></specific_character>"
            "<specific_character id=\"story\" no_random=\"1\"><class>sim_novice</class><rank>11</rank></specific_character>"
            "</xml>"},
        {"configs/gameplay/profiles.xml",
            "<xml><character id=\"novice\"><class>sim_novice</class><rank>11</rank></character>"
            "<character id=\"named\"><specific_character>veteran</specific_character></character></xml>"},
    };
    auto read = [&](const std::string& path, std::string& text) {
        auto it = files.find(path);
        if (it == files.end())
            return false;
        text = it->second;
        return true;
    };
    const Ini system("[profiles]\nspecific_characters_files = chars\nfiles = profiles\n"
                     "[game_relations]\ncommunities = stalker, 0, bandit, 1\n"
                     "[communities_relations]\nstalker = 0, -1000\nbandit = -1000, 50\n",
        "", [](const std::string&, std::string&) { return false; }, [](const std::string&, const std::string&) { return std::vector<std::string>(); });

    CharacterLibrary library;
    Check(library.Load(system, [&](const std::string& path, std::string& text) { return read("configs/" + path, text); }) && library.Count() == 5,
        "characters: the specific characters load");
    const SpecificCharacter* a = library.Find("novice_a");
    Check(a && a->community == "stalker" && a->visual == "actors\\a" && a->name == "st_a" && a->rank == 10, "characters: a character's fields");
    Check(a && a->moneyMin == 50 && a->moneyMax == 50, "characters: money's max is at least its min");
    auto none = [](const std::string&) { return false; };
    auto first = [](int) { return 0; };
    Check(library.Pick("novice", none, first) == "novice_a", "characters: a profile picks a character of its class near its rank");
    Check(library.Pick("novice", [](const std::string& id) { return id == "novice_a"; }, first) == "novice_b", "characters: one that isn't taken");
    Check(library.Pick("novice", [](const std::string& id) { return id != "fallback"; }, first) == "fallback",
        "characters: all taken, a community default");
    Check(library.Pick("named", none, first) == "veteran", "characters: a profile's own character");
    Check(library.Pick("novice_b", none, first) == "novice_b" && library.Pick("nobody", none, first).empty(), "characters: a character id, and none");

    Communities communities;
    Check(communities.Load(system) && communities.Index("Bandit") == 1 && communities.Name(0) == "stalker" && communities.Index("monolith") == -1,
        "communities: the list");
    Check(communities.Relation(0, 1) == -1000 && communities.Relation(1, 1) == 50 && communities.Relation(0, 0) == 0, "communities: their relations");
    communities.SetRelation(0, 1, 500);
    Check(communities.Relation(0, 1) == 500, "communities: a relation set");

    // A spawn packet (M_SPAWN, version 128) with a state of three bytes.
    std::vector<std::uint8_t> packet;
    auto u8 = [&](std::uint8_t v) { packet.push_back(v); };
    auto u16 = [&](std::uint16_t v) { u8(static_cast<std::uint8_t>(v)); u8(static_cast<std::uint8_t>(v >> 8)); };
    auto f32 = [&](float v) { std::uint8_t b[4]; std::memcpy(b, &v, 4); packet.insert(packet.end(), b, b + 4); };
    auto str = [&](const char* v) { packet.insert(packet.end(), v, v + std::strlen(v) + 1); };
    u16(1);
    str("stalker");
    str("esc_wolf");
    u8(0);
    u8(0xFE);
    f32(1.0f); f32(2.0f); f32(3.0f);
    f32(0.0f); f32(1.5f); f32(0.0f);
    u16(0);      // respawn time
    u16(0xFFFF); // id
    u16(0xFFFF); // parent
    u16(0xFFFF); // phantom
    u16(1 << 5); // flags: has a version
    u16(128);
    u16(1);      // game type
    u16(12);     // script version
    u16(0);      // client data
    u16(42);     // spawn id
    u16(5);      // state size (counting itself)
    u8(7); u8(8); u8(9);
    SpawnEntity entity;
    Check(ReadSpawnEntity(packet.data(), packet.size(), entity) && entity.section == "stalker" && entity.name == "esc_wolf" && entity.version == 128 &&
            entity.spawnId == 42 && entity.position[2] == 3.0f && entity.angles[1] == 1.5f && entity.state == std::vector<std::uint8_t>({7, 8, 9}),
        "all.spawn: a spawn packet");
    Check(!ReadSpawnEntity(packet.data(), 20, entity), "all.spawn: a packet that ends early doesn't read");
}

void TestScheduler()
{
    // CSheduler's intervals: a person or monster (CCustomMonster: t_min 100, t_max 250).
    ObjectScheduler::Scheduled monster;
    monster.tMin = 100;
    monster.tMax = 250;
    Check(ObjectScheduler::Interval(monster) == 100, "scheduler: a monster at the camera every 100 ms");
    monster.scale = 0.5f; // 100 m away
    Check(ObjectScheduler::Interval(monster) == 362, "scheduler: at 100 m every 362 ms");
    monster.scale = 5.0f; // 1 km away
    Check(ObjectScheduler::Interval(monster) == 625, "scheduler: far away every (1000 + t_max) / 2 ms");
    ObjectScheduler::Scheduled actor; // CActor: t_min = t_max = 1
    actor.tMin = actor.tMax = 1;
    Check(ObjectScheduler::Interval(actor) == 30, "scheduler: never more often than every 30 ms");
    ObjectScheduler::Scheduled plain; // ScheduledBase: 20 .. 1000
    plain.scale = 1.0f;
    Check(ObjectScheduler::Interval(plain) == 1000, "scheduler: a plain object at 200 m every second");

    // Three monsters at 0, 100 and 200 m, a frame every 16 ms for 2 s.
    ObjectScheduler scheduler;
    double fakeClock = 0.0;
    scheduler.clock = [&fakeClock] { return fakeClock; };
    std::map<std::uint32_t, std::vector<std::uint32_t>> deltas;
    const float scales[] = {0.0f, 0.5f, 1.0f};
    auto query = [&](std::uint32_t id, ObjectScheduler::Scheduled& s) {
        s.tMin = 100;
        s.tMax = 250;
        s.scale = scales[id];
        return true;
    };
    auto update = [&](std::uint32_t id, std::uint32_t dt) { deltas[id].push_back(dt); };
    for (std::uint32_t id = 0; id < 3; ++id)
        scheduler.Register(id, 1000);
    Check(scheduler.Update(1000, query, update) == 0, "scheduler: nothing on the step it registered in");
    for (std::uint32_t time = 1016; time <= 3000; time += 16)
        scheduler.Update(time, query, update);
    Check(deltas[0].size() == 18 && deltas[1].size() == 6 && deltas[2].size() == 4,
        "scheduler: the nearer, the more often (18, 6 and 4 updates in 2 s)");
    Check(deltas[0][0] == 16 && deltas[0][1] == 112 && deltas[1][1] == 368 && deltas[2][1] == 640,
        "scheduler: dt is the time since the object's last update");
    Check(scheduler.Registered(1) && scheduler.Count() == 3, "scheduler: registered");

    // An object that unregisters another, and one that unregisters itself, in their updates.
    int calls[3] = {0, 0, 0};
    auto leaving = [&](std::uint32_t id, std::uint32_t) {
        ++calls[id];
        if (id == 0)
            scheduler.Unregister(0);
        scheduler.Unregister(2);
    };
    for (std::uint32_t time = 4000; time <= 6000; time += 16)
        scheduler.Update(time, query, leaving);
    Check(calls[0] == 1 && calls[2] == 0 && calls[1] > 3 && !scheduler.Registered(0) && !scheduler.Registered(2) && scheduler.Count() == 1,
        "scheduler: unregistering from inside an update");
    // shedule_Needed false: gone for good.
    scheduler.Update(7000, [](std::uint32_t, ObjectScheduler::Scheduled&) { return false; }, leaving);
    Check(scheduler.Count() == 0, "scheduler: an object that needs no update leaves");

    // The frame's time: 30 objects all due, each update taking 4 ms. A step stops after the third
    // update past its time (10 ms to start with), the rest wait for the next frames, and the
    // time allowed grows while it falls behind.
    ObjectScheduler busy;
    busy.clock = [&fakeClock] { return fakeClock; };
    for (std::uint32_t id = 0; id < 30; ++id)
        busy.Register(id, 0);
    auto near = [](std::uint32_t, ObjectScheduler::Scheduled& s) {
        s.tMin = 100;
        s.tMax = 250;
        return true;
    };
    auto slow = [&](std::uint32_t, std::uint32_t) { fakeClock += 4.0; };
    const std::uint32_t first = busy.Update(16, near, slow);
    const float loadAfterOne = busy.Load();
    std::uint32_t total = first;
    int steps = 1;
    for (std::uint32_t time = 32; total < 30 && steps < 100; time += 16, ++steps)
        total += busy.Update(time, near, slow);
    Check(first == 3 && loadAfterOne > 10.0f && total == 30 && steps > 3 && steps <= 10,
        "scheduler: a step stops when its time is used, the rest follow in the next frames");
    for (std::uint32_t time = 10000; time < 20000; time += 16)
        busy.Update(time, near, [](std::uint32_t, std::uint32_t) {});
    Check(busy.Load() < 3.5f, "scheduler: the time allowed shrinks again while it keeps up (3 ms at least)");
}

void TestDialogs()
{
    using namespace noolith;
    using namespace noolith::game;
    const std::map<std::string, std::string> files = {
        {"gameplay/infos.xml",
            "<xml><info_portion id=\"knows_job\"><dialog>job_dialog</dialog><disable>old_news</disable><task>t1</task></info_portion>"
            "<info_portion id=\"plain\"/></xml>"},
        {"gameplay/talks.xml",
            "<xml>"
            "<dialog id=\"hello_dialog\"><phrase_list><phrase id=\"0\"><text>hello_0</text><next>1</next></phrase>"
            "<phrase id=\"1\"><text></text></phrase></phrase_list></dialog>"
            "<dialog id=\"trader_start\"><precondition>scripts.is_trader</precondition><phrase_list>"
            "<phrase id=\"0\"><text>trader_0</text></phrase></phrase_list></dialog>"
            "<dialog id=\"job_dialog\" priority=\"5\"><has_info>knows_job</has_info><phrase_list>"
            "<phrase id=\"0\"><text>job_0</text><next>1</next></phrase>"
            "<phrase id=\"1\"><text>job_1</text><give_info>job_offered</give_info><next>2</next><next>3</next><next>4</next></phrase>"
            "<phrase id=\"2\"><text>job_2_yes</text><action>scripts.take_job</action><next>5</next></phrase>"
            "<phrase id=\"3\"><text>job_3_no</text><is_final>1</is_final></phrase>"
            "<phrase id=\"4\"><text>job_4_hidden</text><dont_has_info>knows_job</dont_has_info></phrase>"
            "<phrase id=\"5\"><script_text>scripts.thanks</script_text></phrase></phrase_list></dialog>"
            "<dialog id=\"chat\"><phrase_list><phrase id=\"0\"><text>chat_0</text><next>1</next></phrase>"
            "<phrase id=\"1\"><text>chat_1</text><next>0</next></phrase></phrase_list></dialog>"
            "<dialog id=\"scripted\"><init_func>scripts.init</init_func></dialog>"
            "</xml>"},
    };
    auto read = [&](const std::string& path, std::string& text) {
        auto it = files.find(path);
        if (it == files.end())
            return false;
        text = it->second;
        return true;
    };
    const Ini system("[dialogs]\nfiles = talks\n[info_portions]\nfiles = infos\n", "",
        [](const std::string&, std::string&) { return false; }, [](const std::string&, const std::string&) { return std::vector<std::string>(); });

    InfoPortionLibrary infos;
    Check(infos.Load(system, read) && infos.Count() == 2, "dialogs: the info portions load");
    const InfoPortion* job = infos.Find("knows_job");
    Check(job && job->dialogs == std::vector<std::string>{"job_dialog"} && job->disables == std::vector<std::string>{"old_news"} &&
              job->tasks == std::vector<std::string>{"t1"} && !infos.Find("nobody_wrote_this"),
        "dialogs: an info portion's dialogs, disabled portions and tasks");

    struct Host : DialogHost
    {
        std::set<std::string> known;
        std::vector<std::string> log;
        const InfoPortionLibrary* portions = nullptr;
        Talk* stopOnAction = nullptr;
        int inits = 0;
        bool trader = false;
        bool HasInfo(const std::string& info) override { return known.count(info) != 0; }
        void TransferInfo(const std::string& info, bool give) override
        {
            if (give)
                known.insert(info);
            else
                known.erase(info);
        }
        bool Precondition(const std::string& function, uint16_t, uint16_t, const std::string&, const std::string&, const std::string&) override
        {
            return function == "scripts.is_trader" ? trader : true;
        }
        void Action(const std::string& function, uint16_t speaker1, uint16_t speaker2, const std::string& dialog, const std::string& phrase) override
        {
            log.push_back(function + " " + std::to_string(speaker1) + " " + std::to_string(speaker2) + " " + dialog + " " + phrase);
            if (stopOnAction)
                stopOnAction->Stop();
        }
        std::string PhraseText(const std::string& function, uint16_t speaker, const std::string&, const std::string& phrase) override
        {
            return function + ":" + std::to_string(speaker) + ":" + phrase;
        }
        std::string ScriptText(const std::string& function, uint16_t, uint16_t, const std::string&, const std::string&) override { return function; }
        void InitDialog(const std::string& function, DialogData& dialog) override
        {
            ++inits;
            log.push_back("init " + function);
            dialog.AddPhrase("s_0", "0", "", kNoGoodwill);
            Phrase* answer = dialog.AddPhrase("s_1", "1", "0", kNoGoodwill);
            if (answer)
                answer->GetPhraseScript()->AddHasInfo("plain");
            dialog.AddPhrase("again", "1", "0", kNoGoodwill);
        }
        std::vector<std::string> ActorInfoDialogs() override
        {
            std::vector<std::string> out;
            for (const std::string& info : known)
                if (const InfoPortion* p = portions ? portions->Find(info) : nullptr)
                    out.insert(out.end(), p->dialogs.begin(), p->dialogs.end());
            return out;
        }
        int Attitude(uint16_t, uint16_t) override { return 0; }
        int Random(int) override { return 0; }
    } host;
    host.portions = &infos;

    DialogLibrary library;
    Check(library.Load(system, read) && library.Count() == 5 && library.Has("chat") && !library.Has("nope"), "dialogs: the dialog files load");
    const std::shared_ptr<DialogData> chat = library.Get("chat", host);
    Check(chat && chat->PhraseCount() == 2 && chat->Find("1") && chat->Find("1")->next == std::vector<std::string>{"0"},
        "dialogs: phrases that lead back to an earlier one are read once");
    const std::shared_ptr<DialogData> scripted = library.Get("scripted", host);
    library.Get("scripted", host);
    Check(scripted && host.inits == 1 && scripted->PhraseCount() == 2 && scripted->Find("0")->next.size() == 1 &&
              scripted->Find("1")->script.hasInfo == std::vector<std::string>{"plain"},
        "dialogs: a dialog without phrases is filled by its init function, once");
    Check(!library.Get("nope", host), "dialogs: no dialog for an unknown id");

    const uint16_t actor = 0, person = 7;
    Talk talk(library, host);
    talk.Start(actor, person, "trader_start", {"chat", "job_dialog"});
    Check(talk.Active() && talk.TopicMode() && talk.Answers().size() == 1 && talk.Answers()[0].text == "hello_0" &&
              talk.Answers()[0].speaker == person && !talk.Answers()[0].actor,
        "dialogs: the person opens with hello_dialog when their start dialog's condition fails, and an empty reply is said by itself");
    Check(talk.Questions().size() == 1 && talk.Questions()[0].id == "chat" && talk.Questions()[0].text == "chat_0",
        "dialogs: the topics are the dialogs whose conditions hold, by their first phrase");

    host.known.insert("knows_job");
    talk.NeedUpdateQuestions();
    Check(!talk.Ask("chat"), "dialogs: nothing can be asked while the questions are stale");
    talk.Update();
    Check(talk.Questions().size() == 2 && talk.Questions()[0].id == "job_dialog" && talk.Questions()[1].id == "chat",
        "dialogs: an info portion opens a dialog, the higher priority first, listed once");

    Check(talk.Ask("job_dialog") && !talk.TopicMode(), "dialogs: picking a topic starts its dialog");
    talk.Update();
    Check(host.known.count("job_offered") && talk.Questions().size() == 2 && talk.Questions()[0].id == "2" && !talk.Questions()[0].finalizer &&
              talk.Questions()[1].id == "3" && talk.Questions()[1].finalizer,
        "dialogs: the person answers by themselves, their phrase gives its info portion, and the actor's phrases are those whose conditions hold");
    Check(!talk.Ask("4"), "dialogs: a phrase that isn't offered can't be said");
    Check(talk.Ask("2"), "dialogs: a phrase is said");
    talk.Update();
    Check(host.log.back() == "scripts.take_job 0 7 job_dialog 2", "dialogs: a phrase's action gets the speaker, the listener, the dialog and the phrase");
    Check(talk.TopicMode() && talk.Answers().size() == 5 && talk.Answers()[3].text == "job_2_yes" && talk.Answers()[3].actor &&
              talk.Answers()[4].text == "scripts.thanks:7:5",
        "dialogs: a phrase's text function is asked for the person's words, and the dialog's end goes back to the topics");

    const float iconRect[4] = {1.0f, 2.0f, 3.0f, 4.0f};
    talk.AddIconedMessage("", "st_item_given", "ui_icon", iconRect, "");
    Check(talk.Answers().size() == 6 && talk.Answers()[5].iconed && talk.Answers()[5].templateName == "iconed_answer_item" &&
              talk.Answers()[5].textureRect[2] == 3.0f,
        "dialogs: a script's message joins the talk with its icon");
    host.stopOnAction = &talk;
    Check(talk.Ask("job_dialog"), "dialogs: the topic can be picked again");
    talk.Update();
    Check(talk.Ask("2") && !talk.Active() && talk.Questions().empty(), "dialogs: an action may end the talk");
    host.stopOnAction = nullptr;

    host.trader = true;
    talk.Start(actor, person, "trader_start", {});
    Check(talk.Answers().size() == 1 && talk.Answers()[0].text == "trader_0" && talk.TopicMode(),
        "dialogs: the person's start dialog is said when its condition holds");
    Check(talk.Questions().size() == 1 && talk.Questions()[0].id == "job_dialog",
        "dialogs: the actor's info portions open their dialogs with anyone");
}

void TestTasks()
{
    using namespace noolith::game;
    const std::string xml =
        "<xml><game_task id=\"find_thing\" prio=\"2\"><title>find_title</title>"
        "<objective><text>find_text</text><icon x=\"50\" y=\"100\" width=\"50\" height=\"60\">ui\\ui_icons_task</icon>"
        "<infoportion_complete>thing_done</infoportion_complete><infoportion_set_complete>thing_reported</infoportion_set_complete>"
        "<function_call_complete>scripts.reward</function_call_complete></objective>"
        "<objective><text>go_there</text><map_location_type hint=\"there_hint\">blue_location</map_location_type>"
        "<object_story_id>the_place</object_story_id><infoportion_complete>been_there</infoportion_complete></objective>"
        "<objective><text>take_it</text><function_complete>scripts.has_it</function_complete></objective>"
        "</game_task></xml>";
    struct Host : TaskHost
    {
        uint64_t time = 1000;
        std::set<std::string> known, holding;
        std::vector<std::string> log;
        std::multiset<std::string> locations;
        uint64_t GameTime() override { return time; }
        bool HasInfo(const std::string& info) override { return known.count(info) != 0; }
        void GiveInfo(const std::string& info) override { known.insert(info); }
        bool Check(const std::string& function, const std::string&) override { return holding.count(function) != 0; }
        void Call(const std::string& function, const std::string& taskId) override { log.push_back("call " + function + " " + taskId); }
        void AddMapLocation(const std::string& type, uint16_t objectId, const std::string& hint, const std::string& taskId) override
        {
            locations.insert(type + " " + std::to_string(objectId));
            log.push_back("location " + type + " " + std::to_string(objectId) + " " + hint + " " + taskId);
        }
        void RemoveMapLocation(const std::string& type, uint16_t objectId) override
        {
            const auto it = locations.find(type + " " + std::to_string(objectId));
            if (it != locations.end())
                locations.erase(it);
        }
        void StateChanged(GameTask& task, TaskObjective* objective, TaskState state) override
        {
            log.push_back("state " + task.id + " " + (objective ? std::to_string(objective->idx) : std::string("-")) + " " +
                          std::to_string(static_cast<int>(state)));
        }
        uint16_t StoryObject(const std::string& storyName) override { return storyName == "the_place" ? uint16_t(42) : kNoTaskObject; }
        void Error(const std::string& message) override { log.push_back("error " + message); }
    } host;

    TaskManager manager(host);
    Check(manager.LoadDefinitions([&](const std::string& path, std::string& text) {
        if (path != "gameplay/game_tasks.xml")
            return false;
        text = xml;
        return true;
    }) && manager.HasDefinition("find_thing") && !manager.HasDefinition("nope"),
        "tasks: the task definitions load");

    GameTask* task = manager.Give("find_thing", 0);
    Check(task && task->state == TaskState::InProgress && task->title == "find_title" && task->description == "find_text" &&
              task->priority == 2 && task->ObjectiveCount() == 3 && task->iconRect[3] == 60.0f,
        "tasks: a task given by its id comes from its definition, in progress");
    Check(task && task->Objective(1).mapObjectId == 42 && task->Objective(1).onMap && host.locations.count("blue_location 42") == 1 &&
              host.log[0] == "location blue_location 42 there_hint find_thing",
        "tasks: an objective's map location is put on the map, on the object its story id names");
    Check(task && manager.ActiveTask() == task && task->ActiveObjective() == 1 && host.log.back() == "state find_thing 0 1",
        "tasks: the new task is the active one, on its first objective, and the actor's task callback hears of it");
    Check(!manager.Give("find_thing", 0), "tasks: a task the actor has had isn't given again");

    host.known.insert("been_there");
    manager.Update();
    Check(task && task->Objective(1).state == TaskState::Completed && host.locations.empty() && task->ActiveObjective() == 2 &&
              host.log.back() == "state find_thing 1 2",
        "tasks: an objective completes by its info portion, leaves the map, and the next becomes the active one");
    host.holding.insert("scripts.has_it");
    manager.Update();
    Check(task && task->Objective(2).state == TaskState::Completed && task->state == TaskState::InProgress && manager.ActiveTask() == task,
        "tasks: an objective completes by its function; the task goes on until its own condition holds");
    host.known.insert("thing_done");
    manager.Update();
    Check(task && task->state == TaskState::Completed && host.known.count("thing_reported") &&
              std::find(host.log.begin(), host.log.end(), "call scripts.reward find_thing") != host.log.end() && !manager.ActiveTask() &&
              task->finishTime == 1000,
        "tasks: completing a task gives its info portions and calls its functions");

    auto timed = std::make_shared<GameTask>();
    timed->SetId("timed");
    timed->SetType(static_cast<int>(TaskType::Additional));
    timed->SetTitle("timed_title");
    timed->AddFailInfo("too_late");
    timed->SetMapLocation("green_location");
    timed->SetMapObjectId(7);
    GameTask* given = manager.Give(timed, 10);
    Check(given == timed.get() && host.locations.count("green_location 7") == 1 && host.log.back() == "state timed - 1" &&
              manager.ActiveTask() == given,
        "tasks: a task the scripts built is given as it is, and one without objectives reports itself alone");
    auto twin = std::make_shared<GameTask>();
    twin->SetId("timed");
    Check(!manager.Give(twin, 0) && host.log.back().rfind("error task [timed] already inprocess", 0) == 0,
        "tasks: a task whose id is in progress is refused");
    given->ChangeMapLocation(host, "red_location", 9);
    Check(host.locations.count("green_location 7") == 0 && host.locations.count("red_location 9") == 1, "tasks: a task's map location can be moved");
    host.time += 10001;
    manager.Update();
    Check(given->state == TaskState::Fail && host.locations.empty(), "tasks: a task with a time limit fails when it runs out");

    manager.AllowMultipleTasks(true);
    auto story = std::make_shared<GameTask>();
    story->SetId("story");
    story->SetPriority(5);
    auto side = std::make_shared<GameTask>();
    side->SetId("side");
    side->SetType(static_cast<int>(TaskType::Additional));
    manager.Give(story, 0);
    manager.Give(side, 0);
    Check(manager.ActiveTask(TaskType::Storyline) == story.get() && manager.ActiveTask(TaskType::Additional) == side.get(),
        "tasks: with two task slots, a storyline and an additional task are active side by side");
    manager.SetState("side", TaskState::Completed);
    manager.SetState("nope", TaskState::Completed);
    Check(side->state == TaskState::Completed && !manager.ActiveTask(TaskType::Additional) &&
              host.log.back().rfind("error actor does not has task [nope]", 0) == 0,
        "tasks: the scripts set a task's state by its id");
}

void TestNews()
{
    using namespace noolith::game;
    NewsLog log;
    GameNews now;
    now.text = "now";
    log.Add(now, 5000);
    GameNews later;
    later.text = "later";
    later.showTime = 3000;
    log.AddDeferred(later, 2000, 10000);
    log.Update(11999, 6000);
    Check(log.All().size() == 1 && log.All()[0].receiveTime == 5000 && log.DeferredCount() == 1, "news: delayed news waits for its time");
    Check(log.TakeNew().size() == 1 && log.TakeNew().empty(), "news: the HUD takes each news once");
    log.Update(12000, 7000);
    const std::vector<GameNews> fresh = log.TakeNew();
    Check(log.All().size() == 2 && fresh.size() == 1 && fresh[0].text == "later" && fresh[0].receiveTime == 7000 && fresh[0].showTime == 3000,
        "news: delayed news arrives stamped with the game time it arrived at");
    log.Clear();
    Check(log.All().empty() && log.DeferredCount() == 0, "news: clearing forgets everything");
}

void TestRestrictorShapes()
{
    using namespace noolith::game;
    RestrictorShapes shapes;
    const float position[3] = {100.0f, 0.0f, 50.0f};
    const float turned[3] = {0.0f, 1.5707963f, 0.0f}; // a quarter turn about the vertical
    shapes.SetTransform(position, turned);
    const float center[3] = {0.0f, 10.0f, 0.0f};
    shapes.AddSphere(center, 2.0f);
    // A box 10 long (its own x), 2 high, 4 deep, 20 along the object's x from it.
    const float box[12] = {10.0f, 0.0f, 0.0f, 0.0f, 2.0f, 0.0f, 0.0f, 0.0f, 4.0f, 20.0f, 0.0f, 0.0f};
    shapes.AddBox(box);
    const float inSphere[3] = {101.0f, 10.5f, 50.0f}, outSphere[3] = {103.0f, 10.0f, 50.0f};
    Check(shapes.Inside(inSphere) && !shapes.Inside(outSphere), "shapes: a point is inside a sphere within its radius");
    Check(shapes.Inside(outSphere, 1.1f), "shapes: a tolerance reaches a shape from outside");
    // The quarter turn carries the object's x onto the world's z or -z: the box is 20 away along z, long along z.
    float along[3] = {100.0f, 0.5f, 50.0f}, across[3] = {100.0f, 0.5f, 50.0f};
    const bool positive = [&] {
        float probe[3] = {100.0f, 0.0f, 70.0f};
        return shapes.Inside(probe);
    }();
    along[2] += positive ? 24.5f : -24.5f;
    across[2] += positive ? 20.0f : -20.0f;
    across[0] += 4.5f;
    Check(shapes.Inside(along) && !shapes.Inside(across), "shapes: a box turns with its object: long where it points, narrow across");
    float above[3] = {along[0], 1.5f, along[2]};
    Check(!shapes.Inside(above), "shapes: a point above a box is outside it");
}

void TestDetector()
{
    using namespace noolith;
    using namespace noolith::game;
    const auto noFile = [](const std::string&, std::string&) { return false; };
    const auto noList = [](const std::string&, const std::string&) { return std::vector<std::string>(); };
    const Ini system("[af_a]\naf_rank = 1\ncan_be_controlled = true\n[af_b]\naf_rank = 2\n[medkit]\nclass = II_MEDKI\n"
                     "[det_simple]\nclass = DET_SIMP\naf_radius = 30\naf_vis_radius = 3\naf_class_1 = af_a\naf_sound_1_ = detectors\\art_beep1\naf_freq_1 = 0.05, 2\n"
                     "af_class_2 = af_b\naf_sound_2_ = detectors\\art_beep1\naf_freq_2 = 0.05, 2\n"
                     "[det_adv]:det_simple\nclass = DET_ADVA\naf_vis_radius = 4\n[det_elite]:det_simple\nclass = DET_ELIT\n",
        "", noFile, noList);
    DetectorParams simple, advanced, elite, none;
    Check(DetectorParams::Load(system, "det_simple", simple) && simple.kind == DetectorKind::Simple && simple.rank == 1 && simple.types.size() == 2 &&
              simple.types["af_a"].periodNear == 0.05f && simple.types["af_a"].periodFar == 2.0f && simple.types["af_a"].sound == "detectors\\art_beep1",
        "detector: the simple one's artefact kinds, beep periods and sound");
    Check(DetectorParams::Load(system, "det_adv", advanced) && advanced.rank == 2 && advanced.visRadius == 4.0f && DetectorParams::Load(system, "det_elite", elite) &&
              elite.rank == 3 && !DetectorParams::Load(system, "medkit", none),
        "detector: the classes' ranks; another item isn't one");

    DetectedArtefact a, b;
    ReadArtefactDetection(system, "af_a", a);
    ReadArtefactDetection(system, "af_b", b);
    a.id = 1;
    b.id = 2;
    Check(a.rank == 1 && a.canHide && b.rank == 2 && !b.canHide, "detector: an artefact's rank and whether it hides");
    a.position[0] = 15.0f;
    b.position[0] = 5.0f;
    const float at[3] = {0.0f, 0.0f, 0.0f};

    Detector det;
    det.params = simple;
    Detector::Frame f = det.Update(0.1f, at, at, {a, b});
    Check(f.hasNearest && f.nearest == 1 && std::fabs(f.signal - 0.5f) < 1e-5f && !f.beep && f.seen.empty() && f.dots.empty(),
        "detector: the simple one doesn't find a rank 2 artefact; the signal is the distance over the radius");
    int beeps = 0;
    float flash = 0.0f, frequency = 0.0f;
    for (int i = 0; i < 100; ++i)
    {
        f = det.Update(0.1f, at, at, {a, b});
        if (f.beep)
        {
            ++beeps;
            flash = f.flashSeconds;
            frequency = f.beepFrequency;
        }
    }
    // The period at half the radius: 0.05 + 1.95 * 0.25 = 0.5375 s, so a beep every 7 frames of 0.1 s.
    Check(beeps == 14 && std::fabs(flash - 0.5f) < 1e-5f && std::fabs(frequency - 1.15f) < 1e-5f, "detector: beeps by the distance, with the lamp and the pitch");
    a.position[0] = 2.0f;
    f = det.Update(0.1f, at, at, {a, b});
    Check(f.seen.size() == 1 && f.seen[0] == 1, "detector: a hiding artefact within the visibility radius is seen");

    det.params = advanced;
    det.Reset();
    const float camera[3] = {0.0f, 0.0f, -5.0f};
    b.position[0] = 0.0f;
    b.position[2] = 5.0f;
    a.position[0] = 20.0f;
    f = det.Update(0.1f, at, camera, {a, b});
    Check(f.hasNearest && f.nearest == 2 && f.hasDirection && std::fabs(f.direction[2] - 1.0f) < 1e-5f && f.flashSeconds == 0.0f,
        "detector: the advanced one points from the camera to the nearest artefact");

    det.params = elite;
    f = det.Update(0.1f, at, camera, {a, b});
    Check(f.dots.size() == 2 && !f.beep && !f.hasDirection, "detector: the elite one shows every artefact around on its screen");
    a.position[0] = 40.0f;
    f = det.Update(0.1f, at, camera, {a, b});
    Check(f.dots.size() == 1 && f.dots[0].id == 2, "detector: ... within its radius");

    ArtefactVisibility seen;
    Check(seen.Show() && !seen.Show() && seen.visible && !seen.Update(4.0f, 1) && seen.Update(1.5f, 1) && !seen.visible,
        "detector: an artefact shown hides again five seconds after it was last seen");
    Check(seen.Show() && !seen.Update(10.0f, 0) && seen.visible, "detector: ... unless it has no rank");
}

void TestGrenade()
{
    using namespace noolith;
    using namespace noolith::game;
    const auto noFile = [](const std::string&, std::string&) { return false; };
    const auto noList = [](const std::string&, const std::string&) { return std::vector<std::string>(); };
    const Ini system("[grenade_f1]\nforce_min = 10\nforce_const = 25\nforce_max = 30\nforce_grow_speed = 20\ndestroy_time = 2500\nblast = 3\nblast_r = 5\n"
                     "blast_impulse = 150\nfrags = 12\nfrags_r = 20\nfrag_hit = 0.3\nfrag_hit_impulse = 50\nfragment_speed = 300\nhit_type_blast = explosion\n"
                     "hit_type_frag = fire_wound\nup_throw_factor = 1.2\nexplode_particles = explosions\\explosion_01\nlight_color = 1.9,1.4,0.5\n[medkit]\ncost = 1\n",
        "", noFile, noList);
    GrenadeParams f1, none;
    Check(GrenadeParams::Load(system, "grenade_f1", f1) && !GrenadeParams::Load(system, "medkit", none) && f1.destroyTimeMs == 2500 && f1.frags == 12 &&
              f1.blastType == HitType::Explosion && f1.fragType == HitType::FireWound && std::fabs(f1.lightColor[1] - 1.4f) < 1e-5f,
        "grenade: a section's throw, blast and fragments");

    GrenadeThrow hand(f1);
    Check(hand.Start(true) && !hand.Start(false) && hand.Active(), "grenade: one throw at a time");
    hand.Hold(1.0f);
    Check(hand.Release() == 25.0f && !hand.Active(), "grenade: the fire key throws at the constant force");
    hand.Start(false);
    hand.Hold(0.5f);
    Check(std::fabs(hand.Factor() - 0.5f) < 1e-5f, "grenade: the other key winds the throw up while it's held");
    hand.Hold(5.0f);
    Check(hand.Release() == 30.0f, "grenade: ... up to the greatest force");
    const float forward[3] = {0.0f, 0.0f, 2.0f}, running[3] = {1.0f, 0.0f, 0.0f};
    float velocity[3];
    GrenadeVelocity(forward, 25.0f, running, velocity);
    Check(velocity[0] == 1.0f && velocity[2] == 25.0f, "grenade: leaves with its force along the throw and the thrower's own speed");

    const float centre[3] = {0.0f, 0.0f, 0.0f}, on[3] = {0.0f, 0.0f, 0.0f}, near[3] = {5.0f, 0.0f, 0.0f}, far[3] = {6.0f, 0.0f, 0.0f};
    Check(GrenadeBlast(f1, centre, on).power == 3.0f, "grenade: the whole blast at its middle");
    const BlastHit edge = GrenadeBlast(f1, centre, near);
    Check(std::fabs(edge.power - 1.0f) < 1e-5f && std::fabs(edge.impulse - 50.0f) < 1e-4f, "grenade: a third of it at the blast radius");
    const float lifted = std::sqrt(1.2f * 1.2f + 1.0f);
    Check(std::fabs(edge.direction[0] - 1.0f / lifted) < 1e-5f && std::fabs(edge.direction[1] - 1.2f / lifted) < 1e-5f, "grenade: the push is thrown upwards");
    Check(std::fabs(GrenadeBlast(f1, centre, near, 0.5f).power - 0.5f) < 1e-5f && !GrenadeBlast(f1, centre, far).Any(), "grenade: less behind cover, nothing past the radius");
    const std::vector<Shot> frags = GrenadeFragments(f1, centre, 0, 7);
    bool unit = frags.size() == 12;
    for (const Shot& s : frags)
        unit = unit && std::fabs(s.direction[0] * s.direction[0] + s.direction[1] * s.direction[1] + s.direction[2] * s.direction[2] - 1.0f) < 1e-4f &&
               s.maxDistance == 20.0f && s.power == 0.3f && s.type == HitType::FireWound && s.weapon == 7;
    Check(unit, "grenade: its fragments fly every way as bullets");
}

void TestUpgrades()
{
    using namespace noolith;
    using namespace noolith::game;
    const auto noFile = [](const std::string&, std::string&) { return false; };
    const auto noList = [](const std::string&, const std::string&) { return std::vector<std::string>(); };
    // A rifle with two rows: a -> (c or d), and b on its own, as the games lay them out.
    const Ini system("[wpn]\nupgrades = gr_a, gr_b\nupgrade_scheme = scheme_1\ninstalled_upgrades = up_b\ncam_dispersion = 0.5\ninv_weight = 3\nscope_status = 0\n"
                     "[gr_a]\nelements = up_a\n[gr_cd]\nelements = up_c, up_d\n[gr_b]\nelements = up_b\n"
                     "[up_a]\nscheme_index = 0, 0\nknown = 1\neffects = gr_cd\nsection = sect_a\nproperty = prop_recoil\nprecondition_functor = f.pre\nprecondition_parameter = a\n"
                     "effect_functor = f.eff\neffect_parameter = x\nprereq_functor = f.req\nprereq_params = \nname = st_a\ndescription = st_a_d\nicon = ui_a\n"
                     "[up_c]\nscheme_index = 1, 0\nknown = 1\nsection = sect_c\nprecondition_functor = f.pre\nprecondition_parameter = c\n"
                     "[up_d]\nscheme_index = 1, 1\nsection = sect_d\n"
                     "[up_b]\nscheme_index = 0, 1\nknown = 1\nsection = sect_b\n"
                     "[sect_a]\ncost = 550\ncam_dispersion = -0.16\n[sect_c]\ncam_dispersion = -0.1\ninv_weight = -0.5\n[sect_d]\ncost = 1\n[sect_b]\nscope_status = 1\n[plain]\ncost = 1\n",
        "", noFile, noList);
    UpgradeManager manager(system);
    int money = 0;
    std::vector<std::string> effects;
    manager.host.precondition = [&](const std::string&, const std::string& parameter, const std::string&) { return parameter == "c" && money < 100 ? 1 : 0; };
    manager.host.effect = [&](const std::string& functor, const std::string&, const std::string& section, bool loading) {
        effects.push_back(functor + ":" + section + (loading ? ":loading" : ""));
    };
    Check(manager.Scheme("wpn") == "scheme_1" && manager.Scheme("plain").empty() && manager.UpgradesOf("wpn").size() == 4 && manager.ByIndex("wpn", 1, 1) &&
              manager.ByIndex("wpn", 1, 1)->id == "up_d" && manager.Find("up_a")->properties.size() == 1,
        "upgrades: an item's tree, its scheme and the cells");

    std::vector<std::string> installed;
    manager.InitInstall("wpn", installed);
    Check(installed.size() == 1 && installed[0] == "up_b" && effects.empty() && manager.Text("wpn", installed, "scope_status") == "1",
        "upgrades: an item comes with its installed upgrades");
    money = 1000;
    const bool parents = manager.CanInstall("wpn", installed, "up_c") == UpgradeResult::Parents;
    money = 0;
    Check(parents && manager.CanInstall("wpn", installed, "up_d") == UpgradeResult::Unknown &&
              manager.CanInstall("wpn", installed, "up_b") == UpgradeResult::Installed && manager.CanInstall("plain", installed, "up_a") == UpgradeResult::NoSuch,
        "upgrades: not before what it builds on, not unknown ones, not twice");
    Check(manager.Install("wpn", installed, "up_a") && installed.size() == 2 && std::fabs(manager.Value("wpn", installed, "cam_dispersion") - 0.34f) < 1e-5f &&
              effects.back() == "f.eff:sect_a",
        "upgrades: an installed upgrade adds its numbers to the item's");
    Check(manager.CanInstall("wpn", installed, "up_c") == UpgradeResult::CantDo, "upgrades: the scripts' precondition can refuse (no money)");
    money = 1000;
    Check(manager.MakeKnown("up_d") && manager.Install("wpn", installed, "up_c") && manager.CanInstall("wpn", installed, "up_d") == UpgradeResult::Group &&
              std::fabs(manager.Value("wpn", installed, "inv_weight") - 2.5f) < 1e-5f,
        "upgrades: one of a group shuts out the others");
}

void TestTrade()
{
    using namespace noolith;
    using namespace noolith::game;
    const auto noFile = [](const std::string&, std::string&) { return false; };
    const auto noList = [](const std::string&, const std::string&) { return std::vector<std::string>(); };
    const Ini system("[trade]\nbuy_price_factor_hostile = 0.2\nbuy_price_factor_friendly = 0.4\nsell_price_factor_hostile = 2\nsell_price_factor_friendly = 1.5\n"
                     "[medkit]\ncost = 100\n[vodka]\ncost = 50\n[wpn_pm]\ncost = 400\n",
        "", noFile, noList);
    const Ini lists("[buy]\nmedkit = 0.5, 0.3\nvodka\nwpn_pm = 0.6\nno_such_item = 1, 1\n[sell]\nmedkit = 1.2, 2\n[show]\nvodka\nmedkit = 1\n", "", noFile, noList);

    TradeParameters trader;
    trader.LoadDefaults(system);
    Check(trader.Factors(TradeParameters::Action::Buy, "bread").friendFactor == 0.2f && trader.Factors(TradeParameters::Action::Sell, "bread").enemyFactor == 1.5f,
        "trade: the game's default factors");
    trader.Process(TradeParameters::Action::Buy, lists, "buy", system);
    trader.Process(TradeParameters::Action::Sell, lists, "sell", system);
    trader.ProcessShow(lists, "show");
    Check(trader.Enabled(TradeParameters::Action::Buy, "medkit") && !trader.Enabled(TradeParameters::Action::Buy, "vodka") &&
              trader.Enabled(TradeParameters::Action::Buy, "bread"),
        "trade: a list enables items with factors, forbids those named alone, and leaves the rest to the defaults");
    Check(trader.Factors(TradeParameters::Action::Buy, "wpn_pm").friendFactor == 0.6f && trader.Factors(TradeParameters::Action::Buy, "wpn_pm").enemyFactor == 0.6f,
        "trade: one factor counts for both relations");
    Check(!trader.Shown("vodka") && trader.Shown("medkit") && trader.Shown("bread"), "trade: the items a show list names alone aren't shown");

    // medkit bought by the trader at 0.5 (friend) to 0.3 (enemy) of its 100.
    Check(TradePrice(trader, TradeParameters::Action::Buy, "medkit", 100.0f, 1.0f, 1000, 1.0f) == 50 &&
              TradePrice(trader, TradeParameters::Action::Buy, "medkit", 100.0f, 1.0f, -1000, 1.0f) == 30 &&
              TradePrice(trader, TradeParameters::Action::Buy, "medkit", 100.0f, 1.0f, 0, 1.0f) == 40,
        "trade: the price lies between the enemy's and the friend's factor by the attitude");
    Check(TradePrice(trader, TradeParameters::Action::Sell, "medkit", 100.0f, 1.0f, 1000, 1.0f) == 120 &&
              TradePrice(trader, TradeParameters::Action::Sell, "medkit", 100.0f, 1.0f, kNoTradeGoodwill, 1.0f) == 200,
        "trade: selling has its own factors, and no attitude counts as the worst");
    Check(TradePrice(trader, TradeParameters::Action::Buy, "vodka", 50.0f, 1.0f, 0, 1.0f) == 0, "trade: an item the trader doesn't buy has no price");
    const int worn = TradePrice(trader, TradeParameters::Action::Buy, "wpn_pm", 400.0f, 0.5f, 0, 1.0f);
    Check(worn > 0 && worn < 240 && TradePrice(trader, TradeParameters::Action::Buy, "wpn_pm", 400.0f, 1.0f, 0, 0.5f) == 120,
        "trade: wear lowers the price, and the scripts' discount applies last");
}

int main()
{
    std::cout << "NoolithData tests\n";
    TestCrc();
    TestLzo();
    TestWildcards();
    TestDds();
    TestText();
    TestCoordinates();
    TestRobustness();
    TestArchive();
    TestAnomalyInstall();
    TestManifest();
    TestIni();
    TestWeatherBlending();
    TestSunDirection();
    TestWeatherConfigs();
    TestUi();
    TestUiSocTextures();
    TestUiSearch();
    TestUiTrade();
    TestUiScope();
    TestPostProcess();
    TestSavedGames();
    TestVideo();
    TestActor();
    TestAiGraphs();
    TestPlayerHud();
    TestCombat();
    TestWorldItems();
    TestAnomalies();
    TestCharacters();
    TestDialogs();
    TestTasks();
    TestNews();
    TestRestrictorShapes();
    TestTrade();
    TestDetector();
    TestGrenade();
    TestUpgrades();
    TestActionPlanner();
    TestScheduler();
    if (const char* game = std::getenv("NOOLITH_TEST_GAME"))
        TestGame(game);
    std::cout << (g_failures ? "FAILED\n" : "PASSED\n");
    return g_failures ? 1 : 0;
}
