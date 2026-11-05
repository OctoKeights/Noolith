#pragma once

// X-Ray particle effects (particles.xr) and an exact simulation of them.
//
// particles.xr holds effects ("PE": a sprite texture and shader plus a list of Particle System API
// actions: sources, gravity, damping, colour and size targets, vortices, ...) and groups ("PG":
// effects started and stopped on a timeline, with child effects started per particle). This is a
// line-by-line port of OpenXRay's xrParticles (particle_actions_collection.cpp, particle_core.cpp,
// particle_manager.cpp, particle_effect.cpp, noise.cpp; based on David McAllister's Particle System
// API) and Layers/xrRender/ParticleEffect.cpp, ParticleEffectDef.cpp and ParticleGroup.cpp, including
// the game's quirks: 33 ms steps counted in whole milliseconds (at most three per frame), colours
// kept as 8-bit ARGB (rounded down every step), animation frames kept in 1/255ths, Perlin noise from
// the same seeded table, swap-with-last removal (which child effects depend on), collision with the
// level (through a ray-pick callback), Avoid and Bounce.
//
// The one deliberate difference is the random numbers: X-Ray draws them all from one engine-wide
// sequence (::Random), so the exact numbers depend on everything else the game did that frame. Here
// each particle gets its own sequence, keyed by effect, step, action and particle, from the same
// generator (MSVC's rand, 15 bits): the same distributions, and the same numbers on the graphics card
// (Shaders/NoolithParticles.usf), which runs this simulation in parallel.
//
// Everything is in X-Ray space (metres, y up, left-handed).

#include "NoolithData/Export.h"
#include "NoolithData/Chunks.h"

#include <array>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
struct PVec
{
    float x = 0, y = 0, z = 0;
};

// psystem.h
enum PDomainType : std::uint32_t
{
    PDPoint = 0, PDLine, PDTriangle, PDPlane, PDBox, PDSphere, PDCylinder, PDCone, PDBlob, PDDisc, PDRectangle,
};
enum PActionType : std::uint32_t
{
    PAAvoid = 0, PABounce, PACallActionList, PACopyVertexB, PADamping, PAExplosion, PAFollow, PAGravitate, PAGravity,
    PAJet, PAKillOld, PAMatchVelocity, PAMove, PAOrbitLine, PAOrbitPoint, PARandomAccel, PARandomDisplace,
    PARandomVelocity, PARestore, PASink, PASinkVelocity, PASource, PASpeedLimit, PATargetColor, PATargetSize,
    PATargetRotate, PATargetRotateD, PATargetVelocity, PATargetVelocityD, PAVortex, PATurbulence, PAScatter,
};

struct PDomain
{
    std::uint32_t type = 0; // PDomainType
    PVec p1, p2, u, v;
    float radius1 = 0, radius2 = 0, radius1Sqr = 0, radius2Sqr = 0;
};

// One action as stored (in the effect's local space). Field use per type is listed in
// Particles.cpp (ReadActions) and mirrored by the graphics card version.
struct PAction
{
    enum : std::uint32_t
    {
        AllowRotate = 1u << 1,     // ParticleAction::ALLOW_ROTATE: follows the emitter's rotation too
        SingleSize = 1u << 29,     // PASource::flSingleSize
        Silent = 1u << 30,         // PASource::flSilent (runtime)
        VertexBTracks = 1u << 31,  // PASource::flVertexB_tracks
    };
    std::uint32_t type = 0;
    std::uint32_t flags = 0;
    PDomain domain[5];  // Source: position, velocity, rot, size, colour; others use [0]
    PVec vec[3];
    float f[8] = {};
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
        CollisionDel = 1u << 17,
        VelocityScale = 1u << 18,
        CollisionDyn = 1u << 19,
        WorldAlign = 1u << 20,
        FaceAlign = 1u << 21,
        Culling = 1u << 22,
        CullCCW = 1u << 23,
    };
    std::string name;       // "zones\\zone_thermal_idle"
    std::uint32_t flags = 0;
    std::uint32_t maxParticles = 0;
    std::string shader;     // "particles\\add", "particles\\blend", ...
    std::string texture;    // "pfx\\pfx_smoke_01"
    float frameSize[2] = {32.f / 256.f, 64.f / 128.f}; // SFrame: UV size of one frame
    int frameDimX = 8, frameCount = 16;
    float frameSpeed = 24.f;
    float timeLimit = 0;
    float collideOneMinusFriction = 1, collideResilience = 0, collideSqrCutoff = 0;
    float velocityScale[3] = {};
    float apDefaultRotation[3] = {}; // align to path: rotation when not moving (radians, x y z)
    std::vector<PAction> actions;
};

struct ParticleGroupDef
{
    struct Item
    {
        enum : std::uint32_t
        {
            DeferredStop = 1u << 0,
            OnPlayChild = 1u << 1,
            Enabled = 1u << 2,
            OnPlayChildRewind = 1u << 4,
            OnBirthChild = 1u << 5,
            OnDeadChild = 1u << 6,
        };
        std::string effect;
        std::string onPlayChild, onBirthChild, onDeadChild;
        float time0 = 0, time1 = 0;
        std::uint32_t flags = 0;
    };
    std::string name;
    std::uint32_t flags = 0;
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
    const ParticleEffectDef& EffectAt(std::size_t i) const { return m_effects[i]; }
    const ParticleGroupDef& GroupAt(std::size_t i) const { return m_groups[i]; }
    // Index of a definition in EffectAt order (for the graphics card's tables).
    std::size_t IndexOf(const ParticleEffectDef& def) const { return static_cast<std::size_t>(&def - m_effects.data()); }

private:
    std::vector<ParticleEffectDef> m_effects;
    std::vector<ParticleGroupDef> m_groups;
};

// ---- Random numbers ----------------------------------------------------------------------------

NOOLITH_DATA_API std::uint32_t ParticleHash(std::uint32_t x);

// A sequence of X-Ray random numbers (CRandom: MSVC's rand, 15 bits) for one particle in one action
// of one step. Identical in Shaders/NoolithParticles.usf.
struct ParticleRandom
{
    std::uint32_t hold;
    ParticleRandom(std::uint32_t seed, std::uint32_t step, std::uint32_t action, std::uint32_t index)
        : hold(ParticleHash(seed ^ ParticleHash(step ^ ParticleHash(action ^ ParticleHash(index)))))
    {
    }
#ifdef NOOLITH_PARTICLES_TEST_RANDOM // tests against the original code: one engine-wide sequence
    int I();
#else
    int I()
    {
        hold = hold * 214013u + 2531011u;
        return static_cast<int>((hold >> 16) & 0x7fffu);
    }
#endif
    int I(int max) { return I() % max; }
    float F() { return float(I()) / 32767.0f; } // drand48() = ::Random.randF()
};
// Seed of a child effect started by particle `index` of an effect (kind: 0 on birth, 1 on play, 2 on death).
NOOLITH_DATA_API std::uint32_t ParticleChildSeed(std::uint32_t parentSeed, std::uint32_t step, std::uint32_t kind, std::uint32_t index);
// Seed of a group item's effect.
NOOLITH_DATA_API std::uint32_t ParticleItemSeed(std::uint32_t seed, std::uint32_t item);

// X-Ray's turbulence noise (noise.cpp: Perlin's noise3 with the table made by srand(1) + rand()).
NOOLITH_DATA_API float ParticleNoise3(const PVec& v);
NOOLITH_DATA_API float ParticleFractalSum3(const PVec& v, float freq, int octaves);
// The noise tables (514 permutation entries, 514 x 3 gradients), for the graphics card.
NOOLITH_DATA_API const int* ParticleNoisePermutation();
NOOLITH_DATA_API const float* ParticleNoiseGradients();

// ---- Simulation --------------------------------------------------------------------------------

struct Particle
{
    enum : std::uint16_t
    {
        AnimateCCW = 1 << 0,
    };
    float rot = 0;
    PVec pos, posB, vel, size;
    std::uint32_t color = 0; // ARGB, 8 bits each
    float age = 0;
    std::uint16_t frame = 0; // frame * 255
    std::uint16_t flags = 0;

    // Fcolor::set(u32)
    float R() const { return (1.f / 255.f) * float((color >> 16) & 0xFF); }
    float G() const { return (1.f / 255.f) * float((color >> 8) & 0xFF); }
    float B() const { return (1.f / 255.f) * float(color & 0xFF); }
    float A() const { return (1.f / 255.f) * float(color >> 24); }
};

// color_argb_f: each channel floor(x * 255), clamped to 0..255
NOOLITH_DATA_API std::uint32_t ParticleColor(float a, float r, float g, float b);

// The level's static geometry, for effects that collide (CObjectSpace::RayPick, static only): the
// nearest front-facing triangle along dir (normalised) within range of start; on a hit, the distance
// and the triangle's normal (mknormal of its corners).
using ParticleRayPick = std::function<bool(const PVec& start, const PVec& dir, float range, float& hitRange, PVec& normal)>;

// The sprite of one particle as CParticleEffect::ParticleRenderStream draws it: corners pos +/- the
// two half axes (see ParticleSpriteAxes). mode: 0 facing the camera (T = camera up, R = camera right),
// 1 along its path (T = dir; R = normalize(T x camera direction)), 2 fixed axes T and R.
struct ParticleSprite
{
    int mode = 0;
    PVec pos, dir, T, R;
    float rx = 0, ry = 0, sina = 0, cosa = 1;
    float uv[4] = {0, 0, 1, 1}; // lt.x, lt.y, rb.x, rb.y
};

// One running effect: CParticleEffect with its ParticleEffect and action list.
class ParticleEffect
{
public:
    NOOLITH_DATA_API ParticleEffect(const ParticleEffectDef& def, std::uint32_t seed);
    ParticleEffect(const ParticleEffect&) = delete;
    ParticleEffect& operator=(const ParticleEffect&) = delete;

    const ParticleEffectDef& Def() const { return *m_def; }
    std::uint32_t Seed() const { return m_seed; }

    NOOLITH_DATA_API void Play();
    NOOLITH_DATA_API void Stop(bool deferred);
    bool IsPlaying() const { return m_playing; }
    // CParticleEffect::UpdateParent (bXFORM = FALSE): X-Ray row-major 4x4 (rows i, j, k, c) and velocity.
    NOOLITH_DATA_API void UpdateParent(const float m[16], const PVec& velocity);
    // CParticleEffect::OnFrame: frame time in milliseconds.
    NOOLITH_DATA_API void OnFrame(std::uint32_t ms);

    const std::vector<Particle>& Particles() const { return m_particles; }
    NOOLITH_DATA_API ParticleSprite Sprite(const Particle& p) const;
    // SFrame::CalculateTC for a particle's frame (lt.x, lt.y, rb.x, rb.y).
    NOOLITH_DATA_API void FrameUV(const Particle& p, float out[4]) const;

    // Set by a group: called as particles are born and removed (with their index).
    std::function<void(Particle&, std::uint32_t)> onBirth, onDead;
    ParticleRayPick rayPick;

    // Steps run so far (keys the random numbers).
    std::uint32_t StepCount() const { return m_step; }

private:
    void Update(float dt);
    void Execute(std::uint32_t index, PAction& a, float dt, float& tmMax);
    void Add(const PVec& pos, const PVec& posB, const PVec& size, const PVec& rot, const PVec& vel, std::uint32_t color,
        float age, ParticleRandom& random);
    void Remove(std::uint32_t i);
    void Animate(float dt);
    void Collide(float dt);

    const ParticleEffectDef* m_def;
    std::vector<PAction> m_actions; // transformed (world) copies; per-action state in f[] as in the game
    std::vector<Particle> m_particles;
    std::uint32_t m_seed;
    std::uint32_t m_step = 0;
    std::uint32_t m_memDT = 0;
    float m_elapsedLimit = 0;
    bool m_playing = false;
    bool m_deferredStop = false;
};

// A group: CParticleGroup with its items and their child effects.
class ParticleGroup
{
public:
    struct ItemState
    {
        std::unique_ptr<ParticleEffect> effect;
        std::vector<std::unique_ptr<ParticleEffect>> related; // on-play children, one per particle (same order)
        std::vector<std::unique_ptr<ParticleEffect>> free;    // on-birth / on-death children, and stopped related ones
    };

    NOOLITH_DATA_API ParticleGroup(const ParticleLibrary& library, const ParticleGroupDef& def, std::uint32_t seed);
    ParticleGroup(const ParticleGroup&) = delete;
    ParticleGroup& operator=(const ParticleGroup&) = delete;
    const ParticleGroupDef& Def() const { return *m_def; }

    NOOLITH_DATA_API void Play();
    NOOLITH_DATA_API void Stop(bool deferred);
    bool IsPlaying() const { return m_playing; }
    NOOLITH_DATA_API void UpdateParent(const float m[16], const PVec& velocity);
    NOOLITH_DATA_API void OnFrame(std::uint32_t ms);
    NOOLITH_DATA_API void SetRayPick(const ParticleRayPick& pick);

    const std::vector<ItemState>& Items() const { return m_items; }

private:
    void ItemStop(std::size_t i, bool deferred);
    void ItemOnFrame(std::size_t i, std::uint32_t ms, bool& playing);
    std::unique_ptr<ParticleEffect> MakeChild(const ParticleEffect& parent, const std::string& name, const Particle& m,
        std::uint32_t kind, std::uint32_t index);

    const ParticleLibrary* m_library;
    const ParticleGroupDef* m_def;
    std::vector<ItemState> m_items;
    ParticleRayPick m_rayPick;
    float m_time = 0;
    bool m_playing = false;
    bool m_deferredStop = false;
};

// An effect or a group by name, as CParticlesObject plays them.
class ParticlePlayer
{
public:
    ParticlePlayer() = default;
    ParticlePlayer(const ParticlePlayer&) = delete;
    ParticlePlayer& operator=(const ParticlePlayer&) = delete;

    // Returns false if the library has no effect or group of that name.
    NOOLITH_DATA_API bool Create(const ParticleLibrary& library, const std::string& name, std::uint32_t seed);
    NOOLITH_DATA_API void UpdateParent(const float m[16], const PVec& velocity);
    // CParticlesObject::Play: starts and runs the first 33 ms at once.
    NOOLITH_DATA_API void Play();
    NOOLITH_DATA_API void Stop(bool deferred);
    NOOLITH_DATA_API void OnFrame(std::uint32_t ms);
    NOOLITH_DATA_API bool IsPlaying() const;
    NOOLITH_DATA_API void SetRayPick(const ParticleRayPick& pick);

    const ParticleEffect* Effect() const { return m_effect.get(); }
    const ParticleGroup* Group() const { return m_group.get(); }
    // Every effect (items and their children), with the group item it belongs to (0 for an effect).
    NOOLITH_DATA_API void ForEachEffect(const std::function<void(const ParticleEffect&, std::size_t item)>& fn) const;

private:
    std::unique_ptr<ParticleEffect> m_effect;
    std::unique_ptr<ParticleGroup> m_group;
};
} // namespace noolith
