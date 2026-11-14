#pragma once

// Thrown grenades (OpenXRay xrGame: CMissile's throw, CGrenade's fuse, CExplosive's blast and
// fragments): how hard a grenade leaves the hand by how long the throw is held, when it goes
// off, what its blast does to a thing by its distance and cover, and the fragments it sends out
// as bullets. Plain C++, no Unreal: the grenade's flight is the host's physics, as it is X-Ray's.

#include "NoolithData/Export.h"
#include "NoolithData/Game/Combat.h"
#include "NoolithData/Game/Weapon.h"

#include <cstdint>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
/** A grenade section's settings (CMissile::Load, CExplosive::Load). */
struct GrenadeParams
{
    // The throw (metres a second).
    float forceMin = 10.0f, forceConst = 25.0f, forceMax = 30.0f, forceGrowSpeed = 20.0f;
    std::uint32_t destroyTimeMs = 2500; // the fuse, from the throw
    // The blast.
    float blast = 0.0f, blastRadius = 0.0f, blastImpulse = 0.0f;
    HitType blastType = HitType::Explosion;
    float upThrowFactor = 0.0f;
    // The fragments.
    int frags = 0;
    float fragsRadius = 0.0f, fragHit = 0.0f, fragImpulse = 0.0f, fragmentSpeed = 0.0f;
    HitType fragType = HitType::FireWound;
    // What the host shows and plays.
    std::string explodeParticles, explodeSound;
    float lightColor[3] = {0.0f, 0.0f, 0.0f};
    float lightRange = 0.0f, lightTime = 0.0f;
    float wallmarkSize = 0.0f;

    /** False if the section has no throw settings (it isn't a grenade). */
    NOOLITH_DATA_API static bool Load(const Ini& system, const std::string& section, GrenadeParams& out);
};

/**
 * The throw in the hand (CMissile's states eThrowStart, eReady, eThrow): the fire key throws at
 * the constant force; the zoom key winds up from the least force to the most while it's held
 * and throws when it's let go.
 */
class GrenadeThrow
{
public:
    explicit GrenadeThrow(const GrenadeParams& p) : params(p), force(p.forceMin) {}
    /** kWPN_FIRE pressed (constant force) or kWPN_ZOOM pressed (winding up). False if a throw is already under way. */
    NOOLITH_DATA_API bool Start(bool constantForce);
    /** A frame with the hand ready and the key still held: the force grows (the actor's only). */
    NOOLITH_DATA_API void Hold(float dt);
    /** The key let go, or the fire key's throw: the force the grenade leaves with; the hand is free again. */
    NOOLITH_DATA_API float Release();
    bool Active() const { return active; }
    /** How far the wind-up is, 0..1 (the HUD's throw bar). */
    NOOLITH_DATA_API float Factor() const;

private:
    GrenadeParams params;
    float force;
    bool active = false, constant = false;
};

/** CMissile::activate_physic_shell: the grenade's first velocity, the thrower's own added. */
NOOLITH_DATA_API void GrenadeVelocity(const float direction[3], float force, const float throwerVelocity[3], float out[3]);

/** What the blast does to one thing (CExplosive::ExplodeWaveProcessObject). */
struct BlastHit
{
    float power = 0.0f, impulse = 0.0f;
    float direction[3] = {0.0f, 1.0f, 0.0f}; // from the explosion, thrown upwards by up_throw_factor
    HitType type = HitType::Explosion;
    bool Any() const { return impulse > 0.001f || power > 0.001f; }
};

/**
 * The blast on a thing whose middle is at `target`, the explosion at `centre`. cover is the part
 * of the blast that reaches it past what stands between (1: nothing in the way; the host's ray
 * test, CExplosive's shoot factor). X-Ray averages five rays to random points of the thing's box;
 * this takes its middle.
 */
NOOLITH_DATA_API BlastHit GrenadeBlast(const GrenadeParams& params, const float centre[3], const float target[3], float cover = 1.0f);

/** CExplosive::Explode's fragments: `frags` bullets in random directions from the explosion. */
NOOLITH_DATA_API std::vector<Shot> GrenadeFragments(const GrenadeParams& params, const float centre[3], std::uint32_t who, std::uint32_t grenade);
} // namespace noolith::game
