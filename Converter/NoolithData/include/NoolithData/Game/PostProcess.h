#pragma once

// Post-process effectors (OpenXRay xrCore/Animation/Envelope + interp.cpp, xrCore/PostProcess,
// xrGame/PostprocessAnimator, CCameraManager::UpdatePPEffectors): the .ppe files the games play
// over the picture (emissions, psi fields, night vision, a hit's flash, fades), their curves, and
// the sum of the ones playing as the values a renderer applies. Plain C++, no Unreal.

#include "NoolithData/Export.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace noolith::game
{
/** CEnvelope: a LightWave envelope, a value over time through keys. */
class Envelope
{
public:
    enum Shape : std::uint8_t { Tcb = 0, Hermite = 1, Bezier = 2, Line = 3, Step = 4, Bezier2 = 5 };
    enum Behavior { Reset = 0, Constant = 1, Repeat = 2, Oscillate = 3, Offset = 4, Linear = 5 };
    struct Key
    {
        float value = 0.0f, time = 0.0f;
        std::uint8_t shape = Tcb;
        float tension = 0.0f, continuity = 0.0f, bias = 0.0f;
        float param[4] = {0.0f, 0.0f, 0.0f, 0.0f};
    };
    std::vector<Key> keys;
    int behavior[2] = {Constant, Constant};

    /** CEnvelope::Load_2 from data at pos (moved past it). False if the data ends early. */
    NOOLITH_DATA_API bool Load(const std::uint8_t* data, std::size_t size, std::size_t& pos);
    /** evalEnvelope. */
    NOOLITH_DATA_API float Evaluate(float time) const;
    /** The last key's time less the first's. */
    NOOLITH_DATA_API float Length() const;
};

/** SPPInfo: what a renderer applies to the picture. */
struct PostProcessInfo
{
    float blur = 0.0f, gray = 0.0f;
    float dualityH = 0.0f, dualityV = 0.0f;
    float noiseIntensity = 0.0f, noiseGrain = 1.0f, noiseFps = 10.0f;
    std::array<float, 3> colorBase{0.5f, 0.5f, 0.5f};      // the picture x this x 2
    std::array<float, 3> colorGray{0.333f, 0.333f, 0.333f}; // the grey picture's weights
    std::array<float, 3> colorAdd{0.0f, 0.0f, 0.0f};
    std::string colorMap1, colorMap2;                        // cm_tex1 / cm_tex2
    float colorMapInfluence = 0.0f, colorMapInterpolate = 0.0f;

    /** Nothing changed (pp_identity). */
    NOOLITH_DATA_API bool IsIdentity(float epsilon = 1e-4f) const;
};

/** BasicPostProcessAnimator: a .ppe file's eleven curves. */
class PostProcessAnimation
{
public:
    /** A .ppe file's bytes. False if it isn't one. */
    NOOLITH_DATA_API bool Load(const std::uint8_t* data, std::size_t size);
    float Length() const { return length; }
    /** The curves at a time (BasicPostProcessAnimator::Update), with CPostprocessAnimator::Process's defaults for the curves without keys. */
    NOOLITH_DATA_API PostProcessInfo Evaluate(float time) const;

private:
    std::array<Envelope, 3> base, add, grayColor;
    Envelope gray, blur, dualityH, dualityV, noiseIntensity, noiseGrain, noiseFps, colorMapInfluence;
    std::string colorMap;
    float length = 0.0f;
};

/**
 * The post-process effectors playing (the actor's CCameraManager), by the scripts' ids
 * (level.add_pp_effector, remove_pp_effector, set_pp_effector_factor).
 */
class PostProcessEffectors
{
public:
    /** AddPPEffector: one with the id already there goes first. */
    NOOLITH_DATA_API void Add(int id, std::shared_ptr<const PostProcessAnimation> animation, bool cyclic);
    /** level.remove_pp_effector: it fades out over a second (CPostprocessAnimator::Stop(1)). False if there's none. */
    NOOLITH_DATA_API bool Stop(int id, float speed = 1.0f);
    /** RemovePPEffector: gone at once. */
    NOOLITH_DATA_API void Remove(int id);
    /** level.set_pp_effector_factor(id, f, speed): towards f at the speed (SetDesiredFactor). */
    NOOLITH_DATA_API bool SetDesiredFactor(int id, float factor, float speed);
    /** level.set_pp_effector_factor(id, f): f at once (SetCurrentFactor). */
    NOOLITH_DATA_API bool SetCurrentFactor(int id, float factor);
    bool Has(int id) const { return Find(id) != nullptr; }
    std::size_t Count() const { return effectors.size(); }

    /**
     * A frame (UpdatePPEffectors): each effector's curves at its time, weighed by its factor,
     * summed over the identity. Those that have ended (a one-shot's length, a fade to nothing) go.
     */
    NOOLITH_DATA_API const PostProcessInfo& Update(float timeGlobal, float dt);
    const PostProcessInfo& Current() const { return current; }

private:
    struct Effector
    {
        int id = 0;
        std::shared_ptr<const PostProcessAnimation> animation;
        bool cyclic = false, stopping = false;
        float lifeTime = 0.0f, startTime = -1.0f;
        float factor = 1.0f, destFactor = 1.0f, factorSpeed = 1.0f;
    };
    Effector* Find(int id);
    const Effector* Find(int id) const;
    std::vector<Effector> effectors;
    PostProcessInfo current;
};
} // namespace noolith::game
