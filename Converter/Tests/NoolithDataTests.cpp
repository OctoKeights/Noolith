// Self-tests for NoolithData. No test framework needed: returns non-zero on failure.

#include "NoolithData/Compression.h"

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

} // namespace

int main()
{
    std::cout << "NoolithData tests\n";
    TestCrc();
    TestLzo();
    std::cout << (g_failures ? "FAILED\n" : "PASSED\n");
    return g_failures ? 1 : 0;
}
