#include "NoolithData/Game/Grenade.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>

namespace noolith::game
{
namespace
{
float GrenadeFloat(const Ini& ini, const std::string& section, const char* line, float fallback)
{
    const std::string* text = ini.ReadString(section, line);
    return text ? static_cast<float>(std::atof(text->c_str())) : fallback;
}

// exp_dist_extinction_factor: at the blast radius the wave is this many times weaker.
constexpr float kBlastExtinction = 3.0f;
constexpr float kGrenadePi = 3.14159265358979f;
} // namespace

bool GrenadeParams::Load(const Ini& system, const std::string& section, GrenadeParams& out)
{
    if (!system.LineExist(section, "force_min") || !system.LineExist(section, "destroy_time"))
        return false;
    out = GrenadeParams();
    out.forceMin = GrenadeFloat(system, section, "force_min", 10.0f);
    out.forceConst = GrenadeFloat(system, section, "force_const", 25.0f);
    out.forceMax = GrenadeFloat(system, section, "force_max", 30.0f);
    out.forceGrowSpeed = GrenadeFloat(system, section, "force_grow_speed", 20.0f);
    out.destroyTimeMs = static_cast<std::uint32_t>(std::max(GrenadeFloat(system, section, "destroy_time", 2500.0f), 0.0f));
    out.blast = GrenadeFloat(system, section, "blast", 0.0f);
    out.blastRadius = GrenadeFloat(system, section, "blast_r", 0.0f);
    out.blastImpulse = GrenadeFloat(system, section, "blast_impulse", 0.0f);
    out.frags = static_cast<int>(GrenadeFloat(system, section, "frags", 0.0f));
    out.fragsRadius = GrenadeFloat(system, section, "frags_r", 0.0f);
    out.fragHit = GrenadeFloat(system, section, "frag_hit", 0.0f);
    out.fragImpulse = GrenadeFloat(system, section, "frag_hit_impulse", 0.0f);
    out.fragmentSpeed = GrenadeFloat(system, section, "fragment_speed", 0.0f);
    if (const std::string* type = system.ReadString(section, "hit_type_blast"))
        out.blastType = HitTypeFromName(*type);
    if (const std::string* type = system.ReadString(section, "hit_type_frag"))
        out.fragType = HitTypeFromName(*type);
    out.upThrowFactor = GrenadeFloat(system, section, "up_throw_factor", 0.0f);
    out.wallmarkSize = GrenadeFloat(system, section, "wm_size", 0.0f);
    if (const std::string* particles = system.ReadString(section, "explode_particles"))
        out.explodeParticles = *particles;
    if (const std::string* sound = system.ReadString(section, "snd_explode"))
        out.explodeSound = GetItem(*sound, 0);
    if (const std::string* color = system.ReadString(section, "light_color"))
        std::sscanf(color->c_str(), "%f,%f,%f", &out.lightColor[0], &out.lightColor[1], &out.lightColor[2]);
    out.lightRange = GrenadeFloat(system, section, "light_range", 0.0f);
    out.lightTime = GrenadeFloat(system, section, "light_time", 0.0f);
    return true;
}

bool GrenadeThrow::Start(bool constantForce)
{
    if (active)
        return false;
    active = true;
    constant = constantForce;
    force = params.forceMin;
    return true;
}

void GrenadeThrow::Hold(float dt)
{
    if (!active || constant)
        return;
    force = std::clamp(force + params.forceGrowSpeed * dt, params.forceMin, params.forceMax);
}

float GrenadeThrow::Release()
{
    const float thrown = constant ? params.forceConst : force;
    active = false;
    force = params.forceMin;
    return thrown;
}

float GrenadeThrow::Factor() const
{
    const float span = params.forceMax - params.forceMin;
    return span > 0.0f ? std::clamp((force - params.forceMin) / span, 0.0f, 1.0f) : 0.0f;
}

void GrenadeVelocity(const float direction[3], float force, const float throwerVelocity[3], float out[3])
{
    const float length = std::sqrt(direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]);
    for (int i = 0; i < 3; ++i)
        out[i] = (length > 1e-6f ? direction[i] / length * force : 0.0f) + (throwerVelocity ? throwerVelocity[i] : 0.0f);
}

BlastHit GrenadeBlast(const GrenadeParams& params, const float centre[3], const float target[3], float cover)
{
    BlastHit hit;
    hit.type = params.blastType;
    float dir[3] = {target[0] - centre[0], target[1] - centre[1], target[2] - centre[2]};
    const float range = std::sqrt(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]);
    // CExplosive::TestPassEffect: the wave's falloff with the distance, times what gets past the cover.
    const float radiusSq = params.blastRadius * params.blastRadius;
    float effect = 1.0f;
    if (range > 1e-4f)
    {
        const float denominator = range * range * (kBlastExtinction - 1.0f) + radiusSq;
        effect = (denominator > 0.0f ? radiusSq / denominator : 0.0f) * std::clamp(cover, 0.0f, 1.0f);
        for (float& d : dir)
            d /= range;
    }
    else
    {
        dir[0] = 0.0f;
        dir[1] = 1.0f;
        dir[2] = 0.0f;
    }
    // (CExplosive only tests the things its blast radius reaches.)
    if (range > params.blastRadius)
        effect = 0.0f;
    hit.power = params.blast * effect;
    hit.impulse = params.blastImpulse * effect;
    // ExplodeWaveProcessObject: the push is lifted by up_throw_factor and made a unit again.
    const float lifted = std::sqrt(params.upThrowFactor * params.upThrowFactor + 1.0f + 2.0f * params.upThrowFactor * dir[1]);
    dir[1] += params.upThrowFactor;
    for (int i = 0; i < 3; ++i)
        hit.direction[i] = lifted > 1e-6f ? dir[i] / lifted : (i == 1 ? 1.0f : 0.0f);
    return hit;
}

std::vector<Shot> GrenadeFragments(const GrenadeParams& params, const float centre[3], std::uint32_t who, std::uint32_t grenade)
{
    std::vector<Shot> out;
    out.reserve(static_cast<std::size_t>(std::max(params.frags, 0)));
    for (int i = 0; i < params.frags; ++i)
    {
        // Fvector::random_dir: even over the sphere.
        const float z = RandomFloat(-1.0f, 1.0f), angle = RandomFloat(0.0f, 2.0f * kGrenadePi);
        const float r = std::sqrt(std::max(1.0f - z * z, 0.0f));
        Shot s;
        for (int k = 0; k < 3; ++k)
            s.origin[k] = centre[k];
        s.direction[0] = r * std::cos(angle);
        s.direction[1] = r * std::sin(angle);
        s.direction[2] = z;
        s.speed = params.fragmentSpeed;
        s.power = params.fragHit;
        s.impulse = params.fragImpulse;
        s.maxDistance = params.fragsRadius;
        s.type = params.fragType;
        s.tracer = false;
        s.armorPiercing = 1.0f; // the fragments' cartridge: every factor 1, no tracer
        s.pierce = 1.0f;
        s.wallmarkSize = params.wallmarkSize;
        s.who = who;
        s.weapon = grenade;
        out.push_back(s);
    }
    return out;
}
} // namespace noolith::game
