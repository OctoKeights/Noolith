#pragma once

// Weapons as X-Ray's game fires them (OpenXRay xrGame: Weapon.cpp, WeaponMagazined.cpp,
// WeaponFire.cpp, WeaponDispersion.cpp, ShootingObject.cpp, WeaponAmmo.cpp CCartridge, WeaponKnife.cpp,
// EffectorShot.cpp CWeaponShotEffector, fire_disp_controller.cpp, Actor_Weapon.cpp, and the bullets of
// Level_Bullet_Manager.cpp with Level_bullet_manager_firetrace.cpp): a weapon's parameters from its
// section, the cartridges, the state of the weapon in someone's hands (fire modes, rate of fire,
// queues, misfires, wear, the dispersion of each shot, the camera's recoil), and the bullets' flight
// (gravity and air resistance, ricochets, going through materials, the power left when they hit).
// Plain C++, no Unreal: the front end traces each stretch of a bullet's flight against the world
// and tells the bullet what it met.

#include "NoolithData/Export.h"
#include "NoolithData/Game/Combat.h"

#include <array>
#include <cstdint>
#include <map>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
struct GameMaterial;
} // namespace noolith

namespace noolith::game
{
struct Item;
class ItemCatalogue;

/** CCartridge's parameters (an ammo section). */
struct CartridgeParams
{
    std::string section;
    float kDist = 1.0f, kDisp = 1.0f, kHit = 1.0f, kImpulse = 1.0f, kAP = 0.0f, kAirRes = 1.0f;
    float kPierce = 1.0f; // Shadow of Chernobyl's piercing
    int buckShot = 1;
    float impair = 1.0f;
    float wallmarkSize = 0.05f;
    int tracerColor = 0;
    bool tracer = false, ricochet = true, explosive = false, magneticBeam = false, fourToOneTracer = false;

    /** defaultAirRes: [bullet_manager] air_resistance_k, for sections without k_air_resistance. */
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section, float defaultAirRes);
};

/** [bullet_manager]: the world's ballistics. */
struct BallisticsConfig
{
    float gravity = 9.81f;
    float airResistanceK = 1.0f;
    float minBulletSpeed = 3.0f;
    float collisionEnergyMin = 0.8f;
    float collisionEnergyMax = 0.6f;
    float hitProbabilityMaxDist = 3.0f;
    float tracerWidth = 0.08f, tracerLengthMax = 225.0f, tracerLengthMin = 0.0f;
    float timeFactor = 1.0f; // bullet_velocity_time_factor
    /**
     * Shadow of Chernobyl's materials: shoot factors say how much of a bullet gets through (the
     * bullet's pierce times it), where Clear Sky's and Call of Pripyat's are the armour piercing
     * needed. The front end sets it for Shadow of Chernobyl's data.
     */
    bool shadowOfChernobyl = false;

    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section = "bullet_manager");
};

/** CameraRecoil: how the view climbs and wanders while shooting (radians). */
struct CameraRecoil
{
    float dispersion = 0.0f, dispersionInc = 0.0f, dispersionFrac = 0.7f;
    float maxAngleVert = 0.0f, maxAngleHorz = 0.0f, stepAngleHorz = 0.0f;
    float relaxSpeed = 0.0f, relaxSpeedAi = 0.0f;
    bool returnMode = true, stopReturn = false;
};

/** A weapon sound line: "weapons\\ak74_draw, 0.5, 0.1" (the file, its volume, its delay in seconds). */
struct WeaponSound
{
    std::string file;
    float volume = 1.0f;
    float delay = 0.0f;
};

/** A weapon's section, read once (CWeapon::Load, CWeaponMagazined::Load, CShootingObject::Load, CWeaponKnife::Load). */
struct WeaponParams
{
    std::string section, className, hudSection;
    bool knife = false;
    bool magazined = true;
    bool shotgun = false;

    // Firing
    float oneShotTime = 0.1f;   // seconds between shots (60 / rpm)
    float modeShotTime = 0.1f;  // rpm_mode_2 (two-shot bursts)
    bool cycleDown = false;
    std::vector<int> fireModes; // 1 single, 3 burst, -1 automatic; empty: one mode (automatic)
    int preferredFireMode = -1;
    std::array<float, 4> hitPower{};         // by Difficulty
    std::array<float, 4> hitPowerCritical{};
    float hitImpulse = 0.0f;
    HitType hitType = HitType::FireWound;
    float fireDistance = 100.0f;
    float bulletSpeed = 300.0f;
    float airResistanceFactor = 1.0f;
    bool useAimBullet = false;
    float timeToAim = 0.0f;
    float fireDispersionBase = 0.0f;    // radians
    float conditionDispersionFactor = 0.0f;
    float crosshairInertion = 5.91f;
    int baseDispersionedBullets = 0;
    std::array<float, 4> hitProbability{{1.0f, 1.0f, 1.0f, 1.0f}};

    // Wear and misfires
    float conditionShotDec = 0.0f, conditionQueueShotDec = 0.0f;
    bool misfireOldFormula = false;
    float misfireProbability = 0.0f, misfireConditionK = 1.0f;
    float misfireStartCondition = 0.95f, misfireEndCondition = 0.0f, misfireStartProbability = 0.0f, misfireEndProbability = 0.0f;

    // Recoil and how the shooter's moving spreads the shots (PDM: the actor's dispersion factors)
    CameraRecoil recoil, zoomRecoil;
    float pdmBase = 1.0f, pdmVel = 1.0f, pdmAccel = 1.0f, pdmCrouch = 1.0f, pdmCrouchNoAcc = 1.0f;

    // Magazine
    int magSize = 0;
    std::vector<std::string> ammoClasses;
    bool hasTracers = true;

    // The knife's second attack (CWeaponKnife)
    std::array<float, 4> hitPower2{};
    float hitImpulse2 = 0.0f;
    HitType hitType2 = HitType::Wound;
    float splash1Dist = 0.0f, splash2Dist = 0.0f, splash1Radius = 0.0f, splash2Radius = 0.0f;

    // Zoom
    bool zoomEnabled = false;
    float zoomRotateTime = 0.25f;
    float scopeZoomFactor = 0.0f;
    float ironsightZoomFactor = 50.0f;
    int scopeStatus = 0; // 0 none, 1 permanent, 2 attachable
    /** A scope the weapon has (scope_status 1: its own) or takes (2: an addon item). */
    struct Scope
    {
        std::string item;    // the addon's section ("" for a built-in scope)
        std::string texture; // scope_texture: the picture over the screen when aiming ("" for none)
        float zoomFactor = 0.0f;
    };
    std::vector<Scope> scopes;
    /** The scope in use by the item's addon flags (CWeapon::IsScopeAttached), nullptr for none. */
    NOOLITH_DATA_API const Scope* AttachedScope(std::uint8_t addons) const;
    /**
     * CActor::currentFOV while zoomed: the zoom factor x 0.75, X-Ray's vertical degrees. The
     * factor is the scope's when one is on (CWeaponMagazined::InitAddons), else the weapon's
     * scope_zoom_factor, else the iron sight's.
     */
    NOOLITH_DATA_API float ZoomFov(std::uint8_t addons = 0) const;

    // What the front end shows and plays
    std::map<std::string, WeaponSound> sounds; // "snd_shoot", "snd_empty", "snd_reload", "snd_draw", "snd_holster", ...
    std::string flameParticles, smokeParticles, shellParticles, shotParticles;
    float firePoint[3] = {0.0f, 0.0f, 0.0f}; // third person (the hud section has the first person ones)
    float shellPoint[3] = {0.0f, 0.0f, 0.0f};
    bool lightEnabled = true;
    float lightColor[3] = {0.6f, 0.5f, 0.3f};
    float lightRange = 5.0f, lightVarColor = 0.0f, lightVarRange = 0.0f, lightTime = 0.2f;

    /** The weapon of a section (nullptr when it has no rpm: not a weapon). Read once per ini. */
    NOOLITH_DATA_API static const WeaponParams* Get(const Ini& ini, const std::string& section);
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section);

    NOOLITH_DATA_API const WeaponSound* Sound(const std::string& name) const;
    /** GetConditionMisfireProbability. */
    NOOLITH_DATA_API float MisfireProbability(float condition) const;
    /** GetConditionDispersionFactor. */
    float ConditionDispersionFactor(float condition) const { return 1.0f + conditionDispersionFactor * (1.0f - condition); }
};

/** What the shooter is doing (CEntity::SEntityState), for the actor's accuracy. */
struct ShooterState
{
    float velocity = 0.0f;        // m/s
    float angularVelocity = 0.0f; // rad/s
    bool crouch = false;
    bool accelerated = true;      // running (X-Ray's default pace)
    bool aiming = false;          // zoomed
};

/** The actor's dispersion parameters (disp_base, disp_aim, disp_*_factor in the actor's section). */
struct ActorAccuracyParams
{
    float dispBase = 0.0f, dispAim = 0.0f; // radians
    float dispVelFactor = 0.0f, dispAccelFactor = 0.0f, dispCrouchFactor = 0.0f, dispCrouchNoAccelFactor = 0.0f;
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& actorSection = "actor");
};

/** CActor::GetWeaponAccuracy: the spread the actor adds to the weapon's (radians). */
NOOLITH_DATA_API float ActorAccuracy(const ActorAccuracyParams& actor, const WeaponParams* weapon, const ShooterState& state);

/** random_dir: a direction within a cone of the dispersion (radians), spread as X-Ray does (more near the middle). */
NOOLITH_DATA_API void RandomDirection(const float source[3], float dispersion, float out[3]);

/** CWeaponShotEffector: the camera's recoil (angles in radians). */
class ShotRecoil
{
public:
    NOOLITH_DATA_API void Initialize(const CameraRecoil& recoil);
    /** The parameters only (zooming in or out mid-queue keeps the angles). */
    void SetParams(const CameraRecoil& r) { recoil = r; }
    NOOLITH_DATA_API void Reset();
    /** A shot: shotNumber counts from 1 in a queue; singleShot in single fire mode. */
    NOOLITH_DATA_API void Shot(int shotNumber, bool singleShot);
    /** A frame: relaxing back (when the weapon returns the view), and this frame's change. */
    NOOLITH_DATA_API void Update(float dt, bool shooting);
    /** How far the view moved this frame (pitch up is positive, yaw right is positive). */
    float DeltaPitch() const { return deltaVert; }
    float DeltaYaw() const { return deltaHorz; }
    float Pitch() const { return angleVert; }
    float Yaw() const { return angleHorz; }
    bool Active() const { return active; }

private:
    CameraRecoil recoil;
    float angleVert = 0.0f, angleHorz = 0.0f, prevVert = 0.0f, prevHorz = 0.0f, deltaVert = 0.0f, deltaHorz = 0.0f;
    bool active = false, singleShot = false, shotEnd = true;
};

/** One bullet leaving the barrel (or a knife's blow): what the bullet flies with. */
struct Shot
{
    float origin[3] = {0.0f, 0.0f, 0.0f};
    float direction[3] = {0.0f, 0.0f, 1.0f};
    float speed = 0.0f;
    float power = 0.0f;
    float impulse = 0.0f;
    float maxDistance = 0.0f;
    float armorPiercing = 0.0f;
    float pierce = 1.0f;           // Shadow of Chernobyl's k_pierce
    float airResistance = 0.0f;
    HitType type = HitType::FireWound;
    bool tracer = false, ricochet = true, explosive = false, magneticBeam = false, aimBullet = false;
    float wallmarkSize = 0.05f;
    int tracerColor = 0;
    int shotNumber = 0;
    std::uint32_t who = 0xFFFF, weapon = 0xFFFF;
};

/**
 * The weapon in someone's hands (CWeaponMagazined's states, CWeaponKnife's attacks): the trigger,
 * fire modes, the rate of fire, queues, misfires and wear, the dispersion of each shot and the
 * camera's recoil. The magazine is the item's (ammo, ammoType, condition).
 */
class Weapon
{
public:
    enum class State
    {
        Idle,
        Fire,
        Fire2,    // the knife's second attack
        Misfire,  // jammed until reloaded
        Empty     // nothing in the magazine (an empty click)
    };

    /** What a frame did, for the front end (sounds, flashes, shells, the hands' motions). */
    struct Frame
    {
        std::vector<Shot> shots;
        bool shotSound = false;   // snd_shoot (once per shot fired this frame: shotCount)
        int shotCount = 0;
        bool emptyClick = false;  // snd_empty
        bool misfire = false;     // jammed this frame
        bool magazineEmpty = false;
        bool wantReload = false;  // the magazine ran out with ammo to load (switch2_Empty's TryReload)
        bool fireModeChanged = false;
        bool swing = false;       // the knife started a swing (the hands play it now; the blow lands later)
        bool swingSecond = false; // ... its second attack
    };

    /** The item taken in hand (nullptr: none). */
    NOOLITH_DATA_API void Bind(Item* item, const WeaponParams* params, const ItemCatalogue* catalogue);
    Item* BoundItem() const { return item; }
    const WeaponParams* Params() const { return params; }

    /** kWPN_FIRE down/up (FireStart / FireEnd). */
    NOOLITH_DATA_API void SetTrigger(bool down);
    /** The knife's second attack (kWPN_ZOOM on a knife). */
    NOOLITH_DATA_API void SetTrigger2(bool down);
    bool TriggerDown() const { return triggerDown; }

    /** kWPN_FIREMODE_NEXT / PREV. */
    NOOLITH_DATA_API bool NextFireMode();
    NOOLITH_DATA_API bool PrevFireMode();
    /** The queue size: 1 single, 3 burst, -1 automatic. */
    NOOLITH_DATA_API int FireMode() const;

    /** Zoom (aiming): the zoom recoil is used. */
    void SetZoomed(bool z) { zoomed = z && params && params->zoomEnabled; }
    bool Zoomed() const { return zoomed; }

    /** A misfire clears with a reload (the front end's reload calls this when it's done). */
    void ClearMisfire()
    {
        if (state == State::Misfire)
            state = State::Idle;
    }
    State GetState() const { return state; }
    bool IsMisfire() const { return state == State::Misfire; }

    struct FireContext
    {
        float origin[3] = {0.0f, 0.0f, 0.0f};    // the shooter's eye (the actor: the camera)
        float direction[3] = {0.0f, 0.0f, 1.0f};
        float ownerAccuracy = 0.0f;              // radians (ActorAccuracy, or an NPC's)
        Difficulty difficulty = Difficulty::Stalker;
        bool actor = true;                       // the actor's shots use the difficulty's hit power
        bool ready = true;                       // the hands aren't drawing, holstering or reloading
        float time = 0.0f;                       // seconds since the game started (aim bullets)
        std::uint32_t who = 0xFFFF;
        std::uint32_t weaponId = 0xFFFF;
    };
    /** A frame (dt seconds): shots fired, sounds, the recoil. */
    NOOLITH_DATA_API Frame Update(float dt, const FireContext& context);

    /** The dispersion now (radians): the weapon's (cartridge, condition) and the owner's, smoothed as the crosshair is. */
    float CurrentDispersion() const { return currentDisp; }
    /** GetFireDispersion: without smoothing. */
    NOOLITH_DATA_API float FireDispersion(float ownerAccuracy) const;
    ShotRecoil& Recoil() { return recoil; }
    int ShotsFired() const { return shotNum; }

private:
    const CartridgeParams* Cartridge() const;
    void FireOne(const FireContext& ctx, const float origin[3], const float dir[3], Frame& frame, HitType type, float power, float impulse, float distance);
    void UpdateDispersion(float dt, float target);

    Item* item = nullptr;
    const WeaponParams* params = nullptr;
    const ItemCatalogue* catalogue = nullptr;
    State state = State::Idle;
    bool triggerDown = false, trigger2Down = false;
    bool singleShotPending = false; // a press in single/burst mode fires even if released at once
    bool stoppedAfterQueue = false;
    bool zoomed = false;
    int fireModeIndex = 0;
    int queueSize = -1;
    int shotNum = 0;
    float shotTimer = 0.0f;
    float lastShotTime = -1000.0f;
    float startOrigin[3] = {0.0f, 0.0f, 0.0f}, startDir[3] = {0.0f, 0.0f, 1.0f};
    ShotRecoil recoil;
    float dispStart = 0.0f, dispEnd = 0.0f, dispTime = 0.0f, dispDuration = 0.0f, currentDisp = 0.0f;
    float knifeStrikeIn = -1.0f; // the knife's blow lands a little after the swing starts
    bool knifeSecond = false;
};

/**
 * One bullet in flight (SBullet + CBulletManager): its trajectory under gravity and air resistance,
 * and what happens when it meets something. The front end calls Advance each frame and traces the
 * stretch it gives; on a hit it calls HitSurface (anything it can go through or bounce off) and,
 * for something alive, Damage.
 */
class Bullet
{
public:
    NOOLITH_DATA_API Bullet(const Shot& shot, const BallisticsConfig& config);

    /** The next stretch of the flight (dt real seconds): from and to. False when the bullet's done. */
    NOOLITH_DATA_API bool Advance(float dt, float from[3], float to[3]);

    /** What a hit on a surface did (CBulletManager::ObjectHit). */
    struct Impact
    {
        float power = 0.0f;    // the hit's power (for something alive or breakable)
        float impulse = 0.0f;  // pushed into the object
        bool stopped = false;  // it stays there
        bool ricochet = false; // it flew off in a new direction
        bool pierced = false;  // it went through
        bool passed = false;   // the material doesn't stop bullets at all (bushes)
    };
    /**
     * The bullet met a surface at point (the stretch's hit), with the surface's normal and its game
     * material (nullptr: an ordinary hard surface). The bullet carries on from there (ricochet or
     * pierce) or stops; the next Advance continues the flight.
     */
    NOOLITH_DATA_API Impact HitSurface(const float point[3], const float normal[3], const GameMaterial* material);

    /** The hit an impact makes on something alive (or breakable) at a bone. */
    NOOLITH_DATA_API Hit MakeHit(const Impact& impact, const std::string& bone) const;

    /**
     * Whether a bullet flying at the actor hits it (the hit probability test): the actor's and the
     * weapon's probability for the difficulty, counting fully from hit_probability_max_dist.
     */
    NOOLITH_DATA_API bool HitsActor(float actorHitProbability, float weaponHitProbability, float shooterFactor, float distanceToActor) const;

    const float* Position() const { return position; }
    const float* Direction() const { return direction; }
    float Speed() const { return speed; }
    float FlyDistance() const { return flyDistance; }
    bool Done() const { return done; }
    const Shot& GetShot() const { return shot; }

private:
    void Restart(const float from[3]);
    void TrajectoryPosition(float t, float out[3]) const;

    Shot shot;
    BallisticsConfig config;
    float startPosition[3], startVelocity[3];
    float position[3], direction[3];
    float speed = 0.0f, maxSpeed = 0.0f, power = 0.0f, impulse = 0.0f, armorPiercing = 0.0f, airResistance = 0.0f;
    float time = 0.0f;       // since the last restart
    float flyDistance = 0.0f;
    bool done = false, ricochetAllowed = true, ricochetWas = false, densityMode = false;
    float density = 0.0f, densityStart[3] = {0.0f, 0.0f, 0.0f};
};
} // namespace noolith::game
