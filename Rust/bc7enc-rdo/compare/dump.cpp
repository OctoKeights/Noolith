// The C++ half of the comparison with bc7enc_rdo: runs the library over made-up blocks and
// prints a running hash of what comes out. examples/dump.rs prints the same from the Rust port,
// and compare/compare.sh compares the two.
//
//   dump bc7decomp <seed> <blocks>   BC7 blocks of every mode (and of none) unpacked

#include "bc7decomp.h"

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

namespace
{
// The two programs make the same blocks from the same seed: a 64-bit linear congruential
// generator, the high half of its state.
struct Random
{
    std::uint64_t state;
    std::uint32_t Next()
    {
        state = state * 6364136223846793005ull + 1442695040888963407ull;
        return static_cast<std::uint32_t>(state >> 32);
    }
};

// FNV-1a, 64 bits.
struct Hash
{
    std::uint64_t value = 14695981039346656037ull;
    void Add(const void* data, std::size_t size)
    {
        const unsigned char* bytes = static_cast<const unsigned char*>(data);
        for (std::size_t i = 0; i < size; ++i)
        {
            value ^= bytes[i];
            value *= 1099511628211ull;
        }
    }
};

void DumpBc7Decomp(std::uint64_t seed, std::uint32_t blocks)
{
    Random random{seed};
    Hash hash;
    std::uint32_t unpacked[9] = {};
    for (std::uint32_t i = 0; i < blocks; ++i)
    {
        std::uint8_t block[16];
        for (int k = 0; k < 16; ++k)
            block[k] = static_cast<std::uint8_t>(random.Next());
        // Every third block is of a mode chosen in turn (8: of none); the rest are as they fell.
        if (i % 3 == 0)
        {
            const std::uint32_t mode = (i / 3) % 9;
            block[0] = mode == 8 ? std::uint8_t{0} : static_cast<std::uint8_t>((block[0] & ~((2u << mode) - 1)) | (1u << mode));
        }
        bc7decomp::color_rgba pixels[16];
        std::memset(pixels, 0xEE, sizeof pixels);
        const bool ok = bc7decomp::unpack_bc7(block, pixels);
        std::uint32_t mode = 0;
        while (mode < 8 && !(block[0] & (1u << mode)))
            ++mode;
        unpacked[mode] += ok ? 1 : 0;
        const std::uint8_t flag = ok ? 1 : 0;
        hash.Add(&flag, 1);
        hash.Add(pixels, sizeof pixels);
        if ((i + 1) % 100000 == 0 || i + 1 == blocks)
            std::printf("bc7decomp %u %016llx\n", i + 1, static_cast<unsigned long long>(hash.value));
    }
    std::printf("bc7decomp unpacked by mode:");
    for (std::uint32_t mode = 0; mode < 9; ++mode)
        std::printf(" %u", unpacked[mode]);
    std::printf("\n");
}
} // namespace

int main(int argc, char** argv)
{
    if (argc < 4)
    {
        std::fprintf(stderr, "usage: dump <what> <seed> <blocks>   (see the top of dump.cpp)\n");
        return 2;
    }
    const std::uint64_t seed = std::strtoull(argv[2], nullptr, 10);
    const std::uint32_t blocks = static_cast<std::uint32_t>(std::strtoul(argv[3], nullptr, 10));
    if (std::strcmp(argv[1], "bc7decomp") == 0)
        DumpBc7Decomp(seed, blocks);
    else
        return 2;
    return 0;
}
