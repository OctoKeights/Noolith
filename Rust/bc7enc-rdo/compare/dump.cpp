// The C++ half of the comparison with bc7enc_rdo: runs the library over made-up blocks and
// prints a running hash of what comes out. examples/dump.rs prints the same from the Rust port,
// and compare/compare.sh compares the two.
//
//   dump bc7decomp <seed> <blocks>   BC7 blocks of every mode (and of none) unpacked
//   dump unpack <seed> <blocks>      BC1, BC3, BC4 and BC5 blocks unpacked every way, and solid
//                                    BC1 blocks made
//   dump bc1 <seed> <blocks>         made-up pixels packed as BC1 at every level, with every
//                                    flag, for each way of interpolating, and unpacked again
//   dump bc345 <seed> <blocks>       the same pixels packed as BC3, BC4 and BC5, each way

#include "bc7decomp.h"
#include "rgbcx.h"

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
// Sixteen made-up pixels of one of eight kinds, the same in both programs.
void MakePixels(Random& random, std::uint8_t pixels[64])
{
    const std::uint32_t kind = random.Next() % 8;
    auto byte = [&random] { return static_cast<std::uint8_t>(random.Next()); };
    auto clamp = [](int v) { return static_cast<std::uint8_t>(v < 0 ? 0 : (v > 255 ? 255 : v)); };
    switch (kind)
    {
    case 0: // noise
        for (int i = 0; i < 64; ++i)
            pixels[i] = byte();
        break;
    case 1: // from one colour to another, with a little noise
    {
        std::uint8_t a[4], b[4];
        for (int c = 0; c < 4; ++c)
            a[c] = byte(), b[c] = byte();
        const std::uint32_t noise = random.Next() % 9;
        for (int i = 0; i < 16; ++i)
        {
            const int t = static_cast<int>(random.Next() % 256);
            for (int c = 0; c < 4; ++c)
            {
                const int n = noise ? static_cast<int>(random.Next() % (noise + 1)) - static_cast<int>(noise / 2) : 0;
                pixels[i * 4 + c] = clamp((a[c] * (255 - t) + b[c] * t) / 255 + n);
            }
        }
        break;
    }
    case 2: // greys
        for (int i = 0; i < 16; ++i)
        {
            const std::uint8_t v = byte();
            pixels[i * 4] = pixels[i * 4 + 1] = pixels[i * 4 + 2] = v;
            pixels[i * 4 + 3] = byte();
        }
        break;
    case 3: // greys one step apart
    {
        const std::uint32_t base = random.Next() % 255;
        for (int i = 0; i < 16; ++i)
        {
            const std::uint8_t v = static_cast<std::uint8_t>(base + random.Next() % 2);
            pixels[i * 4] = pixels[i * 4 + 1] = pixels[i * 4 + 2] = v;
            pixels[i * 4 + 3] = static_cast<std::uint8_t>(base + random.Next() % 3);
        }
        break;
    }
    case 4: // one colour
    case 5: // one colour but for a pixel
    {
        std::uint8_t a[4];
        for (int c = 0; c < 4; ++c)
            a[c] = byte();
        for (int i = 0; i < 16; ++i)
            for (int c = 0; c < 4; ++c)
                pixels[i * 4 + c] = a[c];
        if (kind == 5)
        {
            const std::uint32_t at = random.Next() % 16;
            for (int c = 0; c < 4; ++c)
                pixels[at * 4 + c] = static_cast<std::uint8_t>(a[c] + 1 + random.Next() % 40);
        }
        break;
    }
    case 6: // dark, with pixels that count as black
        for (int i = 0; i < 16; ++i)
        {
            const bool bright = random.Next() % 4 == 0;
            for (int c = 0; c < 4; ++c)
                pixels[i * 4 + c] = static_cast<std::uint8_t>(bright ? random.Next() : random.Next() % 8);
        }
        break;
    default: // three colours
    {
        std::uint8_t palette[3][4];
        for (int k = 0; k < 3; ++k)
            for (int c = 0; c < 4; ++c)
                palette[k][c] = byte();
        for (int i = 0; i < 16; ++i)
        {
            const std::uint32_t k = random.Next() % 3;
            for (int c = 0; c < 4; ++c)
                pixels[i * 4 + c] = palette[k][c];
        }
        break;
    }
    }
}

const rgbcx::bc1_approx_mode kModes[4] = {rgbcx::bc1_approx_mode::cBC1Ideal, rgbcx::bc1_approx_mode::cBC1NVidia, rgbcx::bc1_approx_mode::cBC1AMD,
    rgbcx::bc1_approx_mode::cBC1IdealRound4};

void DumpUnpack(std::uint64_t seed, std::uint32_t blocks)
{
    Random random{seed};
    Hash hash;
    std::uint32_t punchthrough = 0;
    for (std::uint32_t i = 0; i < blocks; ++i)
    {
        std::uint8_t block[16];
        for (int k = 0; k < 16; ++k)
            block[k] = static_cast<std::uint8_t>(random.Next());
        const rgbcx::bc1_approx_mode mode = kModes[i % 4];
        std::uint8_t pixels[64];

        rgbcx::color32 colors[4];
        std::uint8_t flag = rgbcx::unpack_bc1_block_colors(block, colors, mode) ? 1 : 0;
        hash.Add(&flag, 1);
        hash.Add(colors, sizeof colors);

        std::memset(pixels, 0x77, sizeof pixels);
        flag = rgbcx::unpack_bc1(block, pixels, true, mode) ? 1 : 0;
        punchthrough += flag;
        hash.Add(&flag, 1);
        hash.Add(pixels, sizeof pixels);

        std::memset(pixels, 0x77, sizeof pixels);
        flag = rgbcx::unpack_bc1(block + 8, pixels, false, mode) ? 1 : 0;
        hash.Add(&flag, 1);
        hash.Add(pixels, sizeof pixels);

        std::memset(pixels, 0x77, sizeof pixels);
        flag = rgbcx::unpack_bc3(block, pixels, mode) ? 1 : 0;
        hash.Add(&flag, 1);
        hash.Add(pixels, sizeof pixels);

        std::memset(pixels, 0x77, sizeof pixels);
        rgbcx::unpack_bc4(block, pixels, 1);
        rgbcx::unpack_bc4(block + 8, pixels + 16, 3);
        hash.Add(pixels, sizeof pixels);

        std::memset(pixels, 0x77, sizeof pixels);
        rgbcx::unpack_bc5(block, pixels, 0, 1, 4);
        rgbcx::unpack_bc5(block, pixels, 3, 2, 4);
        hash.Add(pixels, sizeof pixels);

        // A solid block of a made-up colour, and of one whose channels are close together.
        if (i % 4 == 0)
            rgbcx::init(kModes[(i / 4) % 4]);
        std::uint8_t solid[8];
        std::uint32_t r = random.Next() % 256, g = random.Next() % 256, b = random.Next() % 256;
        rgbcx::encode_bc1_solid_block(solid, r, g, b, i % 2 == 0);
        hash.Add(solid, sizeof solid);
        g = (r + random.Next() % 3) % 256, b = (r + random.Next() % 3) % 256;
        rgbcx::encode_bc1_solid_block(solid, r, g, b, i % 2 == 1);
        hash.Add(solid, sizeof solid);

        if ((i + 1) % 100000 == 0 || i + 1 == blocks)
            std::printf("unpack %u %016llx\n", i + 1, static_cast<unsigned long long>(hash.value));
    }
    std::printf("unpack punchthrough: %u\n", punchthrough);
}

void DumpBc1(std::uint64_t seed, std::uint32_t blocks)
{
    Random random{seed};
    Hash hash;
    std::uint32_t three_color = 0;
    for (std::uint32_t i = 0; i < blocks; ++i)
    {
        // The four ways of interpolating take turns, a hundred blocks each.
        const rgbcx::bc1_approx_mode mode = kModes[(i / 100) % 4];
        if (i % 100 == 0)
            rgbcx::init(mode);

        std::uint8_t pixels[64];
        MakePixels(random, pixels);

        std::uint8_t forced[16];
        for (int k = 0; k < 16; ++k)
            forced[k] = static_cast<std::uint8_t>(random.Next() % 4);
        const std::uint32_t options = random.Next();
        const std::uint8_t* force = (options & 15) == 0 ? forced : nullptr;

        std::uint8_t block[8];
        std::memset(block, 0xEE, sizeof block);
        if (i % 3 != 2)
        {
            // By level: every level in turn, the slowest (19) once in 64 of its turns.
            std::uint32_t level = i % 20;
            if (level == 19 && (i / 20) % 64 != 0)
                level = 5 + (i / 20) % 3;
            rgbcx::encode_bc1(level, block, pixels, (options & 16) != 0, (options & 32) != 0, force);
        }
        else
        {
            // By flags: any of them, with made-up numbers of orderings and rounds.
            static const std::uint32_t kFlags[13] = {rgbcx::cEncodeBC1UseLikelyTotalOrderings, rgbcx::cEncodeBC1TwoLeastSquaresPasses,
                rgbcx::cEncodeBC1Use3ColorBlocksForBlackPixels, rgbcx::cEncodeBC1Use3ColorBlocks, rgbcx::cEncodeBC1Iterative, rgbcx::cEncodeBC1BoundingBox,
                rgbcx::cEncodeBC1UseFasterMSEEval, rgbcx::cEncodeBC1UseFullMSEEval, rgbcx::cEncodeBC1Use2DLS, rgbcx::cEncodeBC1Use6PowerIters,
                rgbcx::cEncodeBC1TryAllInitialEndponts, rgbcx::cEncodeBC1BoundingBoxInt, 0};
            std::uint32_t flags = 0;
            const std::uint32_t bits = random.Next();
            for (int k = 0; k < 13; ++k)
                if (bits & (1u << k))
                    flags |= kFlags[k];
            // (Without a need for the block's error the encoder takes one first guess only.)
            const bool needs_error = (flags & (rgbcx::cEncodeBC1UseLikelyTotalOrderings | rgbcx::cEncodeBC1Use3ColorBlocks | rgbcx::cEncodeBC1UseFullMSEEval)) != 0;
            if ((bits & (1u << 13)) && needs_error)
                flags |= (random.Next() % 40) << rgbcx::cEncodeBC1EndpointSearchRoundsShift;
            if (!needs_error && !(flags & rgbcx::cEncodeBC1EndpointSearchRoundsMask))
                flags &= ~static_cast<std::uint32_t>(rgbcx::cEncodeBC1TryAllInitialEndponts);
            const std::uint32_t orderings4 = random.Next() % 140, orderings3 = random.Next() % 40;
            rgbcx::encode_bc1(block, pixels, flags, orderings4, orderings3, force);
        }
        hash.Add(block, sizeof block);

        std::uint8_t unpacked[64];
        const std::uint8_t flag = rgbcx::unpack_bc1(block, unpacked, true, mode) ? 1 : 0;
        three_color += flag;
        hash.Add(&flag, 1);
        hash.Add(unpacked, sizeof unpacked);

        if ((i + 1) % 20000 == 0 || i + 1 == blocks)
            std::printf("bc1 %u %016llx\n", i + 1, static_cast<unsigned long long>(hash.value));
    }
    std::printf("bc1 blocks of three colours: %u\n", three_color);
}

void DumpBc345(std::uint64_t seed, std::uint32_t blocks)
{
    Random random{seed};
    Hash hash;
    std::uint64_t error = 0;
    for (std::uint32_t i = 0; i < blocks; ++i)
    {
        const rgbcx::bc1_approx_mode mode = kModes[(i / 100) % 4];
        if (i % 100 == 0)
            rgbcx::init(mode);

        std::uint8_t pixels[64];
        MakePixels(random, pixels);
        const std::uint32_t options = random.Next();
        const std::uint32_t level = options % 13;
        const std::uint32_t radius = (options >> 8) % 6;
        const std::uint32_t modes = 1 + (options >> 12) % 3;
        std::uint8_t forced[16];
        for (int k = 0; k < 16; ++k)
            forced[k] = static_cast<std::uint8_t>(random.Next() % 8);

        std::uint8_t block[16];
        std::uint8_t unpacked[64];

        std::memset(block, 0xEE, sizeof block);
        rgbcx::encode_bc3(level, block, pixels);
        hash.Add(block, sizeof block);
        std::uint8_t flag = rgbcx::unpack_bc3(block, unpacked, mode) ? 1 : 0;
        hash.Add(&flag, 1);
        hash.Add(unpacked, sizeof unpacked);

        std::memset(block, 0xEE, sizeof block);
        // (Without a need for the block's error the encoder takes one first guess only.)
        std::uint32_t flags = options >> 16;
        if (!(flags & (rgbcx::cEncodeBC1UseLikelyTotalOrderings | rgbcx::cEncodeBC1UseFullMSEEval)))
            flags &= ~static_cast<std::uint32_t>(rgbcx::cEncodeBC1TryAllInitialEndponts);
        rgbcx::encode_bc3(block, pixels, flags, 1 + (options >> 4) % 12);
        hash.Add(block, sizeof block);

        std::memset(block, 0xEE, sizeof block);
        rgbcx::encode_bc3_hq(level, block, pixels, radius, modes);
        hash.Add(block, sizeof block);

        std::memset(block, 0xEE, sizeof block);
        rgbcx::encode_bc4(block, pixels + i % 4, 4);
        error += rgbcx::encode_bc4_hq(block + 8, pixels + i % 4, 4, radius, modes, (options & 0x80) ? forced : nullptr);
        hash.Add(block, sizeof block);
        rgbcx::unpack_bc4(block, unpacked, 1);
        rgbcx::unpack_bc4(block + 8, unpacked + 16, 1);
        hash.Add(unpacked, 32);

        std::memset(block, 0xEE, sizeof block);
        rgbcx::encode_bc5(block, pixels, 0, 1, 4);
        hash.Add(block, sizeof block);
        rgbcx::encode_bc5(block, pixels, 2, 3, 4);
        hash.Add(block, sizeof block);
        rgbcx::encode_bc5_hq(block, pixels, 1, 2, 4, radius, modes);
        hash.Add(block, sizeof block);
        std::memset(unpacked, 0x77, sizeof unpacked);
        rgbcx::unpack_bc5(block, unpacked, 1, 2, 4);
        hash.Add(unpacked, sizeof unpacked);

        if ((i + 1) % 20000 == 0 || i + 1 == blocks)
            std::printf("bc345 %u %016llx\n", i + 1, static_cast<unsigned long long>(hash.value));
    }
    std::printf("bc345 error of the searched BC4 blocks: %llu\n", static_cast<unsigned long long>(error));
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
    else if (std::strcmp(argv[1], "unpack") == 0)
        DumpUnpack(seed, blocks);
    else if (std::strcmp(argv[1], "bc1") == 0)
        DumpBc1(seed, blocks);
    else if (std::strcmp(argv[1], "bc345") == 0)
        DumpBc345(seed, blocks);
    else
        return 2;
    return 0;
}
