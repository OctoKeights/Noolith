// Port of OpenXRay xrCore/Crypto/trivial_encryptor.cpp and xrCore/Math/Random32.hpp.

#include "NoolithData/Compression.h"

#include <array>
#include <utility>

namespace noolith
{
namespace
{
struct Random32
{
    std::uint32_t seed;
    std::uint32_t Next(std::uint32_t range)
    {
        seed = 0x08088405u * seed + 1u;
        return static_cast<std::uint32_t>((static_cast<std::uint64_t>(seed) * range) >> 32);
    }
};

struct KeyParams
{
    std::uint32_t tableIterations;
    std::uint32_t tableSeed;
    std::uint32_t encryptSeed;
};

constexpr KeyParams kWorldwide{1024, 6011979, 24031979};
constexpr KeyParams kRussian{2048, 20091958, 20031955};

std::array<std::uint8_t, 256> MakeReverseAlphabet(const KeyParams& key)
{
    std::array<std::uint8_t, 256> alphabet{};
    for (int i = 0; i < 256; ++i)
        alphabet[i] = static_cast<std::uint8_t>(i);

    Random32 rng{key.tableSeed};
    for (std::uint32_t n = 0; n < key.tableIterations; ++n)
    {
        std::uint32_t j = rng.Next(256);
        std::uint32_t k = rng.Next(256);
        while (j == k)
            k = rng.Next(256);
        std::swap(alphabet[j], alphabet[k]);
    }

    std::array<std::uint8_t, 256> back{};
    for (int i = 0; i < 256; ++i)
        back[alphabet[i]] = static_cast<std::uint8_t>(i);
    return back;
}
} // namespace

void TrivialDecrypt(std::uint8_t* data, std::size_t size, XrKey key)
{
    const KeyParams& params = key == XrKey::Russian ? kRussian : kWorldwide;
    static const auto backWorldwide = MakeReverseAlphabet(kWorldwide);
    static const auto backRussian = MakeReverseAlphabet(kRussian);
    const auto& back = key == XrKey::Russian ? backRussian : backWorldwide;

    Random32 rng{params.encryptSeed};
    for (std::size_t i = 0; i < size; ++i)
        data[i] = back[data[i] ^ static_cast<std::uint8_t>(rng.Next(256) & 0xFF)];
}
} // namespace noolith
