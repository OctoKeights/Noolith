#pragma once

// X-Ray sound environments (reverb): the EAX presets in senvironment.xr and, where a level has
// one, the level.snd_env geometry that says which preset applies where. Based on OpenXRay
// xrSound/SoundRender_Environment.cpp and SoundRender_Scene.cpp (MIT, OpenXRay contributors).
//
// X-Ray picks the environment under the listener: a ray straight down hits the snd_env geometry,
// and the triangle's front or back face (seen from above or below) names the preset.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
// One EAX 2.0 listener preset, in X-Ray's units (levels in millibels, times in seconds).
struct SoundEnvironment
{
    std::string name;
    float room = -10000;            // -10000..0 mB
    float roomHF = -100;            // -10000..0 mB
    float roomRolloffFactor = 0;
    float decayTime = 1.49f;        // s
    float decayHFRatio = 0.83f;
    float reflections = -2602;      // -10000..1000 mB
    float reflectionsDelay = 0.007f; // s
    float reverb = 200;             // -10000..2000 mB
    float reverbDelay = 0.011f;     // s
    float environmentSize = 7.5f;   // m
    float environmentDiffusion = 1.0f;
    float airAbsorptionHF = -5.0f;  // mB per m
};

// The same preset as OpenAL EFX reverb parameters (linear gains), which Unreal's UReverbEffect
// uses too. Conversion as in the EFX "EAX reverb" mapping (Creative EFX guide).
struct ReverbSettings
{
    float density = 1.0f;          // 0..1
    float diffusion = 1.0f;        // 0..1
    float gain = 0.32f;            // 0..1
    float gainHF = 0.89f;          // 0..1
    float decayTime = 1.49f;       // 0.1..20 s
    float decayHFRatio = 0.83f;    // 0.1..2
    float reflectionsGain = 0.05f; // 0..3.16
    float reflectionsDelay = 0.007f;
    float lateGain = 1.26f;        // 0..10
    float lateDelay = 0.011f;
    float airAbsorptionGainHF = 0.994f; // 0.892..1
    float roomRolloffFactor = 0.0f;
    bool silent = true;            // the "identity" preset: no reverb at all
};

NOOLITH_DATA_API ReverbSettings ToReverb(const SoundEnvironment& env);

class SoundEnvironmentLibrary
{
public:
    // Parses senvironment.xr (one chunk per preset, ids 0, 1, 2, ...).
    NOOLITH_DATA_API void Load(const Bytes& data);

    const std::vector<SoundEnvironment>& Environments() const { return m_envs; }
    NOOLITH_DATA_API int IndexOf(const std::string& name) const; // case-insensitive, -1 if missing

private:
    std::vector<SoundEnvironment> m_envs;
};

// level.snd_env: triangles (Unreal space, cm) tagged with the presets on each side.
class SoundEnvironmentGeometry
{
public:
    // Parses level.snd_env and resolves its preset names against the library. Throws on bad data.
    NOOLITH_DATA_API void Load(const Bytes& data, const SoundEnvironmentLibrary& library);

    bool Empty() const { return m_tris.empty(); }
    std::size_t TriangleCount() const { return m_tris.size(); }

    // Preset index (into the library) for a listener at p (Unreal space, cm): X-Ray's ray straight
    // down, up to 10 m. -1 if nothing is below.
    NOOLITH_DATA_API int Query(const float p[3]) const;

private:
    struct Tri
    {
        float v[3][3];
        float minX, minY, maxX, maxY;
        std::uint16_t front, back;
    };
    std::vector<Tri> m_tris;
    // Coarse 2D grid over the triangles (cell = kCell cm).
    static constexpr float kCell = 1000.0f;
    float m_minX = 0, m_minY = 0;
    int m_sizeX = 0, m_sizeY = 0;
    std::vector<std::vector<std::uint32_t>> m_grid;
};
} // namespace noolith
