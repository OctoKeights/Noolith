#pragma once

// Game sounds: X-Ray's .ogg files (Ogg Vorbis) decoded to 16-bit PCM, plus the 3D parameters X-Ray
// keeps in the file's first Vorbis comment (xrSound/SoundRender_Source.cpp): distance range,
// base volume and game type.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
struct SoundParams
{
    bool fromFile = false;   // false: the file has no X-Ray comment, defaults below
    float minDist = 1.0f;    // metres: full volume within this distance
    float maxDist = 300.0f;  // metres: silent beyond this distance
    float baseVolume = 1.0f;
    std::uint32_t gameType = 0;
    float maxAIDist = 300.0f;
};

struct DecodedSound
{
    int channels = 0;
    int sampleRate = 0;
    std::vector<std::int16_t> samples; // interleaved
    SoundParams params;

    double Seconds() const { return channels && sampleRate ? double(samples.size()) / channels / sampleRate : 0.0; }
};

// Reads the X-Ray parameters from an .ogg file's comment header.
NOOLITH_DATA_API SoundParams ReadOggParams(const Bytes& ogg);

// Decodes a whole .ogg file. Returns false and fills error on failure.
NOOLITH_DATA_API bool DecodeOgg(const Bytes& ogg, DecodedSound& out, std::string* error = nullptr);
} // namespace noolith
