#include "NoolithData/Game/Weapon.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Items.h"
#include "NoolithData/GameMaterials.h"
#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <memory>
#include <mutex>

namespace noolith::game
{
namespace
{
constexpr float kPi = 3.14159265358979f;
constexpr float kEps = 1e-6f;
constexpr float kAirResistanceEpsilon = 0.1f;

float Deg(float d) { return d * kPi / 180.0f; }
float Number(const std::string& s) { return static_cast<float>(std::atof(s.c_str())); }

const std::string* Read(const Ini& ini, const std::string& s, const char* line) { return ini.ReadString(s, line); }
float ReadFloat(const Ini& ini, const std::string& s, const char* line, float fallback)
{
    const std::string* v = Read(ini, s, line);
    return v ? Number(*v) : fallback;
}
bool ReadBool(const Ini& ini, const std::string& s, const char* line, bool fallback)
{
    const std::string* v = Read(ini, s, line);
    return v ? Ini::IsBool(*v) : fallback;
}
void ReadVec3(const Ini& ini, const std::string& s, const char* line, float out[3])
{
    if (const std::string* v = Read(ini, s, line))
        for (int i = 0; i < 3; ++i)
            out[i] = Number(GetItem(*v, i));
}

/** "0.31, 0.31, 0.31, 0.31": master, veteran, stalker, novice (CShootingObject::LoadFireParams); missing ones repeat master. */
std::array<float, 4> HitPowers(const std::string& list)
{
    std::array<float, 4> out{};
    const uint32_t n = ItemCount(list);
    const float master = n > 0 ? Number(GetItem(list, 0)) : 0.0f;
    out.fill(master);
    if (n > 1)
        out[static_cast<int>(Difficulty::Veteran)] = Number(GetItem(list, 1));
    if (n > 2)
        out[static_cast<int>(Difficulty::Stalker)] = Number(GetItem(list, 2));
    if (n > 3)
        out[static_cast<int>(Difficulty::Novice)] = Number(GetItem(list, 3));
    return out;
}

void Normalize(float v[3])
{
    const float l = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    if (l > kEps)
        for (int i = 0; i < 3; ++i)
            v[i] /= l;
}

float Dot(const float a[3], const float b[3]) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

float Distance(const float a[3], const float b[3])
{
    const float d[3] = {a[0] - b[0], a[1] - b[1], a[2] - b[2]};
    return std::sqrt(Dot(d, d));
}

/** Fvector::generate_orthonormal_basis. */
void OrthonormalBasis(const float dir[3], float up[3], float right[3])
{
    float fInvLength;
    if (std::fabs(dir[0]) >= std::fabs(dir[1]))
    {
        fInvLength = 1.0f / std::sqrt(dir[0] * dir[0] + dir[2] * dir[2]);
        up[0] = -dir[2] * fInvLength;
        up[1] = 0.0f;
        up[2] = dir[0] * fInvLength;
    }
    else
    {
        fInvLength = 1.0f / std::sqrt(dir[1] * dir[1] + dir[2] * dir[2]);
        up[0] = 0.0f;
        up[1] = dir[2] * fInvLength;
        up[2] = -dir[1] * fInvLength;
    }
    right[0] = dir[1] * up[2] - dir[2] * up[1];
    right[1] = dir[2] * up[0] - dir[0] * up[2];
    right[2] = dir[0] * up[1] - dir[1] * up[0];
}

/** _nrand: a normally spread number (WeaponFire.cpp). */
float NormalRandom(float sigma)
{
    if (sigma == 0.0f)
        return 0.0f;
    constexpr float kOneOverSigmaExp = 1.0f / 0.7975f;
    float y;
    do
    {
        y = -std::log(std::max(RandomFloat(0.0f, 1.0f), 1e-12f));
    } while (RandomFloat(0.0f, 1.0f) > std::exp(-(y - 1.0f) * (y - 1.0f) * 0.5f));
    return (RandomInt(2) ? 1.0f : -1.0f) * y * sigma * kOneOverSigmaExp;
}

/** The cartridges read so far, per ini (CCartridge::Load is per item; the parameters don't change). */
struct CartridgeCache
{
    std::mutex lock;
    std::map<std::pair<const Ini*, std::string>, std::unique_ptr<CartridgeParams>> map;
};
CartridgeCache& Cartridges()
{
    static CartridgeCache c;
    return c;
}

const CartridgeParams* CartridgeOf(const Ini& ini, const std::string& section)
{
    CartridgeCache& c = Cartridges();
    std::lock_guard<std::mutex> g(c.lock);
    auto& slot = c.map[{&ini, section}];
    if (!slot)
    {
        slot = std::make_unique<CartridgeParams>();
        slot->Load(ini, section, ReadFloat(ini, "bullet_manager", "air_resistance_k", 1.0f));
    }
    return slot.get();
}
} // namespace

// --- Parameters ----------------------------------------------------------------------------------

void CartridgeParams::Load(const Ini& ini, const std::string& s, float defaultAirRes)
{
    section = s;
    kDist = ReadFloat(ini, s, "k_dist", 1.0f);
    kDisp = ReadFloat(ini, s, "k_disp", 1.0f);
    kHit = ReadFloat(ini, s, "k_hit", 1.0f);
    kImpulse = ReadFloat(ini, s, "k_impulse", 1.0f);
    // Clear Sky on: k_ap; Shadow of Chernobyl: k_pierce (k_ap when there is one).
    kAP = ReadFloat(ini, s, "k_ap", 0.0f);
    kPierce = ReadFloat(ini, s, "k_pierce", 1.0f);
    tracerColor = static_cast<int>(ReadFloat(ini, s, "tracer_color_ID", 0.0f));
    kAirRes = ReadFloat(ini, s, "k_air_resistance", defaultAirRes);
    tracer = ReadBool(ini, s, "tracer", false);
    buckShot = std::max(1, static_cast<int>(ReadFloat(ini, s, "buck_shot", 1.0f)));
    impair = ReadFloat(ini, s, "impair", 1.0f);
    wallmarkSize = ReadFloat(ini, s, "wm_size", 0.05f);
    ricochet = ReadBool(ini, s, "allow_ricochet", true);
    magneticBeam = ReadBool(ini, s, "magnetic_beam_shot", false);
    fourToOneTracer = ReadBool(ini, s, "4to1_tracer", false);
    explosive = ReadBool(ini, s, "explosive", false);
}

void BallisticsConfig::Load(const Ini& ini, const std::string& s)
{
    gravity = ReadFloat(ini, s, "gravity_const", gravity);
    airResistanceK = ReadFloat(ini, s, "air_resistance_k", airResistanceK);
    minBulletSpeed = ReadFloat(ini, s, "min_bullet_speed", minBulletSpeed);
    collisionEnergyMin = ReadFloat(ini, s, "collision_energy_min", collisionEnergyMin);
    collisionEnergyMax = ReadFloat(ini, s, "collision_energy_max", collisionEnergyMax);
    hitProbabilityMaxDist = ReadFloat(ini, s, "hit_probability_max_dist", hitProbabilityMaxDist);
    tracerWidth = ReadFloat(ini, s, "tracer_width", tracerWidth);
    tracerLengthMax = ReadFloat(ini, s, "tracer_length_max", tracerLengthMax);
    tracerLengthMin = ReadFloat(ini, s, "tracer_length_min", tracerLengthMin);
    timeFactor = ReadFloat(ini, s, "bullet_velocity_time_factor", timeFactor);
}

const WeaponParams* WeaponParams::Get(const Ini& ini, const std::string& section)
{
    static std::mutex lock;
    static std::map<std::pair<const Ini*, std::string>, std::unique_ptr<WeaponParams>> cache;
    std::lock_guard<std::mutex> g(lock);
    auto it = cache.find({&ini, section});
    if (it != cache.end())
        return it->second.get();
    std::unique_ptr<WeaponParams> p;
    if (ini.SectionExist(section) && ini.LineExist(section, "rpm"))
    {
        p = std::make_unique<WeaponParams>();
        p->Load(ini, section);
    }
    const WeaponParams* result = p.get();
    cache[{&ini, section}] = std::move(p);
    return result;
}

void WeaponParams::Load(const Ini& ini, const std::string& s)
{
    section = s;
    if (const std::string* c = Read(ini, s, "class"))
        className = *c;
    if (const std::string* h = Read(ini, s, "hud"))
        hudSection = *h;
    knife = className == "WP_KNIFE";
    shotgun = className == "WP_BM16" || className == "WP_SHOTG" || className == "WP_ASHTG";
    magazined = !knife;

    // CShootingObject::Load
    const float rpm = std::max(ReadFloat(ini, s, "rpm", 600.0f), 1.0f);
    oneShotTime = 60.0f / rpm;
    modeShotTime = 60.0f / std::max(ReadFloat(ini, s, "rpm_mode_2", rpm), 1.0f);
    cycleDown = ReadBool(ini, s, "cycle_down", false);
    fireDispersionBase = Deg(ReadFloat(ini, s, "fire_dispersion_base", 0.0f));
    if (const std::string* hp = Read(ini, s, "hit_power"))
        hitPower = HitPowers(*hp);
    hitPowerCritical = hitPower;
    if (const std::string* hpc = Read(ini, s, "hit_power_critical"))
        hitPowerCritical = HitPowers(*hpc);
    hitImpulse = ReadFloat(ini, s, "hit_impulse", 0.0f);
    if (const std::string* ht = Read(ini, s, "hit_type"))
        hitType = HitTypeFromName(*ht);
    else
        hitType = knife ? HitType::Wound : HitType::FireWound;
    fireDistance = ReadFloat(ini, s, "fire_distance", fireDistance);
    bulletSpeed = ReadFloat(ini, s, "bullet_speed", bulletSpeed);
    useAimBullet = ReadBool(ini, s, "use_aim_bullet", false);
    timeToAim = ReadFloat(ini, s, "time_to_aim", 0.0f);
    airResistanceFactor = ReadFloat(ini, s, "air_resistance_factor", 1.0f);
    flameParticles = Read(ini, s, "flame_particles") ? *Read(ini, s, "flame_particles") : std::string();
    smokeParticles = Read(ini, s, "smoke_particles") ? *Read(ini, s, "smoke_particles") : std::string();
    shellParticles = Read(ini, s, "shell_particles") ? *Read(ini, s, "shell_particles") : std::string();
    shotParticles = Read(ini, s, "shot_particles") ? *Read(ini, s, "shot_particles") : std::string();
    ReadVec3(ini, s, "fire_point", firePoint);
    ReadVec3(ini, s, "shell_point", shellPoint);
    lightEnabled = !ReadBool(ini, s, "light_disabled", false);
    ReadVec3(ini, s, "light_color", lightColor);
    lightRange = ReadFloat(ini, s, "light_range", lightRange);
    lightVarColor = ReadFloat(ini, s, "light_var_color", 0.0f);
    lightVarRange = ReadFloat(ini, s, "light_var_range", 0.0f);
    lightTime = ReadFloat(ini, s, "light_time", lightTime);

    // CWeapon::Load
    magSize = static_cast<int>(ReadFloat(ini, s, "ammo_mag_size", 0.0f));
    if (const std::string* ammo = Read(ini, s, "ammo_class"))
        for (uint32_t i = 0, n = ItemCount(*ammo); i < n; ++i)
            ammoClasses.push_back(GetItem(*ammo, i));
    conditionDispersionFactor = ReadFloat(ini, s, "fire_dispersion_condition_factor", 0.0f);
    if (ini.LineExist(s, "misfire_start_condition") || ini.LineExist(s, "misfire_end_condition") || ini.LineExist(s, "misfire_start_prob") ||
        ini.LineExist(s, "misfire_end_prob"))
    {
        misfireStartCondition = ReadFloat(ini, s, "misfire_start_condition", 0.0f);
        misfireEndCondition = ReadFloat(ini, s, "misfire_end_condition", 0.0f);
        misfireStartProbability = ReadFloat(ini, s, "misfire_start_prob", 0.0f);
        misfireEndProbability = ReadFloat(ini, s, "misfire_end_prob", 0.0f);
    }
    else
    {
        misfireOldFormula = true;
        misfireProbability = ReadFloat(ini, s, "misfire_probability", 0.0f);
        misfireConditionK = ReadFloat(ini, s, "misfire_condition_k", 1.0f);
        misfireStartCondition = 0.95f;
        misfireEndCondition = 0.0f;
        misfireStartProbability = misfireProbability;
        misfireEndProbability = (misfireProbability + misfireConditionK) * 0.25f;
    }
    conditionShotDec = ReadFloat(ini, s, "condition_shot_dec", 0.0f);
    conditionQueueShotDec = ReadFloat(ini, s, "condition_queue_shot_dec", conditionShotDec);
    zoomEnabled = ReadBool(ini, s, "zoom_enabled", false);
    zoomRotateTime = ReadFloat(ini, s, "zoom_rotate_time", zoomRotateTime);
    scopeZoomFactor = ReadFloat(ini, s, "scope_zoom_factor", 0.0f);
    ironsightZoomFactor = ReadFloat(ini, s, "ironsight_zoom_factor", 50.0f);
    scopeStatus = static_cast<int>(ReadFloat(ini, s, "scope_status", 0.0f));
    // CWeapon::Load / CWeaponMagazined::InitAddons: a built-in scope's picture is the weapon's
    // own; an attachable one's picture and zoom are the addon item's (the scopes of scopes_sect
    // in Call of Pripyat, else the weapon's scope_name).
    scopes.clear();
    if (scopeStatus == 1)
    {
        Scope own;
        if (const std::string* t = Read(ini, s, "scope_texture"))
            own.texture = *t;
        own.zoomFactor = scopeZoomFactor;
        scopes.push_back(std::move(own));
    }
    else if (scopeStatus == 2)
    {
        std::vector<std::string> items;
        if (const std::string* list = Read(ini, s, "scopes_sect"))
        {
            std::size_t at = 0;
            while (at <= list->size())
            {
                std::size_t end = list->find(',', at);
                if (end == std::string::npos)
                    end = list->size();
                std::string part = list->substr(at, end - at);
                part.erase(0, part.find_first_not_of(" \t"));
                part.erase(part.find_last_not_of(" \t") + 1);
                if (!part.empty())
                    if (const std::string* name = Read(ini, part.c_str(), "scope_name"))
                        items.push_back(*name);
                at = end + 1;
            }
        }
        else if (const std::string* name = Read(ini, s, "scope_name"))
            items.push_back(*name);
        for (const std::string& item : items)
        {
            Scope addon;
            addon.item = item;
            if (const std::string* t = Read(ini, item.c_str(), "scope_texture"))
                addon.texture = *t;
            addon.zoomFactor = ReadFloat(ini, item.c_str(), "scope_zoom_factor", 0.0f);
            scopes.push_back(std::move(addon));
        }
    }
    hasTracers = ReadBool(ini, s, "tracers", true);
    crosshairInertion = ReadFloat(ini, s, "crosshair_inertion", 5.91f);
    pdmBase = ReadFloat(ini, s, "PDM_disp_base", 1.0f);
    pdmVel = ReadFloat(ini, s, "PDM_disp_vel_factor", 1.0f);
    pdmAccel = ReadFloat(ini, s, "PDM_disp_accel_factor", 1.0f);
    pdmCrouch = ReadFloat(ini, s, "PDM_disp_crouch", 1.0f);
    pdmCrouchNoAcc = ReadFloat(ini, s, "PDM_disp_crouch_no_acc", 1.0f);
    for (int d = 0; d < 4; ++d)
        hitProbability[static_cast<std::size_t>(d)] =
            ReadFloat(ini, s, (std::string("hit_probability_") + DifficultyName(static_cast<Difficulty>(d))).c_str(), 1.0f);

    // Recoil (CWeapon::Load and LoadFireParams)
    CameraRecoil& r = recoil;
    r.returnMode = ReadFloat(ini, s, "cam_return", 1.0f) == 1.0f;
    r.stopReturn = ReadFloat(ini, s, "cam_return_stop", 0.0f) == 1.0f;
    r.relaxSpeed = std::max(std::fabs(Deg(ReadFloat(ini, s, "cam_relax_speed", 0.0f))), 1e-4f);
    r.relaxSpeedAi = ini.LineExist(s, "cam_relax_speed_ai") ? std::max(std::fabs(Deg(ReadFloat(ini, s, "cam_relax_speed_ai", 0.0f))), 1e-4f) : r.relaxSpeed;
    r.maxAngleVert = std::max(std::fabs(Deg(ReadFloat(ini, s, "cam_max_angle", 0.0f))), kEps);
    r.maxAngleHorz = std::max(std::fabs(Deg(ReadFloat(ini, s, "cam_max_angle_horz", 0.0f))), kEps);
    r.stepAngleHorz = Deg(ReadFloat(ini, s, "cam_step_angle_horz", 0.0f));
    r.dispersionFrac = std::fabs(ReadFloat(ini, s, "cam_dispersion_frac", 0.7f));
    r.dispersion = Deg(ReadFloat(ini, s, "cam_dispersion", 0.0f));
    r.dispersionInc = Deg(ReadFloat(ini, s, "cam_dispersion_inc", 0.0f));
    zoomRecoil = r;
    auto zoomDeg = [&](const char* line, float& v, bool absolute) {
        if (const std::string* t = Read(ini, s, line))
            v = absolute ? std::max(std::fabs(Deg(Number(*t))), kEps) : Deg(Number(*t));
    };
    zoomDeg("zoom_cam_relax_speed", zoomRecoil.relaxSpeed, true);
    zoomDeg("zoom_cam_relax_speed_ai", zoomRecoil.relaxSpeedAi, true);
    zoomDeg("zoom_cam_max_angle", zoomRecoil.maxAngleVert, true);
    zoomDeg("zoom_cam_max_angle_horz", zoomRecoil.maxAngleHorz, true);
    zoomDeg("zoom_cam_step_angle_horz", zoomRecoil.stepAngleHorz, false);
    if (const std::string* t = Read(ini, s, "zoom_cam_dispersion_frac"))
        zoomRecoil.dispersionFrac = std::fabs(Number(*t));
    zoomDeg("zoom_cam_dispersion", zoomRecoil.dispersion, false);
    zoomDeg("zoom_cam_dispersion_inc", zoomRecoil.dispersionInc, false);

    // CWeaponMagazined::Load
    baseDispersionedBullets = static_cast<int>(ReadFloat(ini, s, "base_dispersioned_bullets_count", 0.0f));
    if (const std::string* modes = Read(ini, s, "fire_modes"))
        for (uint32_t i = 0, n = ItemCount(*modes); i < n; ++i)
            fireModes.push_back(std::atoi(GetItem(*modes, i).c_str()));
    preferredFireMode = static_cast<int>(ReadFloat(ini, s, "preffered_fire_mode", -1.0f));

    // CWeaponKnife::Load
    if (knife)
    {
        hitPower2 = hitPower;
        if (const std::string* hp2 = Read(ini, s, "hit_power_2"))
            hitPower2 = HitPowers(*hp2);
        hitImpulse2 = ReadFloat(ini, s, "hit_impulse_2", hitImpulse);
        if (const std::string* ht2 = Read(ini, s, "hit_type_2"))
            hitType2 = HitTypeFromName(*ht2);
        auto either = [&](const char* a, const char* b) { return ReadFloat(ini, s, a, ReadFloat(ini, s, b, 0.0f)); };
        splash1Dist = either("splash1_dist", "spash1_dist");
        splash2Dist = either("splash2_dist", "spash2_dist");
        splash1Radius = either("splash1_radius", "spash1_radius");
        splash2Radius = either("splash2_radius", "spash2_radius");
    }

    // Sounds: "file[, volume[, delay]]".
    if (const Ini::Section* sec = ini.FindSection(s))
        for (const Ini::Item& line : sec->data)
            if (line.hasValue && line.name.rfind("snd_", 0) == 0)
            {
                WeaponSound snd;
                snd.file = GetItem(line.value, 0);
                if (ItemCount(line.value) > 1)
                    snd.volume = Number(GetItem(line.value, 1));
                if (ItemCount(line.value) > 2)
                    snd.delay = Number(GetItem(line.value, 2));
                if (!snd.file.empty())
                    sounds[line.name] = snd;
            }
}

const WeaponSound* WeaponParams::Sound(const std::string& name) const
{
    auto it = sounds.find(name);
    return it == sounds.end() ? nullptr : &it->second;
}

const WeaponParams::Scope* WeaponParams::AttachedScope(std::uint8_t addons) const
{
    if (scopes.empty())
        return nullptr;
    if (scopeStatus == 1 || (scopeStatus == 2 && (addons & 1u) != 0))
        return &scopes.front(); // (X-Ray keeps which of scopes_sect is on; the item has only the flag)
    return nullptr;
}

float WeaponParams::ZoomFov(std::uint8_t addons) const
{
    const Scope* scope = AttachedScope(addons);
    const float factor = scope && scope->zoomFactor > 0.0f ? scope->zoomFactor : scopeZoomFactor > 0.0f ? scopeZoomFactor : ironsightZoomFactor;
    return factor * 0.75f;
}

float WeaponParams::MisfireProbability(float condition) const
{
    float mis;
    if (misfireOldFormula)
        mis = misfireProbability + std::pow(1.0f - condition, 3.0f) * misfireConditionK;
    else
    {
        if (condition > misfireStartCondition)
            return 0.0f;
        if (condition < misfireEndCondition)
            return misfireEndProbability;
        const float span = misfireStartCondition == misfireEndCondition ? misfireStartCondition : misfireStartCondition - misfireEndCondition;
        mis = misfireStartProbability + (misfireStartCondition - condition) * (misfireEndProbability - misfireStartProbability) / span;
    }
    return std::clamp(mis, 0.0f, 0.99f);
}

void ActorAccuracyParams::Load(const Ini& ini, const std::string& s)
{
    dispBase = Deg(ReadFloat(ini, s, "disp_base", 0.0f));
    dispAim = Deg(ReadFloat(ini, s, "disp_aim", 0.0f));
    dispVelFactor = ReadFloat(ini, s, "disp_vel_factor", 0.0f);
    dispAccelFactor = ReadFloat(ini, s, "disp_accel_factor", 0.0f);
    dispCrouchFactor = ReadFloat(ini, s, "disp_crouch_factor", 0.0f);
    dispCrouchNoAccelFactor = ReadFloat(ini, s, "disp_crouch_no_acc_factor", 0.0f);
}

float ActorAccuracy(const ActorAccuracyParams& a, const WeaponParams* w, const ShooterState& state)
{
    constexpr float kVelMax = 10.0f, kVelAMax = 10.0f;
    if (state.aiming)
        return a.dispAim;
    float d = a.dispBase * (w ? w->pdmBase : 1.0f);
    const float vel = w ? w->pdmVel : 1.0f;
    d *= 1.0f + (state.angularVelocity / kVelAMax) * a.dispVelFactor * vel;
    d *= 1.0f + (state.velocity / kVelMax) * a.dispVelFactor * vel;
    if (state.accelerated || !state.crouch)
        d *= 1.0f + a.dispAccelFactor * (w ? w->pdmAccel : 1.0f);
    if (state.crouch)
    {
        d *= 1.0f + a.dispCrouchFactor * (w ? w->pdmCrouch : 1.0f);
        if (!state.accelerated)
            d *= 1.0f + a.dispCrouchNoAccelFactor * (w ? w->pdmCrouchNoAcc : 1.0f);
    }
    return std::max(d, 0.0f);
}

void RandomDirection(const float src[3], float dispersion, float out[3])
{
    const float sigma = dispersion / 3.0f;
    const float alpha = std::clamp(NormalRandom(sigma), -dispersion, dispersion);
    const float theta = RandomFloat(0.0f, kPi);
    const float r = std::tan(alpha);
    float u[3], v[3];
    OrthonormalBasis(src, u, v);
    const float su = r * std::sin(theta), sv = r * std::cos(theta);
    for (int i = 0; i < 3; ++i)
        out[i] = src[i] + u[i] * su + v[i] * sv;
    Normalize(out);
}

// --- ShotRecoil ----------------------------------------------------------------------------------

void ShotRecoil::Initialize(const CameraRecoil& r)
{
    recoil = r;
    Reset();
}

void ShotRecoil::Reset()
{
    angleVert = angleHorz = prevVert = prevHorz = deltaVert = deltaHorz = 0.0f;
    singleShot = false;
    active = false;
    shotEnd = true;
}

void ShotRecoil::Shot(int shotNumber, bool single)
{
    const int n = shotNumber - 1;
    if (n <= 0)
        Reset(); // a new queue climbs from here (the view keeps where earlier shots took it)
    singleShot = single;
    const float angle = recoil.dispersion + recoil.dispersionInc * static_cast<float>(std::max(n, 0));
    angleVert += angle * (recoil.dispersionFrac + RandomFloat(-1.0f, 1.0f) * (1.0f - recoil.dispersionFrac));
    angleVert = std::clamp(angleVert, -recoil.maxAngleVert, recoil.maxAngleVert);
    if (std::fabs(angleVert - recoil.maxAngleVert) < kEps)
        angleVert *= RandomFloat(0.96f, 1.04f);
    angleHorz += (angleVert / recoil.maxAngleVert) * RandomFloat(-1.0f, 1.0f) * recoil.stepAngleHorz;
    angleHorz = std::clamp(angleHorz, -recoil.maxAngleHorz, recoil.maxAngleHorz);
    active = true;
    shotEnd = false;
}

void ShotRecoil::Update(float dt, bool shooting)
{
    if (!shooting)
        shotEnd = true;
    if (active && recoil.returnMode)
    {
        // Relax: back to where the view was, horizontally in the same time as vertically.
        const float timeToRelax = std::fabs(angleVert) / recoil.relaxSpeed;
        const float relaxHorz = timeToRelax < kEps ? 0.0f : std::fabs(angleHorz) / timeToRelax;
        angleHorz += (angleHorz >= 0.0f ? -1.0f : 1.0f) * relaxHorz * dt;
        if (angleVert >= 0.0f)
        {
            angleVert -= recoil.relaxSpeed * dt;
            if (angleVert < 0.0f)
            {
                angleVert = 0.0f;
                active = false;
            }
        }
        else
        {
            angleVert += recoil.relaxSpeed * dt;
            if (angleVert > 0.0f)
            {
                angleVert = 0.0f;
                active = false;
            }
        }
    }
    if (!recoil.returnMode && shotEnd && !singleShot)
        active = false; // the view stays where the recoil took it
    deltaVert = angleVert - prevVert;
    deltaHorz = angleHorz - prevHorz;
    prevVert = angleVert;
    prevHorz = angleHorz;
}

// --- Weapon --------------------------------------------------------------------------------------

void Weapon::Bind(Item* newItem, const WeaponParams* newParams, const ItemCatalogue* newCatalogue)
{
    if (newItem == item && newParams == params)
        return;
    item = newItem;
    params = newParams;
    catalogue = newCatalogue;
    state = State::Idle;
    triggerDown = trigger2Down = singleShotPending = stoppedAfterQueue = zoomed = false;
    shotNum = 0;
    shotTimer = 0.0f;
    knifeStrikeIn = -1.0f;
    fireModeIndex = 0;
    queueSize = -1;
    if (params)
    {
        if (!params->fireModes.empty())
        {
            // m_iCurFireMode = ModesCount - 1, unless a preferred mode is set.
            fireModeIndex = static_cast<int>(params->fireModes.size()) - 1;
            if (params->preferredFireMode >= 0)
                for (std::size_t i = 0; i < params->fireModes.size(); ++i)
                    if (params->fireModes[i] == params->preferredFireMode)
                        fireModeIndex = static_cast<int>(i);
            queueSize = params->fireModes[static_cast<std::size_t>(fireModeIndex)];
        }
        else
            queueSize = params->knife ? 1 : -1;
        recoil.Initialize(params->recoil);
    }
}

int Weapon::FireMode() const { return queueSize; }

bool Weapon::NextFireMode()
{
    if (!params || params->fireModes.size() < 2 || state != State::Idle)
        return false;
    fireModeIndex = (fireModeIndex + 1) % static_cast<int>(params->fireModes.size());
    queueSize = params->fireModes[static_cast<std::size_t>(fireModeIndex)];
    return true;
}

bool Weapon::PrevFireMode()
{
    if (!params || params->fireModes.size() < 2 || state != State::Idle)
        return false;
    const int n = static_cast<int>(params->fireModes.size());
    fireModeIndex = (fireModeIndex - 1 + n) % n;
    queueSize = params->fireModes[static_cast<std::size_t>(fireModeIndex)];
    return true;
}

void Weapon::SetTrigger(bool down)
{
    if (down && !triggerDown)
    {
        // FireStart: a fresh queue.
        singleShotPending = true;
        stoppedAfterQueue = false;
    }
    if (!down)
        stoppedAfterQueue = false;
    triggerDown = down;
}

void Weapon::SetTrigger2(bool down)
{
    if (down && !trigger2Down)
        singleShotPending = true;
    trigger2Down = down;
}

const CartridgeParams* Weapon::Cartridge() const
{
    if (!params || !item || params->ammoClasses.empty() || !catalogue || !catalogue->GetIni())
        return nullptr;
    const int type = std::clamp(item->ammoType, 0, static_cast<int>(params->ammoClasses.size()) - 1);
    return CartridgeOf(*catalogue->GetIni(), params->ammoClasses[static_cast<std::size_t>(type)]);
}

float Weapon::FireDispersion(float ownerAccuracy) const
{
    if (!params)
        return ownerAccuracy;
    const CartridgeParams* c = Cartridge();
    const float k = c ? c->kDisp : 1.0f;
    const float condition = item ? item->condition : 1.0f;
    return params->fireDispersionBase * k * params->ConditionDispersionFactor(condition) + ownerAccuracy;
}

void Weapon::UpdateDispersion(float dt, float target)
{
    // CFireDispertionController: the crosshair moves to the new spread at the weapon's inertia.
    if (std::fabs(target - dispEnd) > 1e-5f)
    {
        dispStart = dispStart == 0.0f ? target : currentDisp;
        dispEnd = target;
        dispTime = 0.0f;
        dispDuration = (params ? params->crosshairInertion : 5.91f) * std::fabs(dispEnd - dispStart);
    }
    dispTime += dt;
    if (dispDuration <= 0.0f || dispTime >= dispDuration)
        currentDisp = dispEnd;
    else
        currentDisp = dispStart + (dispEnd - dispStart) * (dispTime / dispDuration);
}

void Weapon::FireOne(const FireContext& ctx, const float origin[3], const float dir[3], Frame& frame, HitType type, float power, float impulse,
    float distance)
{
    const CartridgeParams* c = params->knife ? nullptr : Cartridge();
    const float dispersion = params->knife ? 0.0f : currentDisp;
    const int pellets = c ? c->buckShot : 1;
    // FireBullet: the aim bullet (the first after a pause, for weapons that have one).
    const bool aimBullet = params->useAimBullet && (lastShotTime < -999.0f || ctx.time - lastShotTime >= params->timeToAim);
    lastShotTime = ctx.time;
    for (int p = 0; p < pellets; ++p)
    {
        Shot s;
        for (int i = 0; i < 3; ++i)
            s.origin[i] = origin[i];
        RandomDirection(dir, dispersion, s.direction);
        s.speed = params->bulletSpeed;
        s.power = power * (c ? c->kHit : 1.0f);
        s.impulse = impulse * (c ? c->kImpulse : 1.0f);
        s.maxDistance = distance * (c ? c->kDist : 1.0f);
        s.armorPiercing = c ? c->kAP : 1e-4f;
        s.pierce = c ? c->kPierce : 1.0f;
        s.airResistance = (c ? c->kAirRes : 1.0f) * params->airResistanceFactor;
        s.type = type;
        s.tracer = c && c->tracer && params->hasTracers && (!c->fourToOneTracer || shotNum % 5 == 0);
        s.ricochet = c ? c->ricochet : false;
        s.explosive = c && c->explosive;
        s.magneticBeam = c && c->magneticBeam;
        s.aimBullet = aimBullet;
        s.wallmarkSize = c ? c->wallmarkSize : 0.05f;
        s.tracerColor = c ? c->tracerColor : 0;
        s.shotNumber = shotNum;
        s.who = ctx.who;
        s.weapon = ctx.weaponId;
        frame.shots.push_back(s);
    }
    // ChangeCondition(-deterioration * impair): queue shots wear the weapon a little more.
    if (item && !params->knife)
    {
        const float dec = shotNum > 1 ? params->conditionQueueShotDec : params->conditionShotDec;
        item->condition = std::clamp(item->condition - dec * (c ? c->impair : 1.0f), 0.0f, 1.0f);
    }
    frame.shotSound = true;
    ++frame.shotCount;
}

Weapon::Frame Weapon::Update(float dt, const FireContext& ctx)
{
    Frame frame;
    if (!params || !item)
        return frame;

    UpdateDispersion(dt, FireDispersion(ctx.ownerAccuracy));
    recoil.SetParams(zoomed ? params->zoomRecoil : params->recoil);

    const int difficulty = static_cast<int>(ctx.actor ? ctx.difficulty : Difficulty::Master);

    // The knife: an attack is a swing; its blow lands a little after it starts.
    if (params->knife)
    {
        if (knifeStrikeIn >= 0.0f)
        {
            knifeStrikeIn -= dt;
            if (knifeStrikeIn < 0.0f)
            {
                ++shotNum;
                const bool second = knifeSecond;
                FireOne(ctx, ctx.origin, ctx.direction, frame, second ? params->hitType2 : params->hitType,
                    second ? params->hitPower2[static_cast<std::size_t>(difficulty)] : params->hitPower[static_cast<std::size_t>(difficulty)],
                    second ? params->hitImpulse2 : params->hitImpulse, params->fireDistance);
                state = State::Idle;
            }
            return frame;
        }
        shotTimer -= dt;
        if (ctx.ready && shotTimer <= 0.0f && (triggerDown || trigger2Down || singleShotPending))
        {
            knifeSecond = trigger2Down && !triggerDown;
            state = knifeSecond ? State::Fire2 : State::Fire;
            knifeStrikeIn = 0.2f;
            shotTimer = params->oneShotTime;
            singleShotPending = false;
            frame.swing = true;
            frame.swingSecond = knifeSecond;
        }
        return frame;
    }

    if (shotTimer > 0.0f)
        shotTimer -= dt;
    const bool firing = (triggerDown || singleShotPending) && !stoppedAfterQueue;

    if (state == State::Misfire)
    {
        if (triggerDown && singleShotPending)
        {
            frame.emptyClick = true; // a jammed weapon clicks
            singleShotPending = false;
        }
        recoil.Update(dt, false);
        return frame;
    }

    if (!firing || !ctx.ready)
    {
        if (state == State::Fire && shotTimer <= 0.0f)
        {
            // StopShooting: the queue is over.
            state = State::Idle;
            shotNum = 0;
        }
        singleShotPending = singleShotPending && ctx.ready;
        recoil.Update(dt, false);
        return frame;
    }

    if (item->ammo <= 0)
    {
        // OnMagazineEmpty: idle, a click; and a reload if there's ammo for it.
        if (singleShotPending)
        {
            frame.emptyClick = true;
            frame.wantReload = true;
            singleShotPending = false;
        }
        state = State::Idle;
        shotNum = 0;
        recoil.Update(dt, false);
        return frame;
    }

    if (state != State::Fire)
    {
        state = State::Fire;
        shotNum = 0;
        for (int i = 0; i < 3; ++i)
        {
            startOrigin[i] = ctx.origin[i];
            startDir[i] = ctx.direction[i];
        }
    }

    // state_Fire: as many shots as the rate of fire allows this frame, up to the queue's size.
    while (item->ammo > 0 && shotTimer <= 0.0f && (queueSize < 0 || shotNum < queueSize))
    {
        if (RandomFloat(0.0f, 1.0f) < params->MisfireProbability(item->condition))
        {
            state = State::Misfire;
            frame.misfire = true;
            singleShotPending = false;
            shotNum = 0;
            recoil.Update(dt, false);
            return frame;
        }
        singleShotPending = false;
        const bool modeTwo = queueSize == 2 || (params->cycleDown && shotNum <= 1);
        shotTimer += modeTwo ? params->modeShotTime : params->oneShotTime;
        ++shotNum;
        // The first base_dispersioned_bullets_count shots go where the queue started.
        const bool fromStart = shotNum <= params->baseDispersionedBullets;
        FireOne(ctx, fromStart ? startOrigin : ctx.origin, fromStart ? startDir : ctx.direction, frame, params->hitType,
            params->hitPower[static_cast<std::size_t>(difficulty)], params->hitImpulse, params->fireDistance);
        recoil.Shot(shotNum, queueSize == 1);
        --item->ammo;
    }
    if (queueSize > 0 && shotNum >= queueSize)
        stoppedAfterQueue = true;
    if (item->ammo <= 0)
    {
        frame.magazineEmpty = true;
        frame.wantReload = true;
    }
    if (shotTimer < 0.0f)
        shotTimer = 0.0f;
    recoil.Update(dt, true);
    return frame;
}

// --- Bullet --------------------------------------------------------------------------------------

Bullet::Bullet(const Shot& s, const BallisticsConfig& c) : shot(s), config(c)
{
    for (int i = 0; i < 3; ++i)
    {
        position[i] = startPosition[i] = s.origin[i];
        direction[i] = s.direction[i];
    }
    Normalize(direction);
    speed = maxSpeed = std::max(s.speed, 1e-3f);
    for (int i = 0; i < 3; ++i)
        startVelocity[i] = direction[i] * speed;
    power = s.power;
    impulse = s.impulse;
    armorPiercing = s.armorPiercing;
    // A single-player game flies every bullet with [bullet_manager]'s air resistance (CBulletManager::process_bullet).
    airResistance = config.airResistanceK;
    ricochetAllowed = s.ricochet;
}

void Bullet::TrajectoryPosition(float t, float out[3]) const
{
    // trajectory_position: a parabola slowed by the air until the air has taken the speed, then a fall.
    const float g[3] = {0.0f, -config.gravity, 0.0f};
    const float ar = airResistance;
    const float* p0 = startPosition;
    const float* v0 = startVelocity;
    auto parabolic = [&](float seconds, float o[3]) {
        const float h = seconds * seconds * 0.5f;
        for (int i = 0; i < 3; ++i)
            o[i] = p0[i] + v0[i] * seconds - v0[i] * ar * h + g[i] * h;
    };
    const float parabolicTime = ar > 0.0f ? std::max(0.0f, 1.0f / ar - kAirResistanceEpsilon) : 1e9f;
    const float fallTime = t - parabolicTime;
    if (fallTime < 0.0f)
    {
        if (v0[0] * v0[0] + v0[2] * v0[2] > kEps)
        {
            parabolic(t, out);
            return;
        }
        for (int i = 0; i < 3; ++i)
            out[i] = p0[i] + v0[i] * t + g[i] * t * t * 0.5f;
        return;
    }
    float pp[3];
    parabolic(parabolicTime, pp);
    for (int i = 0; i < 3; ++i)
    {
        const float pv = v0[i] * std::max(0.0f, 1.0f - ar * parabolicTime) + g[i] * parabolicTime;
        out[i] = pp[i] + pv * fallTime + g[i] * fallTime * fallTime * 0.5f;
    }
}

bool Bullet::Advance(float dt, float from[3], float to[3])
{
    for (int i = 0; i < 3; ++i)
        from[i] = to[i] = position[i];
    if (done)
        return false;
    const float t1 = time + dt * config.timeFactor;
    float next[3];
    TrajectoryPosition(t1, next);
    float step = Distance(position, next);
    const float maxDist = shot.maxDistance;
    if (flyDistance + step >= maxDist)
    {
        // The rest of the range only (try_update_bullet stops at max_dist).
        const float left = std::max(0.0f, maxDist - flyDistance);
        if (step > kEps)
            for (int i = 0; i < 3; ++i)
                next[i] = position[i] + (next[i] - position[i]) * (left / step);
        step = left;
        done = true;
    }
    // trajectory_velocity at the end of the stretch: the speed (and the power) the air has left.
    const float g[3] = {0.0f, -config.gravity, 0.0f};
    const float ar = airResistance;
    const float parabolicTime = ar > 0.0f ? std::max(0.0f, 2.0f / ar - kAirResistanceEpsilon) : 1e9f;
    float vel[3];
    if (t1 < parabolicTime)
        for (int i = 0; i < 3; ++i)
            vel[i] = startVelocity[i] * std::max(0.0f, 1.0f - ar * t1) + g[i] * t1;
    else
        for (int i = 0; i < 3; ++i)
            vel[i] = startVelocity[i] * std::max(0.0f, 1.0f - ar * parabolicTime) + g[i] * parabolicTime + g[i] * (t1 - parabolicTime);
    speed = std::sqrt(Dot(vel, vel));
    flyDistance += step;
    for (int i = 0; i < 3; ++i)
    {
        to[i] = next[i];
        position[i] = next[i];
        direction[i] = vel[i];
    }
    Normalize(direction);
    time = t1;
    if (speed < std::max(config.minBulletSpeed, 1.0f))
        done = true;
    return step > 0.0f || !done;
}

void Bullet::Restart(const float from[3])
{
    for (int i = 0; i < 3; ++i)
    {
        startPosition[i] = position[i] = from[i];
        startVelocity[i] = direction[i] * speed;
    }
    time = 0.0f;
}

Bullet::Impact Bullet::HitSurface(const float point[3], const float normal[3], const GameMaterial* material)
{
    Impact r;
    // The part of the stretch it didn't fly (the front end stopped it at the point).
    const float back = Distance(position, point);
    flyDistance = std::max(0.0f, flyDistance - back);
    for (int i = 0; i < 3; ++i)
        position[i] = point[i];

    float n[3] = {normal[0], normal[1], normal[2]};
    Normalize(n);
    // Inside a material with density (Clear Sky on), the bullet slowed by the metres it went through.
    if (densityMode)
    {
        speed = std::max(0.0f, speed - Distance(densityStart, point) * density);
        densityMode = false;
    }
    if (Dot(n, direction) < 0.0f && material && material->densityFactor > 0.0f)
    {
        densityMode = true;
        density = material->densityFactor;
        for (int i = 0; i < 3; ++i)
            densityStart[i] = point[i];
    }

    const float oldSpeed = speed;
    const float speedFactor = speed / maxSpeed;
    r.power = power * speedFactor;

    const float mtlAp = material ? material->shootFactor : (config.shadowOfChernobyl ? 0.0f : 1.0f);
    float shootFactor = 0.0f;
    if (config.shadowOfChernobyl)
        shootFactor = mtlAp * shot.pierce; // how much gets through (the original game's firetrace)
    else if (armorPiercing > kEps && armorPiercing >= mtlAp)
        shootFactor = (armorPiercing - mtlAp) / armorPiercing;

    if (!config.shadowOfChernobyl && std::fabs(mtlAp) < kEps)
    {
        // Shot through freely (bushes).
        r.passed = true;
        Restart(point);
        return r;
    }
    if (shot.magneticBeam && shootFactor > kEps)
    {
        armorPiercing -= mtlAp * airResistance;
        r.pierced = true;
        Restart(point);
        return r;
    }

    // Ricochet: off at a shallow angle (a reflection with a little randomness).
    float reflect[3];
    const float d = Dot(direction, n);
    for (int i = 0; i < 3; ++i)
        reflect[i] = direction[i] - 2.0f * d * n[i];
    float target[3];
    RandomDirection(reflect, 10.0f * kPi / 180.0f, target);
    const float ricochetFactor = Dot(direction, target);
    const float f = RandomFloat(0.5f, 0.8f);
    const bool noRicochet = material && (material->flags & GameMaterial::NoRicochet);
    float speedScale;
    if (f < ricochetFactor && !noRicochet && ricochetAllowed)
    {
        ricochetAllowed = false;
        speedScale = std::clamp(1.0f - std::fabs(Dot(direction, n)) * config.collisionEnergyMin, 0.0f, config.collisionEnergyMax);
        for (int i = 0; i < 3; ++i)
            direction[i] = target[i];
        ricochetWas = true;
        r.ricochet = true;
    }
    else if (shootFactor < kEps)
    {
        speedScale = 0.0f; // stuck in it
        r.stopped = true;
    }
    else
    {
        // Through it, a little off course.
        speedScale = shootFactor;
        float off[3];
        RandomDirection(direction, 2.0f * kPi / 180.0f, off);
        for (int i = 0; i < 3; ++i)
        {
            direction[i] = off[i];
            position[i] += direction[i] * 1e-3f;
        }
        r.pierced = true;
    }
    speed *= speedScale;
    const float energyLost = oldSpeed > 0.0f ? 1.0f - speed / oldSpeed : 1.0f;
    r.impulse = impulse * speedFactor * energyLost;
    if (r.stopped || speed < std::max(config.minBulletSpeed, 1.0f))
    {
        done = true;
        r.stopped = true;
    }
    else
        Restart(position);
    return r;
}

Hit Bullet::MakeHit(const Impact& impact, const std::string& bone) const
{
    Hit h;
    h.type = shot.type;
    h.power = impact.power;
    h.impulse = impact.impulse;
    h.armorPiercing = armorPiercing;
    h.bone = bone;
    for (int i = 0; i < 3; ++i)
        h.direction[i] = direction[i];
    h.who = shot.who;
    h.weapon = shot.weapon;
    h.aimBullet = shot.aimBullet;
    return h;
}

bool Bullet::HitsActor(float actorHitProbability, float weaponHitProbability, float shooterFactor, float distanceToActor) const
{
    (void)actorHitProbability;
    // Level_bullet_manager_firetrace: the weapon's probability counts more the farther the bullet flew.
    const float flown = flyDistance + distanceToActor;
    const float distFactor = std::min(1.0f, flown / std::max(config.hitProbabilityMaxDist, 1e-3f));
    const float ahp = distFactor * weaponHitProbability + (1.0f - distFactor);
    return RandomFloat(0.0f, 1.0f) <= ahp * shooterFactor;
}
} // namespace noolith::game
