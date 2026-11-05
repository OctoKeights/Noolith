#pragma once

// X-Ray particle effects (particles.xr) and a simulation of them.
//
// particles.xr holds effects ("PE": a sprite texture and shader plus a list of Particle System API
// actions: sources, gravity, damping, colour and size targets, vortices, ...) and groups ("PG":
// effects started and stopped on a timeline). The actions are ported from OpenXRay's xrParticles
// (particle_actions_collection.cpp, particle_core.cpp, itself based on David McAllister's Particle
// System API) and Layers/xrRender/ParticleEffect*.cpp / ParticleGroup.cpp, so effects move as they
// do in the game: fixed 33 ms steps, X-Ray space (metres, y up), sources moved with the emitter.
//
// Not ported: Avoid and Bounce (particles pass through things), collision with the level, and
// child effects spawned per particle.

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <array>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
struct PVec
{
    float x = 0, y = 0, z = 0;
};

struct PDomain
{
    std::uint32_t type = 0; // PDPoint, PDLine, ... (psystem.h)
    PVec p1, p2, u, v;
    float radius1 = 0, radius2 = 0, radius1Sqr = 0, radius2Sqr = 0;
};

struct PAction
{
    std::uint32_t type = 0;
    std::uint32_t flags = 0;
    PDomain domain[5];  // local (as stored); Source uses position, velocity, rot, size, colour
    PVec vec[3];        // local vectors (centre, axis, direction, colour, size, scale...)
    float f[8] = {};    // scalars, meaning per type
    std::uint32_t u = 0;
};

struct ParticleEffectDef
{
    enum : std::uint32_t
    {
        Sprite = 1u << 0,
        Framed = 1u << 10,
        Animated = 1u << 11,
        RandomFrame = 1u << 12,
        RandomPlayback = 1u << 13,
        TimeLimit = 1u << 14,
        AlignToPath = 1u << 15,
        Collision = 1u << 16,
        VelocityScale = 1u << 18,
        WorldAlign = 1u << 20,
        FaceAlign = 1u << 21,
    };
    std::string name;       // "zones\\zone_thermal_idle"
    std::uint32_t flags = 0;
    std::uint32_t maxParticles = 0;
    std::string shader;     // "particles\\add", "particles\\blend", ...
    std::string texture;    // "pfx\\pfx_smoke_01"
    float frameSize[2] = {1, 1}; // UV size of one frame
    int frameDimX = 1, frameCount = 1;
    float frameSpeed = 0;
    float timeLimit = 0;
    float velocityScale[3] = {};
    std::vector<PAction> actions;
};

struct ParticleGroupDef
{
    struct Item
    {
        std::string effect;
        float time0 = 0, time1 = 0;
        std::uint32_t flags = 0; // 1 deferred stop, 4 enabled
    };
    std::string name;
    float timeLimit = 0;
    std::vector<Item> items;
};

class ParticleLibrary
{
public:
    // Parses particles.xr. Effects whose action lists don't decode are skipped.
    NOOLITH_DATA_API void Load(const Bytes& data);

    NOOLITH_DATA_API const ParticleEffectDef* FindEffect(const std::string& name) const; // case-insensitive, \ or /
    NOOLITH_DATA_API const ParticleGroupDef* FindGroup(const std::string& name) const;
    std::size_t EffectCount() const { return m_effects.size(); }
    std::size_t GroupCount() const { return m_groups.size(); }

private:
    std::vector<ParticleEffectDef> m_effects;
    std::vector<ParticleGroupDef> m_groups;
};

struct Particle
{
    PVec pos, posB, vel, size;
    float rot = 0;
    float color[4] = {1, 1, 1, 1}; // r, g, b, a (0..1)
    float age = 0;
    float frame = 0;               // current frame (fractional)
    bool ccw = false;
};

// One running effect.
class ParticleEmitter
{
public:
    NOOLITH_DATA_API ParticleEmitter(const ParticleEffectDef& def, std::uint32_t seed);

    const ParticleEffectDef& Def() const { return *m_def; }
    // Emitter transform: X-Ray row-major 4x4 (rows i, j, k, c; metres) and velocity (m/s).
    NOOLITH_DATA_API void SetTransform(const float m[16], const PVec& velocity = {});
    NOOLITH_DATA_API void Play();
    NOOLITH_DATA_API void Stop(bool deferred);
    bool Playing() const { return m_playing; }
    // Advances by dt seconds (in fixed 33 ms steps, at most three per call, like the game).
    NOOLITH_DATA_API void Update(float dt);
    const std::vector<Particle>& Particles() const { return m_particles; }

    // UV rectangle of a particle's frame (lt.x, lt.y, rb.x, rb.y).
    NOOLITH_DATA_API void FrameUV(const Particle& p, float out[4]) const;

private:
    void Step(float dt);
    void Add(const Particle& p);
    float Rand();   // 0..1
    float NRand(float sigma);
    void Generate(const PDomain& d, PVec& out);
    bool Within(const PDomain& d, const PVec& p);

    const ParticleEffectDef* m_def;
    std::vector<PAction> m_actions; // transformed copies of the definition's actions
    std::vector<Particle> m_particles;
    std::int32_t m_rand;
    float m_mem = 0;
    float m_limit = 0;
    float m_turbulenceAge = 0;
    bool m_playing = false;
    bool m_silent = false;
};

// An effect or a group of effects by name, as CParticlesObject plays them.
class ParticlePlayer
{
public:
    // Returns false if the library has no effect or group of that name.
    ParticlePlayer() = default;
    ParticlePlayer(const ParticlePlayer&) = delete;
    ParticlePlayer& operator=(const ParticlePlayer&) = delete;

    NOOLITH_DATA_API bool Start(const ParticleLibrary& library, const std::string& name, bool loop, std::uint32_t seed);
    NOOLITH_DATA_API void SetTransform(const float m[16]);
    NOOLITH_DATA_API void Update(float dt);
    NOOLITH_DATA_API void Stop(bool deferred);
    NOOLITH_DATA_API bool Alive() const;

    const std::vector<std::unique_ptr<ParticleEmitter>>& Emitters() const { return m_emitters; }

private:
    const ParticleGroupDef* m_group = nullptr;
    std::vector<std::unique_ptr<ParticleEmitter>> m_emitters; // one per group item (or the single effect)
    std::vector<bool> m_started;
    float m_time = 0;
    float m_matrix[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    bool m_loop = false;
    bool m_stopping = false;
};
} // namespace noolith
