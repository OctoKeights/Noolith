// Self-tests for NoolithData. No test framework needed: returns non-zero on failure.
// Set the environment variable NOOLITH_TEST_GAME to a game folder to also read and CRC-check
// every file in that install.

#include "NoolithData/Compression.h"
#include "NoolithData/FileIo.h"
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

#include <algorithm>
#include <atomic>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <iostream>
#include <map>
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
            vfs.Read(file);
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

int main()
{
    std::cout << "NoolithData tests\n";
    TestCrc();
    TestLzo();
    TestWildcards();
    TestDds();
    TestText();
    TestCoordinates();
    TestIni();
    if (const char* game = std::getenv("NOOLITH_TEST_GAME"))
        TestGame(game);
    std::cout << (g_failures ? "FAILED\n" : "PASSED\n");
    return g_failures ? 1 : 0;
}
