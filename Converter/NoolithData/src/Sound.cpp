#include "NoolithData/Sound.h"

#include <cmath>
#include <cstring>

// stb_vorbis (Sean Barrett, MIT or public domain): memory decoding only.
#define STB_VORBIS_NO_STDIO
#define STB_VORBIS_NO_PUSHDATA_API
// stb_vorbis makes its tables with <math.h>'s M_PI, a double, and where there is none (Microsoft's
// compiler, which builds the game) with a float of its own; the samples of the two differ in their
// last bits. Its own everywhere, so a sound decodes the same whatever built this. The Rust port
// (Rust/noolith-data/src/sound.rs) decodes with the same one.
#undef M_PI
#define M_PI 3.14159265358979323846264f
#if defined(_MSC_VER)
#pragma warning(push)
#pragma warning(disable : 4018 4100 4127 4146 4189 4244 4245 4267 4305 4310 4334 4389 4456 4457 4458 4459 4701 4702 4703 4706 4996 6011 6262 6385 6386)
#elif defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wunused-value"
#pragma GCC diagnostic ignored "-Wunused-parameter"
#pragma GCC diagnostic ignored "-Wsign-compare"
#pragma GCC diagnostic ignored "-Wshadow"
#endif
#include "../third_party/stb/stb_vorbis.c"
#if defined(_MSC_VER)
#pragma warning(pop)
#elif defined(__GNUC__)
#pragma GCC diagnostic pop
#endif
#undef M_PI

namespace noolith
{
namespace
{
std::uint32_t U32(const std::uint8_t* p)
{
    std::uint32_t v;
    std::memcpy(&v, p, 4);
    return v;
}

float F32(const std::uint8_t* p)
{
    float v;
    std::memcpy(&v, p, 4);
    return v;
}

// The second packet of the first logical stream: the Vorbis comment header.
bool ReadCommentPacket(const Bytes& ogg, std::vector<std::uint8_t>& packet)
{
    std::size_t pos = 0;
    int packetIndex = 0;
    std::vector<std::uint8_t> current;
    while (pos + 27 <= ogg.size() && std::memcmp(&ogg[pos], "OggS", 4) == 0)
    {
        const std::uint8_t segments = ogg[pos + 26];
        if (pos + 27 + segments > ogg.size())
            return false;
        const std::uint8_t* lacing = &ogg[pos + 27];
        std::size_t data = pos + 27 + segments;
        for (std::uint8_t s = 0; s < segments; ++s)
        {
            if (data + lacing[s] > ogg.size())
                return false;
            current.insert(current.end(), ogg.begin() + static_cast<std::ptrdiff_t>(data), ogg.begin() + static_cast<std::ptrdiff_t>(data + lacing[s]));
            data += lacing[s];
            if (lacing[s] < 255) // end of packet
            {
                if (packetIndex == 1)
                {
                    packet = std::move(current);
                    return true;
                }
                ++packetIndex;
                current.clear();
            }
        }
        pos = data;
    }
    return false;
}
} // namespace

SoundParams ReadOggParams(const Bytes& ogg)
{
    SoundParams params;
    std::vector<std::uint8_t> p;
    if (!ReadCommentPacket(ogg, p) || p.size() < 7 + 4 || p[0] != 3 || std::memcmp(&p[1], "vorbis", 6) != 0)
        return params;
    std::size_t at = 7;
    const std::uint32_t vendor = U32(&p[at]);
    at += 4 + vendor;
    if (at + 8 > p.size() || U32(&p[at]) == 0)
        return params;
    at += 4;
    const std::uint32_t length = U32(&p[at]);
    at += 4;
    if (at + length > p.size() || length < 4)
        return params;
    const std::uint8_t* c = &p[at];
    const std::uint32_t version = U32(c);
    if (version == 1 && length >= 16)
    {
        params.minDist = F32(c + 4);
        params.maxDist = F32(c + 8);
        params.gameType = U32(c + 12);
        params.maxAIDist = params.maxDist;
        params.fromFile = true;
    }
    else if (version == 2 && length >= 20)
    {
        params.minDist = F32(c + 4);
        params.maxDist = F32(c + 8);
        params.baseVolume = F32(c + 12);
        params.gameType = U32(c + 16);
        params.maxAIDist = params.maxDist;
        params.fromFile = true;
    }
    else if (version >= 3 && length >= 24)
    {
        params.minDist = F32(c + 4);
        params.maxDist = F32(c + 8);
        params.baseVolume = F32(c + 12);
        params.gameType = U32(c + 16);
        params.maxAIDist = F32(c + 20);
        params.fromFile = true;
    }
    if (!(params.minDist > 0.0f) || !(params.maxDist > params.minDist))
    {
        params.minDist = 1.0f;
        params.maxDist = 300.0f;
    }
    if (!(params.baseVolume > 0.0f))
        params.baseVolume = 1.0f;
    return params;
}

bool DecodeOgg(const Bytes& ogg, DecodedSound& out, std::string* error)
{
    out = DecodedSound();
    if (ogg.empty() || ogg.size() > 0x7FFFFFFF)
    {
        if (error)
            *error = "empty or too large";
        return false;
    }
    int err = 0;
    stb_vorbis* v = stb_vorbis_open_memory(ogg.data(), static_cast<int>(ogg.size()), &err, nullptr);
    if (!v)
    {
        if (error)
            *error = "not a valid Ogg Vorbis file (" + std::to_string(err) + ")";
        return false;
    }
    const stb_vorbis_info info = stb_vorbis_get_info(v);
    out.channels = info.channels;
    out.sampleRate = static_cast<int>(info.sample_rate);
    const unsigned int length = stb_vorbis_stream_length_in_samples(v);
    out.samples.reserve(static_cast<std::size_t>(length) * static_cast<std::size_t>(info.channels));
    std::vector<short> buffer(4096 * static_cast<std::size_t>(info.channels));
    for (;;)
    {
        const int frames = stb_vorbis_get_samples_short_interleaved(v, info.channels, buffer.data(), static_cast<int>(buffer.size()));
        if (frames <= 0)
            break;
        out.samples.insert(out.samples.end(), buffer.begin(), buffer.begin() + static_cast<std::ptrdiff_t>(frames) * info.channels);
    }
    stb_vorbis_close(v);
    out.params = ReadOggParams(ogg);
    if (out.samples.empty() || out.channels <= 0)
    {
        if (error)
            *error = "no audio";
        return false;
    }
    return true;
}
} // namespace noolith
