#pragma once

// Anomalies (OpenXRay xrGame: CCustomZone and its kinds CMosquitoBald, CBaseGraviZone/CMincer,
// CRadioactiveZone, CVisualZone/CHairsZone, CAmebaZone, CTorridZone, CNoGravityZone, CZoneCampfire,
// and CZoneEffector): a zone's settings from its section, its states (idle, awaking, blowout,
// accumulate, disabled), the objects in it (entering, staying, leaving) and what it does to them.
// Plain C++, no Unreal: the front end says what is near a zone each frame and shows or applies what
// comes out (hits, pulls, lifts, particles, sounds, lights, artefacts thrown out).
// X-Ray space (metres, y up) throughout.

#include "NoolithData/Export.h"
#include "NoolithData/Game/Combat.h"
#include "NoolithData/Game/ServerEntities.h"

#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
enum class ZoneKind
{
    Custom,       // CCustomZone: states only
    MosquitoBald, // electra, burner, acid mine, springboard...: hits at the blowout (CMosquitoBald)
    Mincer,       // gravitational mines: pull, lift, tear (CMincer)
    Radioactive,  // radiation and psy fields: a steady dose (CRadioactiveZone)
    Hairs,        // burning fuzz, rusty hair: a model that lashes out at movement (CHairsZone)
    Ameba,        // a model that slows and hits (CAmebaZone)
    Torrid,       // a fireball moving along a path (CTorridZone)
    NoGravity,    // no gravity inside (CNoGravityZone)
    Campfire      // a campfire, turned on and off by scripts (CZoneCampfire)
};

/** A section's class ("ZS_MBALD", "Z_MINCER", ...): the zone kind and its server class. False if it's not an anomaly. */
NOOLITH_DATA_API bool ZoneKindOf(const std::string& clsid, ZoneKind& kind, ZoneEntity& entity);

enum class ZoneState
{
    Idle,
    Awaking,
    Blowout,
    Accumulate,
    Disabled
};

/** What a zone's section says (CCustomZone::Load, net_Spawn, and the kinds' Load). Times in ms. */
struct ZoneSettings
{
    ZoneKind kind = ZoneKind::Custom;
    std::string section;

    int disableHitTime = -1;      // an object that's not alive is left alone after this long in the zone
    int disableHitTimeSmall = -1; // the same for small ones
    int disableIdleTime = -1;     // its idle particles stop after this long
    float hitImpulseScale = 1.0f;
    float effectiveRadius = 1.0f;
    HitType hitType = HitType::Wound;
    bool ignoreNonAlive = false;
    bool ignoreSmall = false;
    bool ignoreArtefacts = false;
    int stateTime[4] = {-1, 0, 0, 0}; // idle (none), awaking, blowout, accumulate
    bool blowoutOnce = false;

    std::string idleSound, accumSound, awakeSound, blowoutSound, hitSound, entranceSound;
    std::string idleParticles, blowoutParticles, accumParticles, awakeParticles;
    std::string entranceParticlesSmall, entranceParticlesBig;
    std::string hitParticlesSmall, hitParticlesBig;
    std::string idleObjectParticlesSmall, idleObjectParticlesBig; // on the objects inside
    bool idleObjectParticlesDontStop = false;
    std::string boltEntranceParticles;

    std::string postprocess;     // the effector's section
    std::string postprocessFile; // its .ppe
    float postprocessRadiusMin = 0.0f, postprocessRadiusMax = 0.0f; // parts of the zone's radius

    std::uint32_t blowoutParticlesTime = 0, blowoutLightTime = 0, blowoutSoundTime = 0, blowoutExplosionTime = 0;
    bool blowoutWind = false;
    std::uint32_t windTimeStart = 0, windTimePeak = 0, windTimeEnd = 0;
    float windPower = 0.0f;

    bool blowoutLight = false;
    float lightColor[3] = {1.0f, 1.0f, 1.0f};
    float lightRange = 0.0f, lightTime = 0.0f, lightHeight = 0.0f; // light time in s

    bool idleLight = false;
    float idleLightRange = 0.0f, idleLightRangeDelta = 0.25f, idleLightHeight = 0.0f;
    std::string idleLightAnimation; // lanims.xr
    bool idleLightShadow = true, idleLightVolumetric = false;

    bool spawnArtefacts = false;
    float artefactSpawnProbability = 0.0f;
    std::string artefactSpawnParticles, artefactBornSound;
    float throwOutPower = 0.0f, artefactSpawnHeight = 0.0f;
    std::vector<std::pair<std::string, float>> artefacts; // section, probability (normalised)

    bool secondaryHit = false;
    float secondaryHitPower = 0.0f;
    float maxStartPower = -1.0f; // -1: the spawn's power
    float attenuation = 1.0f;

    // CBaseGraviZone
    float throwInImpulse = 0.0f, throwInImpulseAlive = 0.0f, throwInAtten = 0.0f, blowoutRadiusPercent = 0.0f;
    float teleHeight = 0.0f;
    std::uint32_t timeToTele = 0, telePause = 0;
    std::string teleParticlesSmall, teleParticlesBig;
    // CMincer
    std::string tearingParticles, tornParticles, tearingSound;
    float throwOutImpulse = 0.0f;
    float actorBlowoutRadiusPercent = 0.5f;
    // CHairsZone
    float minSpeedToReact = 0.0f;
    // CVisualZone
    std::uint32_t attackAnimationStart = 0, attackAnimationEnd = 0;
    // CAmebaZone
    float maxVelocityInZone = 1.0f;
    // CZoneCampfire
    std::string disabledParticles, enablingParticles, disabledSound;

    /** False if the section lacks what every zone needs (its times and hit settings). */
    NOOLITH_DATA_API bool Load(const Ini& ini, const std::string& section, ZoneKind kind);
};

/** Something near a zone, as the front end sees it this frame. */
struct ZoneObject
{
    std::uint32_t id = 0;      // the front end's own id for it
    float position[3] = {};    // Position(): a character's feet
    float centre[3] = {};      // Center(): the middle of its model
    float radius = 0.5f;       // Radius()
    float mass = 1.0f;         // kg
    float speed = 0.0f;        // m/s
    bool creature = false;     // a person or a monster (CEntityAlive), alive or dead
    bool alive = false;
    bool actor = false;        // the player
    bool artefact = false;
    bool bolt = false;
    bool physics = true;       // has a physics body to push (a skeleton's bodies, an item's)
};

/** What a zone did this frame, for the front end to apply and show. */
struct ZoneFrame
{
    struct ObjectHit
    {
        std::uint32_t id = 0;
        Hit hit; // power, type, direction, impulse (for the body)
    };
    std::vector<ObjectHit> hits;

    /** Pulled toward the zone: a living creature moves (velocity, m/s, added to its own this frame), a body is pushed (impulse). */
    struct Pull
    {
        std::uint32_t id = 0;
        float direction[3] = {};
        float velocity = 0.0f;
        float impulse = 0.0f;
    };
    std::vector<Pull> pulls;

    /** Telekinesis: a body lifted toward a point (time: for how long, ms), released, or thrown out (impulse along direction). */
    struct Lift
    {
        enum class Kind
        {
            Raise,
            Release,
            Throw
        };
        Kind kind = Kind::Raise;
        std::uint32_t id = 0;
        float target[3] = {};
        float strength = 0.0f;
        std::uint32_t time = 0;
        float direction[3] = {};
        float impulse = 0.0f;
    };
    std::vector<Lift> lifts;

    /** Particles and a sound, once: at a place, or on an object (object != 0). */
    struct Effect
    {
        std::string particles;
        std::string sound;
        float position[3] = {};
        std::uint32_t object = 0;
    };
    std::vector<Effect> effects;

    /** Particles kept on an object while it's in the zone (start or stop). */
    struct ObjectParticles
    {
        std::uint32_t id = 0;
        std::string particles;
        bool start = true;
    };
    std::vector<ObjectParticles> objectParticles;

    /** An artefact thrown out at the blowout (CCustomZone::BornArtefact / ThrowOutArtefact). */
    struct Artefact
    {
        std::string section;
        float position[3] = {};
        float direction[3] = {};
        float impulse = 0.0f;
        std::string particles;
        std::string sound;
    };
    std::vector<Artefact> artefacts;

    /** A no-gravity zone: gravity off for an object inside, on again once it's out. */
    struct Gravity
    {
        std::uint32_t id = 0;
        bool on = true;
    };
    std::vector<Gravity> gravity;

    /** An ameba zone: the most a creature inside may move (m/s). */
    struct SpeedLimit
    {
        std::uint32_t id = 0;
        float speed = 0.0f;
    };
    std::vector<SpeedLimit> speedLimits;

    std::vector<std::uint32_t> entered, left;
    std::string animation;     // a visual zone's model: the cycle to play now ("" = as it is)
    bool idleChanged = false;  // switched on or off: its idle particles, sound and light follow Enabled()
    float wind = -1.0f;        // the weather's wind strength while its blowout wind blows (-1: no change)
    bool windStopped = false;  // the wind goes back to what it was
    bool blowoutLightStarted = false;
    bool stateChanged = false;

    NOOLITH_DATA_API void Clear();
};

class Zone
{
public:
    /**
     * The zone of a spawn: its section's settings, the spawn's shapes and power, placed at position
     * with angles (X-Ray o_Angle, radians). False if the section isn't a zone the game can use.
     */
    NOOLITH_DATA_API bool Setup(const Ini& ini, const std::string& section, ZoneKind kind, const ZoneSpawnState& spawn, const float position[3],
        const float angles[3]);

    const ZoneSettings& Settings() const { return settings; }
    ZoneState State() const { return state; }
    bool Enabled() const { return state != ZoneState::Disabled; }
    const float* Position() const { return xform + 9; }
    /** The middle of its collision form (CGameObject::Center), a mincer's own position. */
    NOOLITH_DATA_API void Centre(float out[3]) const;
    /** The radius of the sphere around its collision form (Radius()). */
    float Radius() const { return sphereRadius; }
    float MaxPower() const { return maxPower; }
    /** A visual zone's model cycles (from its spawn): the one it idles in, the one it lashes out with. */
    const std::string& StartupAnimation() const { return startupAnimation; }
    const std::string& AttackAnimation() const { return attackAnimation; }
    const std::vector<SpawnShape>& Shapes() const { return shapes; }

    /** CCF_Shape::Contact: whether an object's sphere touches the zone's shapes. */
    NOOLITH_DATA_API bool Contact(const float centre[3], float radius) const;
    /** 1 at the middle, down to 0 at the effective radius (attenuation). */
    NOOLITH_DATA_API float RelativePower(float distance, float nearestShapeRadius) const;
    float Power(float distance, float nearestShapeRadius) const { return maxPower * RelativePower(distance, nearestShapeRadius); }
    /** CCustomZone::CalcDistanceTo: the distance to the nearest shape's centre and that shape's size. */
    NOOLITH_DATA_API void DistanceTo(const float point[3], float& distance, float& radius) const;

    /**
     * One frame: dt seconds, the objects near the zone (the ones touching it count), and the camera
     * (for the wind and the effector). What happens goes into out (cleared first).
     */
    NOOLITH_DATA_API void Update(float dt, const std::vector<ZoneObject>& nearby, const float camera[3], ZoneFrame& out);

    /** A bullet went through it (CCustomZone::Hit): its entrance particles and sound there. */
    NOOLITH_DATA_API void BulletHit(const float point[3], ZoneFrame& out) const;

    /** The flash at a blowout: colour (already faded) and range, at Position() + its height. False if it's out. */
    NOOLITH_DATA_API bool BlowoutLight(float color[3], float& range) const;
    /** The idle light's range this frame (its colour comes from its light animation). False if it has none or it's off. */
    NOOLITH_DATA_API bool IdleLight(float& range, float& height) const;
    /** How much the camera's effector shows (0..1, 0: off), less the outfit's protection from the zone's hit type. */
    NOOLITH_DATA_API float EffectorFactor(const float camera[3], float protection) const;

    /** Campfires: lit or put out (by scripts), fading over three seconds. */
    NOOLITH_DATA_API void TurnOn(ZoneFrame& out);
    NOOLITH_DATA_API void TurnOff(ZoneFrame& out);
    bool IsOn() const { return turnedOn; }
    /** While a campfire is fading in or out: 0..1 (1 = fully lit). */
    NOOLITH_DATA_API float CampfireFade() const;

    /** The time since it was set up (s). */
    float Time() const { return static_cast<float>(timeGlobal) * 0.001f; }

private:
    struct Info
    {
        std::uint32_t id = 0;
        ZoneObject object;
        std::uint32_t timeInZone = 0; // ms
        bool small = false;
        bool nonAlive = false;
        bool ignore = false;
        float timeAffected = 0.0f; // s (radioactive zones)
        bool tele = false;
        bool torn = false;
    };

    void Switch(ZoneState newState, ZoneFrame& out);
    void UpdateWorkload(std::uint32_t dt, const float camera[3], ZoneFrame& out);
    void UpdateOnOff(ZoneFrame& out);
    bool CheckActive() const;
    void CheckForAwaking(ZoneFrame& out);
    bool IdleState(std::uint32_t dt, ZoneFrame& out);
    bool BlowoutState(ZoneFrame& out);
    bool AccumulateState(ZoneFrame& out);
    void UpdateBlowout(ZoneFrame& out);
    void UpdateWind(ZoneFrame& out);
    void AffectObjects(ZoneFrame& out);
    void Affect(Info& info, ZoneFrame& out);
    void UpdateSecondaryHit(ZoneFrame& out);
    void BornArtefact(ZoneFrame& out);
    void PlayHit(const Info& info, ZoneFrame& out) const;
    void PlayEntrance(const Info& info, ZoneFrame& out) const;
    void PlayObjectIdle(const Info& info, bool start, ZoneFrame& out) const;
    void Enter(Info& info, ZoneFrame& out);
    void Exit(const Info& info, ZoneFrame& out);
    void AddHit(const Info& info, const float direction[3], float power, float impulse, HitType type, ZoneFrame& out) const;
    void GraviAffect(Info& info, ZoneFrame& out);
    void GraviPull(Info& info, const float direction[3], float distance, ZoneFrame& out);
    float BlowoutRadiusPercent(const Info& info) const;
    void ThrowInCentre(float out[3]) const;
    float NearestShapeRadius() const;
    void ToWorld(const float local[3], float out[3]) const;
    bool Crossed(std::uint32_t mark) const
    {
        return mark >= static_cast<std::uint32_t>(previousStateTime) && mark < static_cast<std::uint32_t>(stateTime);
    }

    ZoneSettings settings;
    std::vector<SpawnShape> shapes;
    std::string startupAnimation, attackAnimation;
    float frameScale = 1.0f; // this frame against a 60 fps one (what X-Ray does each frame)
    std::uint32_t frameNumber = 0, affectFrame = 0xFFFFFFFFu; // AffectObjects once a frame
    float xform[12] = {1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0}; // rows i, j, k, c
    float sphereCentre[3] = {}; // local
    float sphereRadius = 1.0f;
    float maxPower = 0.0f;
    ZoneState state = ZoneState::Idle;
    int stateTime = 0, previousStateTime = 0;
    std::uint64_t timeGlobal = 0; // ms since setup
    float msRemainder = 0.0f;
    bool active = false; // something not ignored is inside
    std::vector<Info> inside;
    bool useOnOff = false;
    std::uint32_t timeToEnable = 0, timeToDisable = 0, timeShift = 0;
    bool lastBlowoutUpdate = false;
    float lightTimeLeft = 0.0f; // ms of timeGlobal when the blowout light is out
    bool windActive = false;
    float distanceToCamera = 1e30f;
    std::uint32_t teleTime = 0;
    std::vector<std::string> prefetched; // artefacts waiting in the zone
    bool turnedOn = true;
    std::uint64_t turnTime = 0; // campfire: when its fade ends (ms of timeGlobal), 0 = not fading
};
} // namespace noolith::game
