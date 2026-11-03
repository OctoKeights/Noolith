// Self-tests for NoolithData. No test framework needed: returns non-zero on failure.
// Set the environment variable NOOLITH_TEST_GAME to a game folder to also read and CRC-check
// every file in that install.

#include "NoolithData/Compression.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/VirtualFileSystem.h"

#include <cstdlib>
#include <cstring>
#include <iostream>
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

void TestGame(const char* folder)
{
    auto install = IdentifyInstall(std::filesystem::u8path(folder));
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
    if (const char* game = std::getenv("NOOLITH_TEST_GAME"))
        TestGame(game);
    std::cout << (g_failures ? "FAILED\n" : "PASSED\n");
    return g_failures ? 1 : 0;
}
