#include "NoolithData/Game/Anomaly.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

namespace noolith::game
{
namespace
{
constexpr float kSmallObjectRadius = 0.6f; // SMALL_OBJECT_RADIUS
constexpr float kEps = 0.00001f;            // EPS
constexpr float kEpsL = 0.001f;             // EPS_L
constexpr std::uint32_t kCampfireFade = 3000; // OVL_TIME
// What X-Ray does each frame (secondary hits, a mincer's hits and pulls, an ameba's hits) is scaled
// to a frame of a 60 fps game here, so it doesn't hit harder at a higher frame rate.
constexpr float kReferenceFrameMs = 1000.0f / 60.0f;

struct ClassKind
{
    const char* clsid;
    ZoneKind kind;
    ZoneEntity entity;
};
const ClassKind kClasses[] = {
    {"Z_ZONE", ZoneKind::Custom, ZoneEntity::Custom},
    {"Z_MBALD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous},
    {"Z_ACIDF", ZoneKind::MosquitoBald, ZoneEntity::Anomalous},
    {"Z_DEAD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous},
    {"ZS_MBALD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous},
    {"Z_MINCER", ZoneKind::Mincer, ZoneEntity::Anomalous},
    {"Z_GALANT", ZoneKind::Mincer, ZoneEntity::Anomalous},
    {"ZS_GALAN", ZoneKind::Mincer, ZoneEntity::Anomalous},
    {"ZS_MINCE", ZoneKind::Mincer, ZoneEntity::Anomalous},
    {"Z_RADIO", ZoneKind::Radioactive, ZoneEntity::Anomalous},
    {"ZS_RADIO", ZoneKind::Radioactive, ZoneEntity::Anomalous},
    {"Z_BFUZZ", ZoneKind::Hairs, ZoneEntity::Visual},
    {"Z_RUSTYH", ZoneKind::Hairs, ZoneEntity::Visual},
    {"ZS_BFUZZ", ZoneKind::Hairs, ZoneEntity::Visual},
    {"Z_AMEBA", ZoneKind::Ameba, ZoneEntity::Visual},
    {"ZS_AMEBA", ZoneKind::Ameba, ZoneEntity::Visual},
    {"Z_TORRID", ZoneKind::Torrid, ZoneEntity::Torrid},
    {"ZS_TORRD", ZoneKind::Torrid, ZoneEntity::Torrid},
    {"Z_NOGRAV", ZoneKind::NoGravity, ZoneEntity::Anomalous},
    {"ZS_NGRAV", ZoneKind::NoGravity, ZoneEntity::Anomalous},
    {"Z_CFIRE", ZoneKind::Campfire, ZoneEntity::Anomalous},
};

std::string Trim(const std::string& s)
{
    std::size_t a = 0, b = s.size();
    while (a < b && (s[a] == ' ' || s[a] == '\t' || s[a] == '"'))
        ++a;
    while (b > a && (s[b - 1] == ' ' || s[b - 1] == '\t' || s[b - 1] == '"'))
        --b;
    return s.substr(a, b - a);
}

class Reader
{
public:
    Reader(const Ini& inIni, const std::string& inSection) : ini(inIni), section(inSection) {}
    bool Has(const char* line) const { return ini.LineExist(section, line); }
    std::string Str(const char* line) const
    {
        const std::string* v = ini.ReadString(section, line);
        return v ? Trim(*v) : std::string();
    }
    float F(const char* line, float fallback) const
    {
        const std::string* v = ini.ReadString(section, line);
        return v ? static_cast<float>(std::atof(v->c_str())) : fallback;
    }
    int I(const char* line, int fallback) const
    {
        const std::string* v = ini.ReadString(section, line);
        return v ? std::atoi(v->c_str()) : fallback;
    }
    std::uint32_t U(const char* line, std::uint32_t fallback) const
    {
        const std::string* v = ini.ReadString(section, line);
        return v ? static_cast<std::uint32_t>(std::strtoul(v->c_str(), nullptr, 10)) : fallback;
    }
    bool B(const char* line, bool fallback) const
    {
        const std::string* v = ini.ReadString(section, line);
        return v ? Ini::IsBool(Trim(*v)) : fallback;
    }

private:
    const Ini& ini;
    const std::string& section;
};

float Length(const float v[3]) { return std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]); }

float Distance(const float a[3], const float b[3])
{
    const float d[3] = {a[0] - b[0], a[1] - b[1], a[2] - b[2]};
    return Length(d);
}

void RandomHitDirection(float out[3])
{
    out[0] = RandomFloat(-0.5f, 0.5f);
    out[1] = RandomFloat(0.0f, 1.0f);
    out[2] = RandomFloat(-0.5f, 0.5f);
    const float l = Length(out);
    if (l > 0.0f)
        for (int i = 0; i < 3; ++i)
            out[i] /= l;
    else
        out[1] = 1.0f;
}

/** Fvector::random_dir */
void RandomDirection(float out[3])
{
    const float z = RandomFloat(-1.0f, 1.0f);
    const float a = RandomFloat(0.0f, 6.2831853f);
    const float r = std::sqrt(std::max(0.0f, 1.0f - z * z));
    out[0] = r * std::cos(a);
    out[1] = r * std::sin(a);
    out[2] = z;
}

const std::string& BySize(const std::string& small, const std::string& big, float radius) { return radius < kSmallObjectRadius ? small : big; }
} // namespace

bool ZoneKindOf(const std::string& clsid, ZoneKind& kind, ZoneEntity& entity)
{
    std::string c = Trim(clsid);
    std::transform(c.begin(), c.end(), c.begin(), [](unsigned char ch) { return static_cast<char>(std::toupper(ch)); });
    for (const ClassKind& k : kClasses)
        if (c == k.clsid)
        {
            kind = k.kind;
            entity = k.entity;
            return true;
        }
    return false;
}

bool ZoneSettings::Load(const Ini& ini, const std::string& inSection, ZoneKind inKind)
{
    if (!ini.SectionExist(inSection))
        return false;
    kind = inKind;
    section = inSection;
    const Reader r(ini, inSection);

    disableHitTime = r.I("disable_time", -1);
    disableHitTimeSmall = r.I("disable_time_small", -1);
    disableIdleTime = r.I("disable_idle_time", -1);
    hitImpulseScale = r.F("hit_impulse_scale", 1.0f);
    effectiveRadius = r.F("effective_radius", 1.0f);
    hitType = HitTypeFromName(r.Str("hit_type"));
    ignoreNonAlive = r.B("ignore_nonalive", false);
    ignoreSmall = r.B("ignore_small", false);
    ignoreArtefacts = r.B("ignore_artefacts", false);

    stateTime[0] = -1;
    stateTime[1] = r.I("awaking_time", 0);
    stateTime[2] = r.I("blowout_time", 0);
    stateTime[3] = r.I("accamulate_time", 0);

    idleSound = r.Str("idle_sound");
    accumSound = r.Str("accum_sound");
    awakeSound = r.Str("awake_sound");
    blowoutSound = r.Str("blowout_sound");
    hitSound = r.Str("hit_sound");
    entranceSound = r.Str("entrance_sound");
    idleParticles = r.Str("idle_particles");
    blowoutParticles = r.Str("blowout_particles");
    blowoutOnce = r.B("blowout_once", false);
    accumParticles = r.Str("accum_particles");
    awakeParticles = r.Str("awake_particles");
    entranceParticlesSmall = r.Str("entrance_small_particles");
    entranceParticlesBig = r.Str("entrance_big_particles");
    hitParticlesSmall = r.Str("hit_small_particles");
    hitParticlesBig = r.Str("hit_big_particles");
    idleObjectParticlesSmall = r.Str("idle_small_particles");
    idleObjectParticlesBig = r.Str("idle_big_particles");
    idleObjectParticlesDontStop = r.B("idle_particles_dont_stop", false);
    boltEntranceParticles = r.Str("bolt_entrance_particles");

    postprocess = r.Str("postprocess");
    if (!postprocess.empty() && ini.SectionExist(postprocess))
    {
        const Reader p(ini, postprocess);
        postprocessFile = p.Has("pp_eff_name") ? p.Str("pp_eff_name") : p.Str("ppe_file");
        postprocessRadiusMin = p.F("radius_min", 0.0f);
        postprocessRadiusMax = p.F("radius_max", 0.0f);
    }

    // The blowout's moments, no later than its end.
    const auto Moment = [&](const char* line) {
        const std::uint32_t t = r.U(line, 0);
        return static_cast<int>(t) > stateTime[2] ? static_cast<std::uint32_t>(std::max(stateTime[2], 0)) : t;
    };
    blowoutParticlesTime = Moment("blowout_particles_time");
    blowoutLightTime = Moment("blowout_light_time");
    blowoutSoundTime = Moment("blowout_sound_time");
    blowoutExplosionTime = Moment("blowout_explosion_time");

    blowoutWind = r.B("blowout_wind", false);
    if (blowoutWind)
    {
        windTimeStart = r.U("blowout_wind_time_start", 0);
        windTimePeak = r.U("blowout_wind_time_peak", windTimeStart + 1);
        windTimeEnd = r.U("blowout_wind_time_end", windTimePeak + 1);
        if (static_cast<int>(windTimeEnd) < stateTime[2])
            windTimeEnd = static_cast<std::uint32_t>(std::max(stateTime[2] - 1, 0));
        windPower = r.F("blowout_wind_power", 0.0f);
        if (!(windTimeStart < windTimePeak && windTimePeak < windTimeEnd))
            blowoutWind = false;
    }

    blowoutLight = r.B("blowout_light", false);
    if (blowoutLight)
    {
        const std::string c = r.Str("light_color");
        for (std::uint32_t i = 0; i < 3; ++i)
            lightColor[i] = static_cast<float>(std::atof(GetItem(c, i).c_str()));
        lightRange = r.F("light_range", 0.0f);
        lightTime = r.F("light_time", 0.0f);
        lightHeight = r.F("light_height", 0.0f);
    }

    idleLight = r.B("idle_light", false);
    if (idleLight)
    {
        idleLightRange = r.F("idle_light_range", 0.0f);
        idleLightRangeDelta = r.F("idle_light_range_delta", 0.25f);
        idleLightAnimation = r.Str("idle_light_anim");
        idleLightHeight = r.F("idle_light_height", 0.0f);
        idleLightVolumetric = r.B("idle_light_volumetric", false);
        idleLightShadow = r.B("idle_light_shadow", true);
    }

    spawnArtefacts = r.B("spawn_blowout_artefacts", false);
    if (spawnArtefacts)
    {
        artefactSpawnProbability = r.F("artefact_spawn_probability", 0.0f);
        artefactSpawnParticles = r.Str("artefact_spawn_particles");
        artefactBornSound = r.Str("artefact_born_sound");
        throwOutPower = r.F("throw_out_power", 0.0f);
        artefactSpawnHeight = r.F("artefact_spawn_height", 0.0f);
        const std::string list = r.Str("artefacts");
        const std::uint32_t n = ItemCount(list) / 2;
        float total = 0.0f;
        artefacts.clear();
        for (std::uint32_t i = 0; i < n; ++i)
        {
            const std::string name = Trim(GetItem(list, i * 2));
            const float p = static_cast<float>(std::atof(GetItem(list, i * 2 + 1).c_str()));
            if (!name.empty())
            {
                artefacts.emplace_back(name, p);
                total += p;
            }
        }
        if (total > 0.0f)
            for (auto& a : artefacts)
                a.second /= total;
        else
            spawnArtefacts = false;
    }

    secondaryHit = r.B("use_secondary_hit", false);
    secondaryHitPower = secondaryHit ? r.F("secondary_hit_power", 0.0f) : 0.0f;
    maxStartPower = r.Has("max_start_power") ? r.F("max_start_power", 0.0f) : -1.0f;
    attenuation = r.F("attenuation", 1.0f);

    if (kind == ZoneKind::Mincer)
    {
        throwInImpulse = r.F("throw_in_impulse", 0.0f);
        throwInImpulseAlive = r.F("throw_in_impulse_alive", 0.0f);
        throwInAtten = r.F("throw_in_atten", 0.0f);
        blowoutRadiusPercent = r.F("blowout_radius_percent", 0.0f);
        teleHeight = r.F("tele_height", 0.0f);
        timeToTele = r.U("time_to_tele", 0);
        telePause = r.U("tele_pause", 0);
        teleParticlesSmall = r.Str("tele_particles_small");
        teleParticlesBig = r.Str("tele_particles_big");
        tearingParticles = r.Str("tearing_particles");
        tornParticles = r.Str("torn_particles");
        tearingSound = r.Str("body_tearing_sound");
        throwOutImpulse = r.F("throw_out_impulse", 0.0f);
        actorBlowoutRadiusPercent = r.F("actor_blowout_radius_percent", 0.5f);
    }
    if (kind == ZoneKind::Hairs)
        minSpeedToReact = r.F("min_speed_to_react", 0.0f);
    if (kind == ZoneKind::Hairs || kind == ZoneKind::Ameba)
    {
        attackAnimationStart = r.U("attack_animation_start", 0);
        attackAnimationEnd = r.U("attack_animation_end", 0);
    }
    if (kind == ZoneKind::Ameba)
        maxVelocityInZone = r.F("max_velocity_in_zone", 1.0f);
    if (kind == ZoneKind::Campfire)
    {
        disabledParticles = r.Str("disabled_particles");
        enablingParticles = r.Str("enabling_particles");
        disabledSound = r.Str("disabled_sound");
    }
    return true;
}

void ZoneFrame::Clear()
{
    hits.clear();
    pulls.clear();
    lifts.clear();
    effects.clear();
    objectParticles.clear();
    artefacts.clear();
    gravity.clear();
    speedLimits.clear();
    entered.clear();
    left.clear();
    animation.clear();
    idleChanged = false;
    wind = -1.0f;
    windStopped = false;
    blowoutLightStarted = false;
    stateChanged = false;
}

// ---- setup and geometry -----------------------------------------------------------------------

bool Zone::Setup(const Ini& ini, const std::string& section, ZoneKind kind, const ZoneSpawnState& spawn, const float position[3], const float angles[3])
{
    if (!settings.Load(ini, section, kind) || spawn.shapes.empty())
        return false;
    shapes = spawn.shapes;
    startupAnimation = spawn.startupAnimation;
    attackAnimation = spawn.attackAnimation;

    // XFORM: Fmatrix::setXYZ(angles) = setHPB(y, x, z), then the position.
    const float h = angles[1], p = angles[0], b = angles[2];
    const float sh = std::sin(h), ch = std::cos(h), sp = std::sin(p), cp = std::cos(p), sb = std::sin(b), cb = std::cos(b);
    const float cc = ch * cb, cs = ch * sb, sc = sh * cb, ss = sh * sb;
    const float m[12] = {
        cc - sp * ss, -cp * sb, sp * cs + sc, //
        sp * sc + cs, cp * cb, ss - sp * cc,  //
        -cp * sh, sp, cp * ch,                //
        position[0], position[1], position[2],
    };
    std::copy(m, m + 12, xform);

    // CCF_Shape::ComputeBounds: one sphere is its own bounds, anything else the sphere around their box.
    if (shapes.size() == 1 && shapes[0].type == SpawnShape::Type::Sphere)
    {
        std::copy(shapes[0].sphere, shapes[0].sphere + 3, sphereCentre);
        sphereRadius = shapes[0].sphere[3];
    }
    else
    {
        float lo[3] = {1e30f, 1e30f, 1e30f}, hi[3] = {-1e30f, -1e30f, -1e30f};
        auto Add = [&](const float v[3]) {
            for (int i = 0; i < 3; ++i)
            {
                lo[i] = std::min(lo[i], v[i]);
                hi[i] = std::max(hi[i], v[i]);
            }
        };
        for (const SpawnShape& s : shapes)
        {
            if (s.type == SpawnShape::Type::Sphere)
            {
                const float a[3] = {s.sphere[0] - s.sphere[3], s.sphere[1] - s.sphere[3], s.sphere[2] - s.sphere[3]};
                const float c[3] = {s.sphere[0] + s.sphere[3], s.sphere[1] + s.sphere[3], s.sphere[2] + s.sphere[3]};
                Add(a);
                Add(c);
                continue;
            }
            for (int corner = 0; corner < 8; ++corner)
            {
                const float u = (corner & 1) ? 0.5f : -0.5f, v = (corner & 2) ? 0.5f : -0.5f, w = (corner & 4) ? 0.5f : -0.5f;
                float q[3];
                for (int i = 0; i < 3; ++i)
                    q[i] = s.box[i] * u + s.box[3 + i] * v + s.box[6 + i] * w + s.box[9 + i];
                Add(q);
            }
        }
        float d[3];
        for (int i = 0; i < 3; ++i)
        {
            sphereCentre[i] = (lo[i] + hi[i]) * 0.5f;
            d[i] = hi[i] - sphereCentre[i];
        }
        sphereRadius = Length(d);
    }

    maxPower = settings.maxStartPower >= 0.0f ? settings.maxStartPower : spawn.maxPower;
    timeToDisable = spawn.disabledTime * 1000u;
    timeToEnable = spawn.enabledTime * 1000u;
    timeShift = spawn.startTimeShift * 1000u;
    useOnOff = timeToDisable != 0 && timeToEnable != 0;

    state = ZoneState::Idle;
    stateTime = previousStateTime = 0;
    timeGlobal = 0;
    msRemainder = 0.0f;
    inside.clear();
    prefetched.clear();
    turnedOn = true;
    turnTime = 0;
    // An artefact waits in the zone for its blowout (PrefetchArtefacts).
    if (settings.spawnArtefacts && !settings.artefacts.empty())
    {
        const float pick = RandomFloat(0.0f, 1.0f - kEpsL);
        float threshold = 0.0f;
        for (const auto& a : settings.artefacts)
        {
            threshold += a.second;
            if (pick < threshold)
            {
                prefetched.push_back(a.first);
                break;
            }
        }
        if (prefetched.empty())
            prefetched.push_back(settings.artefacts.back().first);
    }
    return true;
}

void Zone::ToWorld(const float local[3], float out[3]) const
{
    for (int i = 0; i < 3; ++i)
        out[i] = xform[i] * local[0] + xform[3 + i] * local[1] + xform[6 + i] * local[2] + xform[9 + i];
}

void Zone::Centre(float out[3]) const
{
    if (settings.kind == ZoneKind::Mincer)
    {
        std::copy(xform + 9, xform + 12, out); // CMincer::Center: its position
        return;
    }
    ToWorld(sphereCentre, out);
}

bool Zone::Contact(const float centre[3], float radius) const
{
    for (const SpawnShape& s : shapes)
    {
        if (s.type == SpawnShape::Type::Sphere)
        {
            float c[3];
            ToWorld(s.sphere, c);
            if (Distance(c, centre) <= radius + s.sphere[3])
                return true;
            continue;
        }
        // A box: the sphere's centre against each pair of faces (the planes CCF_Shape::Contact builds).
        float c[3];
        ToWorld(s.box + 9, c);
        bool outside = false;
        for (int a = 0; a < 3 && !outside; ++a)
        {
            float axis[3];
            for (int i = 0; i < 3; ++i)
                axis[i] = xform[i] * s.box[a * 3] + xform[3 + i] * s.box[a * 3 + 1] + xform[6 + i] * s.box[a * 3 + 2];
            const float length = Length(axis);
            if (length <= 0.0f)
            {
                outside = true;
                break;
            }
            float along = 0.0f;
            for (int i = 0; i < 3; ++i)
                along += (centre[i] - c[i]) * axis[i] / length;
            if (std::fabs(along) - length * 0.5f > radius)
                outside = true;
        }
        if (!outside)
            return true;
    }
    return false;
}

float Zone::RelativePower(float distance, float nearestShapeRadius) const
{
    const float radius = nearestShapeRadius * settings.effectiveRadius;
    const float k = distance / radius;
    const float power = radius < distance ? 0.0f : 1.0f - settings.attenuation * k * k;
    return power < 0.0f ? 0.0f : power;
}

void Zone::DistanceTo(const float point[3], float& distance, float& radius) const
{
    if (shapes.size() == 1)
    {
        distance = Distance(point, Position());
        radius = sphereRadius;
        return;
    }
    const SpawnShape* nearest = nullptr;
    float best = 1e30f;
    for (const SpawnShape& s : shapes)
    {
        float c[3];
        ToWorld(s.type == SpawnShape::Type::Sphere ? s.sphere : s.box + 9, c);
        const float d = Distance(point, c);
        if (d < best)
        {
            best = d;
            nearest = &s;
        }
    }
    if (!nearest)
    {
        // No shapes (or none at a finite distance): the zone's own sphere.
        distance = Distance(point, Position());
        radius = sphereRadius;
        return;
    }
    distance = best;
    if (nearest->type == SpawnShape::Type::Sphere)
        radius = nearest->sphere[3];
    else
        radius = std::max({Length(nearest->box), Length(nearest->box + 3), Length(nearest->box + 6)});
}

float Zone::NearestShapeRadius() const
{
    // CRadioactiveZone::nearest_shape_radius
    if (shapes.size() == 1)
        return sphereRadius;
    return shapes[0].type == SpawnShape::Type::Sphere ? shapes[0].sphere[3] : sphereRadius;
}

void Zone::ThrowInCentre(float out[3]) const
{
    // CMincer::ThrowInCenter: the whirlwind's centre (its own position raised) at its own height.
    std::copy(xform + 9, xform + 12, out);
}

float Zone::BlowoutRadiusPercent(const Info& info) const
{
    return info.object.actor ? settings.actorBlowoutRadiusPercent : settings.blowoutRadiusPercent;
}

// ---- the frame --------------------------------------------------------------------------------

void Zone::Update(float dt, const std::vector<ZoneObject>& nearby, const float camera[3], ZoneFrame& out)
{
    out.Clear();
    msRemainder += std::max(dt, 0.0f) * 1000.0f;
    const std::uint32_t dtMs = static_cast<std::uint32_t>(msRemainder);
    msRemainder -= static_cast<float>(dtMs);
    timeGlobal += dtMs;
    frameScale = static_cast<float>(dtMs) / kReferenceFrameMs;
    ++frameNumber;

    // CCustomZone::shedule_Update
    active = false;
    if (Enabled())
    {
        float centre[3];
        ToWorld(sphereCentre, centre);
        // feel_touch_update: what touches the zone now.
        std::vector<const ZoneObject*> touching;
        for (const ZoneObject& o : nearby)
        {
            if (Distance(o.centre, centre) > sphereRadius + o.radius)
                continue;
            if (settings.kind == ZoneKind::Radioactive && !o.actor)
                continue; // CRadioactiveZone::feel_touch_contact: the actor only
            if (settings.kind == ZoneKind::Mincer && !o.physics)
                continue;
            if (Contact(o.centre, o.radius))
                touching.push_back(&o);
        }
        for (auto it = inside.begin(); it != inside.end();)
        {
            const auto found = std::find_if(touching.begin(), touching.end(), [&](const ZoneObject* o) { return o->id == it->id; });
            if (found == touching.end())
            {
                Exit(*it, out);
                it = inside.erase(it);
            }
            else
            {
                it->object = **found;
                touching.erase(found);
                ++it;
            }
        }
        for (const ZoneObject* o : touching)
        {
            // feel_touch_new
            Info info;
            info.id = o->id;
            info.object = *o;
            info.nonAlive = !(o->creature && o->alive);
            info.small = o->radius < kSmallObjectRadius;
            info.ignore = (info.small && settings.ignoreSmall) || (info.nonAlive && settings.ignoreNonAlive) || (o->artefact && settings.ignoreArtefacts);
            info.timeAffected = Time();
            inside.push_back(info);
            Enter(inside.back(), out);
        }

        for (Info& info : inside)
        {
            info.timeInZone += dtMs;
            const int t = static_cast<int>(info.timeInZone);
            if ((!info.small && settings.disableHitTime != -1 && t > settings.disableHitTime) ||
                (info.small && settings.disableHitTimeSmall != -1 && t > settings.disableHitTimeSmall))
            {
                if (info.nonAlive)
                    info.ignore = true;
            }
            if (settings.disableIdleTime != -1 && t > settings.disableIdleTime && t - static_cast<int>(dtMs) <= settings.disableIdleTime && info.nonAlive)
                PlayObjectIdle(info, false, out);
            if (!info.ignore)
                active = true;
        }

        if (state == ZoneState::Idle)
            CheckForAwaking(out);
        if (settings.kind != ZoneKind::NoGravity) // CNoGravityZone::UpdateWorkload has no states
            UpdateWorkload(dtMs, camera, out);
    }
    else if (settings.kind == ZoneKind::Campfire && turnTime)
        UpdateWorkload(dtMs, camera, out); // CZoneCampfire::shedule_Update: fading out

    UpdateOnOff(out);
}

void Zone::UpdateWorkload(std::uint32_t dt, const float camera[3], ZoneFrame& out)
{
    previousStateTime = stateTime;
    stateTime += static_cast<int>(dt);

    if (Enabled())
    {
        switch (state)
        {
        case ZoneState::Idle: IdleState(dt, out); break;
        case ZoneState::Awaking:
            if (stateTime >= settings.stateTime[1])
                Switch(ZoneState::Blowout, out);
            break;
        case ZoneState::Blowout: BlowoutState(out); break;
        case ZoneState::Accumulate: AccumulateState(out); break;
        case ZoneState::Disabled: break;
        }

        float p[3] = {camera[0], camera[1] - 0.9f, camera[2]};
        float radius = 1.0f;
        DistanceTo(p, distanceToCamera, radius);

        if (settings.secondaryHit && state != ZoneState::Idle && state != ZoneState::Disabled)
            UpdateSecondaryHit(out);
    }

    // CZoneCampfire::UpdateWorkload: the fade's end.
    if (settings.kind == ZoneKind::Campfire && turnTime && turnTime <= timeGlobal)
    {
        turnTime = 0;
        out.idleChanged = true;
    }
}

void Zone::UpdateOnOff(ZoneFrame& out)
{
    if (!useOnOff)
        return;
    const std::uint64_t t = (timeGlobal + timeShift) % (static_cast<std::uint64_t>(timeToEnable) + timeToDisable);
    const bool on = t < timeToEnable;
    if (state == ZoneState::Disabled && on)
        Switch(ZoneState::Idle, out); // GoEnabledState
    else if (state == ZoneState::Idle && !on)
        Switch(ZoneState::Disabled, out); // GoDisabledState
}

void Zone::CheckForAwaking(ZoneFrame& out)
{
    if (settings.kind == ZoneKind::Hairs)
    {
        // CHairsZone::CheckForAwaking: something alive moving fast enough.
        for (const Info& info : inside)
            if (info.object.creature && info.object.speed > settings.minSpeedToReact)
            {
                Switch(ZoneState::Awaking, out);
                return;
            }
        return;
    }
    if (active && state == ZoneState::Idle)
        Switch(ZoneState::Awaking, out);
}

void Zone::Switch(ZoneState newState, ZoneFrame& out)
{
    const ZoneState old = state;
    const bool visual = settings.kind == ZoneKind::Hairs || settings.kind == ZoneKind::Ameba;
    if (visual && old == ZoneState::Blowout && newState != ZoneState::Blowout)
        out.animation = startupAnimation; // CVisualZone::SwitchZoneState

    if (settings.kind == ZoneKind::Mincer)
    {
        // CMincer::OnStateSwitch: everything in it is caught up at the blowout, let go after it.
        if (old != ZoneState::Blowout && newState == ZoneState::Blowout)
        {
            float target[3];
            Centre(target);
            target[1] += settings.teleHeight;
            for (Info& info : inside)
                if (info.object.physics)
                {
                    ZoneFrame::Lift lift;
                    lift.kind = ZoneFrame::Lift::Kind::Raise;
                    lift.id = info.id;
                    std::copy(target, target + 3, lift.target);
                    lift.strength = settings.throwInImpulse;
                    lift.time = 100000;
                    out.lifts.push_back(lift);
                    info.tele = true;
                }
        }
        if (old == ZoneState::Blowout && newState != ZoneState::Blowout)
            for (Info& info : inside)
                if (info.tele)
                {
                    ZoneFrame::Lift lift;
                    lift.kind = ZoneFrame::Lift::Kind::Release;
                    lift.id = info.id;
                    out.lifts.push_back(lift);
                    info.tele = false;
                }
    }

    // CCustomZone::OnStateSwitch
    if (newState == ZoneState::Disabled && old != ZoneState::Disabled)
    {
        // Disable, and GoDisabledState: what's inside is let go.
        for (const Info& info : inside)
            Exit(info, out);
        inside.clear();
        windActive = false;
        out.idleChanged = true;
    }
    else if (newState != ZoneState::Disabled && old == ZoneState::Disabled)
        out.idleChanged = true; // Enable: its idle particles and sound again
    if (newState == ZoneState::Accumulate && (!settings.accumParticles.empty() || !settings.accumSound.empty()))
    {
        ZoneFrame::Effect e;
        e.particles = settings.accumParticles;
        e.sound = settings.accumSound;
        std::copy(Position(), Position() + 3, e.position);
        out.effects.push_back(e);
    }
    if (newState == ZoneState::Awaking && (!settings.awakeParticles.empty() || !settings.awakeSound.empty()))
    {
        ZoneFrame::Effect e;
        e.particles = settings.awakeParticles;
        e.sound = settings.awakeSound;
        std::copy(Position(), Position() + 3, e.position);
        out.effects.push_back(e);
    }
    state = newState;
    previousStateTime = stateTime = 0;
    out.stateChanged = true;
}

bool Zone::IdleState(std::uint32_t dt, ZoneFrame& out)
{
    if (settings.kind != ZoneKind::Mincer)
        return false;
    // CBaseGraviZone::IdleState: now and then what lies in it floats up for a while.
    teleTime += dt;
    if (teleTime > settings.timeToTele)
        for (Info& info : inside)
            if (info.tele && info.object.physics)
            {
                ZoneFrame::Lift lift;
                lift.kind = ZoneFrame::Lift::Kind::Release;
                lift.id = info.id;
                out.lifts.push_back(lift);
                info.tele = false;
                if (const std::string& p = BySize(settings.teleParticlesSmall, settings.teleParticlesBig, info.object.radius); !p.empty())
                    out.objectParticles.push_back({info.id, p, false});
            }
    if (teleTime > settings.timeToTele + settings.telePause)
    {
        teleTime = 0;
        for (Info& info : inside)
            if (!info.tele && info.object.physics && !(info.object.creature && info.object.alive))
            {
                ZoneFrame::Lift lift;
                lift.kind = ZoneFrame::Lift::Kind::Raise;
                lift.id = info.id;
                std::copy(info.object.position, info.object.position + 3, lift.target);
                lift.target[1] += settings.teleHeight;
                lift.strength = 0.1f;
                lift.time = settings.timeToTele;
                out.lifts.push_back(lift);
                info.tele = true;
                if (const std::string& p = BySize(settings.teleParticlesSmall, settings.teleParticlesBig, info.object.radius); !p.empty())
                    out.objectParticles.push_back({info.id, p, true});
            }
    }
    return false;
}

bool Zone::BlowoutState(ZoneFrame& out)
{
    // CCustomZone::BlowoutState
    const auto Base = [&]() {
        if (stateTime >= settings.stateTime[2])
        {
            Switch(ZoneState::Accumulate, out);
            if (settings.blowoutOnce)
                Switch(ZoneState::Disabled, out);
            return true;
        }
        return false;
    };

    switch (settings.kind)
    {
    case ZoneKind::Custom: return Base();
    case ZoneKind::MosquitoBald:
    case ZoneKind::Torrid:
    case ZoneKind::Campfire:
    {
        const bool result = Base();
        if (!result)
        {
            lastBlowoutUpdate = false;
            UpdateBlowout(out);
        }
        else if (!lastBlowoutUpdate)
        {
            lastBlowoutUpdate = true;
            UpdateBlowout(out);
        }
        return result;
    }
    case ZoneKind::Radioactive:
    case ZoneKind::Hairs:
    {
        const bool result = Base();
        if (!result)
            UpdateBlowout(out);
        return result;
    }
    case ZoneKind::Ameba:
    {
        const bool result = Base();
        if (!result)
            UpdateBlowout(out);
        for (Info& info : inside)
            Affect(info, out);
        // CAmebaZone::PhTune: the creatures inside its effective radius wade through it.
        if (state == ZoneState::Blowout)
        {
            float p[3];
            ToWorld(sphereCentre, p);
            for (const Info& info : inside)
                if (info.object.creature)
                {
                    const float dx = p[0] - info.object.position[0];
                    const float d = std::sqrt(dx * dx + dx * dx); // (sic: CAmebaZone::distance_to_center)
                    if (d < settings.effectiveRadius * settings.effectiveRadius)
                        out.speedLimits.push_back({info.id, settings.maxVelocityInZone});
                }
        }
        return result;
    }
    case ZoneKind::Mincer:
    {
        // CBaseGraviZone::BlowoutState, then CMincer's: at the explosion what it holds is thrown out.
        const bool result = Base();
        UpdateBlowout(out);
        AffectObjects(out);
        if (Crossed(settings.blowoutExplosionTime))
        {
            float c[3];
            Centre(c);
            for (Info& info : inside)
                if (info.tele)
                {
                    ZoneFrame::Lift lift;
                    lift.kind = ZoneFrame::Lift::Kind::Throw;
                    lift.id = info.id;
                    float d[3] = {info.object.centre[0] - c[0], 0.0f, info.object.centre[2] - c[2]};
                    const float l = Length(d);
                    if (l > 0.001f)
                        for (float& v : d)
                            v /= l;
                    else
                        RandomDirection(d);
                    d[1] = 0.5f;
                    std::copy(d, d + 3, lift.direction);
                    lift.impulse = settings.throwOutImpulse;
                    out.lifts.push_back(lift);
                    info.tele = false;
                    // CMincer::NotificateDestroy: the body torn apart.
                    if (info.object.creature && !info.object.alive && !info.torn)
                    {
                        info.torn = true;
                        ZoneFrame::Effect e;
                        e.particles = settings.tornParticles;
                        e.sound = settings.tearingSound;
                        e.object = info.id;
                        std::copy(c, c + 3, e.position);
                        e.position[1] += settings.teleHeight;
                        out.effects.push_back(e);
                    }
                }
        }
        return result;
    }
    case ZoneKind::NoGravity: return false;
    }
    return false;
}

bool Zone::AccumulateState(ZoneFrame& out)
{
    if (stateTime >= settings.stateTime[3])
    {
        Switch(active ? ZoneState::Blowout : ZoneState::Idle, out);
        return true;
    }
    return false;
}

void Zone::UpdateBlowout(ZoneFrame& out)
{
    if (Crossed(settings.blowoutParticlesTime) && !settings.blowoutParticles.empty())
    {
        ZoneFrame::Effect e;
        e.particles = settings.blowoutParticles;
        std::copy(Position(), Position() + 3, e.position);
        out.effects.push_back(e);
    }
    if (Crossed(settings.blowoutLightTime) && settings.blowoutLight && settings.lightTime > 0.0f)
    {
        lightTimeLeft = static_cast<float>(timeGlobal) + settings.lightTime * 1000.0f;
        out.blowoutLightStarted = true;
    }
    if (Crossed(settings.blowoutSoundTime) && !settings.blowoutSound.empty())
    {
        ZoneFrame::Effect e;
        e.sound = settings.blowoutSound;
        std::copy(Position(), Position() + 3, e.position);
        out.effects.push_back(e);
    }
    if (settings.blowoutWind && Crossed(settings.windTimeStart) && distanceToCamera <= 4.0f * Radius())
        windActive = true;
    UpdateWind(out);
    if (Crossed(settings.blowoutExplosionTime))
    {
        AffectObjects(out);
        BornArtefact(out);
    }
    // CVisualZone::UpdateBlowout: the model lashes out.
    if (settings.kind == ZoneKind::Hairs || settings.kind == ZoneKind::Ameba)
    {
        if (Crossed(settings.attackAnimationStart))
            out.animation = attackAnimation;
        if (Crossed(settings.attackAnimationEnd))
            out.animation = startupAnimation;
    }
}

void Zone::UpdateWind(ZoneFrame& out)
{
    if (!windActive)
        return;
    const std::uint32_t t = static_cast<std::uint32_t>(std::max(stateTime, 0));
    if (distanceToCamera > 4.0f * Radius() || settings.windTimeEnd < t)
    {
        windActive = false;
        out.windStopped = true;
        return;
    }
    // How far the wind has gone from the weather's toward the blowout's power.
    if (settings.windTimePeak > t)
        out.wind = 1.0f - static_cast<float>(settings.windTimePeak - std::min(t, settings.windTimePeak)) /
            static_cast<float>(settings.windTimePeak - settings.windTimeStart);
    else
        out.wind = 1.0f - static_cast<float>(t - settings.windTimePeak) / static_cast<float>(settings.windTimeEnd - settings.windTimePeak);
    out.wind = std::clamp(out.wind, 0.0f, 1.0f);
}

void Zone::AffectObjects(ZoneFrame& out)
{
    if (affectFrame == frameNumber)
        return;
    affectFrame = frameNumber;
    for (Info& info : inside)
        Affect(info, out);
}

void Zone::AddHit(const Info& info, const float direction[3], float power, float impulse, HitType type, ZoneFrame& out) const
{
    ZoneFrame::ObjectHit h;
    h.id = info.id;
    h.hit.type = type;
    h.hit.power = power;
    h.hit.impulse = impulse;
    h.hit.bone.clear();
    std::copy(direction, direction + 3, h.hit.direction);
    out.hits.push_back(h);
}

void Zone::Affect(Info& info, ZoneFrame& out)
{
    float p[3];
    ToWorld(sphereCentre, p);
    switch (settings.kind)
    {
    case ZoneKind::MosquitoBald:
    case ZoneKind::Torrid:
    case ZoneKind::Campfire:
    {
        // CMosquitoBald::Affect
        if (info.ignore)
            return;
        float dir[3];
        RandomHitDirection(dir);
        const float dist = Distance(info.object.position, p) - info.object.radius;
        const float power = Power(dist > 0.0f ? dist : 0.0f, Radius());
        const float impulse = settings.hitImpulseScale * power * info.object.mass;
        if (power > 0.01f)
        {
            AddHit(info, dir, power, impulse, settings.hitType, out);
            PlayHit(info, out);
        }
        return;
    }
    case ZoneKind::Radioactive:
    {
        // CRadioactiveZone::Affect: a dose for each tenth of a second gone by (at most three).
        const float one = 0.1f;
        const float tg = Time();
        if (info.timeAffected + one > tg)
            return;
        info.timeAffected = std::clamp(info.timeAffected, tg - one * 3.0f, tg);
        const float power = Power(Distance(info.object.position, p), NearestShapeRadius());
        if (power < kEps)
        {
            info.timeAffected = tg;
            return;
        }
        const float dir[3] = {0.0f, 0.0f, 0.0f};
        while (info.timeAffected + one < tg)
        {
            AddHit(info, dir, power * one, 0.0f, settings.hitType, out);
            info.timeAffected += one;
        }
        return;
    }
    case ZoneKind::Hairs:
    {
        // CHairsZone::Affect: by the distance across the ground.
        if (info.ignore)
            return;
        float dir[3];
        RandomHitDirection(dir);
        p[1] = info.object.position[1];
        const float power = Power(Distance(info.object.position, p), Radius());
        const float impulse = settings.hitImpulseScale * power * info.object.mass;
        if (power > 0.01f)
        {
            AddHit(info, dir, power, impulse, settings.hitType, out);
            PlayHit(info, out);
        }
        return;
    }
    case ZoneKind::Ameba:
    {
        if (info.ignore)
            return;
        float dir[3];
        RandomHitDirection(dir);
        const float dx = p[0] - info.object.position[0];
        const float d = std::sqrt(dx * dx + dx * dx); // (sic: CAmebaZone::distance_to_center)
        const float frame = frameScale;
        const float power = Power(d, settings.effectiveRadius) * frame;
        const float impulse = settings.hitImpulseScale * power * info.object.mass;
        if (power > 0.01f * frame)
        {
            AddHit(info, dir, power, impulse, settings.hitType, out);
            PlayHit(info, out);
        }
        return;
    }
    case ZoneKind::Mincer: GraviAffect(info, out); return;
    case ZoneKind::Custom:
    case ZoneKind::NoGravity: return;
    }
}

void Zone::GraviAffect(Info& info, ZoneFrame& out)
{
    // CBaseGraviZone::Affect
    float centre[3];
    ThrowInCentre(centre);
    float dir[3] = {centre[0] - info.object.centre[0], centre[1] - info.object.centre[1], centre[2] - info.object.centre[2]};
    const float dist = Length(dir);
    const float distToRadius = dist / Radius();
    if (dist > 0.000001f)
        for (float& v : dir)
            v /= dist;
    else
    {
        dir[0] = dir[2] = 0.0f;
        dir[1] = 1.0f;
    }
    if (distToRadius > BlowoutRadiusPercent(info))
    {
        GraviPull(info, dir, dist, out);
        return;
    }
    if (!Crossed(settings.blowoutExplosionTime))
    {
        GraviPull(info, dir, BlowoutRadiusPercent(info) * Radius(), out);
        return;
    }
    // AffectThrow: the explosion.
    const float power = Power(dist, Radius());
    const float impulse = settings.hitImpulseScale * power * info.object.mass;
    if (power > 0.01f)
    {
        AddHit(info, dir, power, impulse, settings.hitType, out);
        PlayHit(info, out);
    }
}

void Zone::GraviPull(Info& info, const float direction[3], float distance, ZoneFrame& out)
{
    if (info.object.creature && info.object.alive)
    {
        // CMincer::AffectPullAlife: the creatures other than the actor are hurt while pulled in.
        if (!info.object.actor)
        {
            const float power = Power(distance, Radius()) * frameScale;
            if (power > 0.0f)
                AddHit(info, direction, power, 0.0f, settings.hitType, out);
        }
        // CBaseGraviZone::AffectPullAlife
        const float rel = RelativePower(distance, Radius());
        ZoneFrame::Pull pull;
        pull.id = info.id;
        std::copy(direction, direction + 3, pull.direction);
        pull.velocity = settings.throwInImpulseAlive * rel * rel * rel * rel * rel;
        out.pulls.push_back(pull);
        return;
    }
    if (!info.object.physics)
        return;
    // AffectPullDead
    ZoneFrame::Pull pull;
    pull.id = info.id;
    std::copy(direction, direction + 3, pull.direction);
    pull.impulse = distance * settings.throwInImpulse * info.object.mass / 100.0f * frameScale;
    out.pulls.push_back(pull);
}

void Zone::UpdateSecondaryHit(ZoneFrame& out)
{
    if (settings.kind != ZoneKind::MosquitoBald && settings.kind != ZoneKind::Torrid && settings.kind != ZoneKind::Campfire)
        return;
    float p[3];
    ToWorld(sphereCentre, p);
    for (const Info& info : inside)
    {
        if (info.ignore)
            return; // (sic: CMosquitoBald::UpdateSecondaryHit stops at the first one it ignores)
        float dir[3];
        RandomHitDirection(dir);
        const float dist = Distance(info.object.position, p) - info.object.radius;
        const float power = settings.secondaryHitPower * RelativePower(dist > 0.0f ? dist : 0.0f, Radius()) * frameScale;
        if (power < 0.0f)
            return;
        AddHit(info, dir, power, settings.hitImpulseScale * power * info.object.mass, settings.hitType, out);
    }
}

void Zone::BornArtefact(ZoneFrame& out)
{
    if (!settings.spawnArtefacts || prefetched.empty())
        return;
    if (RandomFloat(0.0f, 1.0f) > settings.artefactSpawnProbability)
        return;
    ZoneFrame::Artefact a;
    a.section = prefetched.back();
    prefetched.pop_back();
    // ThrowOutArtefact: from its position, raised, in a random direction.
    std::copy(Position(), Position() + 3, a.position);
    a.position[1] += settings.artefactSpawnHeight;
    RandomDirection(a.direction);
    a.impulse = settings.throwOutPower;
    a.particles = settings.artefactSpawnParticles;
    a.sound = settings.artefactBornSound;
    out.artefacts.push_back(a);
    // The next one waits (PrefetchArtefacts).
    const float pick = RandomFloat(0.0f, 1.0f - kEpsL);
    float threshold = 0.0f;
    for (const auto& candidate : settings.artefacts)
    {
        threshold += candidate.second;
        if (pick < threshold)
        {
            prefetched.push_back(candidate.first);
            break;
        }
    }
}

void Zone::PlayHit(const Info& info, ZoneFrame& out) const
{
    ZoneFrame::Effect e;
    e.sound = settings.hitSound;
    e.particles = BySize(settings.hitParticlesSmall, settings.hitParticlesBig, info.object.radius);
    e.object = info.id;
    std::copy(info.object.centre, info.object.centre + 3, e.position);
    if (!e.sound.empty() || !e.particles.empty())
        out.effects.push_back(e);
}

void Zone::PlayEntrance(const Info& info, ZoneFrame& out) const
{
    ZoneFrame::Effect e;
    e.sound = settings.entranceSound;
    e.particles = BySize(settings.entranceParticlesSmall, settings.entranceParticlesBig, info.object.radius);
    e.object = info.id;
    std::copy(info.object.centre, info.object.centre + 3, e.position);
    if (!e.sound.empty() || !e.particles.empty())
        out.effects.push_back(e);
    if (info.object.bolt && !settings.boltEntranceParticles.empty())
    {
        ZoneFrame::Effect b;
        b.particles = settings.boltEntranceParticles;
        ToWorld(sphereCentre, b.position);
        out.effects.push_back(b);
    }
}

void Zone::PlayObjectIdle(const Info& info, bool start, ZoneFrame& out) const
{
    if (!start && settings.idleObjectParticlesDontStop && !info.object.actor)
        return;
    const std::string& p = BySize(settings.idleObjectParticlesSmall, settings.idleObjectParticlesBig, info.object.radius);
    if (!p.empty())
        out.objectParticles.push_back({info.id, p, start});
}

void Zone::Enter(Info& info, ZoneFrame& out)
{
    out.entered.push_back(info.id);
    if (settings.kind == ZoneKind::NoGravity && info.object.physics)
        out.gravity.push_back({info.id, false});
    if (Enabled())
    {
        PlayEntrance(info, out);
        PlayObjectIdle(info, true, out);
    }
    // CMincer::feel_touch_new: caught up if it comes in during the blowout.
    if (settings.kind == ZoneKind::Mincer && state == ZoneState::Blowout && settings.blowoutExplosionTime > static_cast<std::uint32_t>(stateTime) &&
        info.object.physics)
    {
        ZoneFrame::Lift lift;
        lift.kind = ZoneFrame::Lift::Kind::Raise;
        lift.id = info.id;
        Centre(lift.target);
        lift.target[1] += settings.teleHeight;
        lift.strength = settings.throwInImpulse;
        lift.time = 100000;
        out.lifts.push_back(lift);
        info.tele = true;
    }
}

void Zone::Exit(const Info& info, ZoneFrame& out)
{
    out.left.push_back(info.id);
    PlayObjectIdle(info, false, out);
    if (settings.kind == ZoneKind::NoGravity && info.object.physics)
        out.gravity.push_back({info.id, true});
    if (info.tele)
    {
        ZoneFrame::Lift lift;
        lift.kind = ZoneFrame::Lift::Kind::Release;
        lift.id = info.id;
        out.lifts.push_back(lift);
    }
}

// ---- what the front end shows -----------------------------------------------------------------

void Zone::BulletHit(const float point[3], ZoneFrame& out) const
{
    if (settings.entranceSound.empty() && settings.entranceParticlesSmall.empty())
        return;
    ZoneFrame::Effect e;
    e.sound = settings.entranceSound;
    e.particles = settings.entranceParticlesSmall;
    std::copy(point, point + 3, e.position);
    out.effects.push_back(e);
}

bool Zone::BlowoutLight(float color[3], float& range) const
{
    const float now = static_cast<float>(timeGlobal);
    if (!settings.blowoutLight || settings.lightTime <= 0.0f || lightTimeLeft <= now)
        return false;
    const float length = settings.lightTime * 1000.0f;
    const float left = std::clamp(lightTimeLeft - now, 0.0f, length);
    const float scale = std::pow(left / length + kEpsL, 0.15f);
    for (int i = 0; i < 3; ++i)
        color[i] = settings.lightColor[i] * scale;
    range = settings.lightRange * scale;
    return true;
}

bool Zone::IdleLight(float& range, float& height) const
{
    if (!settings.idleLight)
        return false;
    const bool fadingOut = settings.kind == ZoneKind::Campfire && !turnedOn && turnTime > timeGlobal;
    if (!Enabled() && !fadingOut)
        return false;
    range = settings.idleLightRange + settings.idleLightRangeDelta * RandomFloat(-1.0f, 1.0f);
    if (settings.kind == ZoneKind::Campfire)
        range *= CampfireFade();
    height = settings.idleLightHeight;
    return range > 0.0f;
}

float Zone::EffectorFactor(const float camera[3], float protection) const
{
    if (settings.postprocessFile.empty() || !Enabled())
        return 0.0f;
    const float p[3] = {camera[0], camera[1] - 0.9f, camera[2]};
    float distance = 0.0f, radius = 1.0f;
    DistanceTo(p, distance, radius);
    const float minR = radius * settings.postprocessRadiusMin;
    const float maxR = radius * settings.postprocessRadiusMax;
    if (distance >= maxR || maxR <= minR)
        return 0.0f;
    return std::clamp((maxR - distance) / (maxR - minR) - protection, 0.01f, 1.0f);
}

void Zone::TurnOn(ZoneFrame& out)
{
    if (settings.kind != ZoneKind::Campfire)
        return;
    out.Clear();
    turnTime = timeGlobal + kCampfireFade;
    turnedOn = true;
    if (!settings.enablingParticles.empty())
    {
        ZoneFrame::Effect e;
        e.particles = settings.enablingParticles;
        std::copy(Position(), Position() + 3, e.position);
        out.effects.push_back(e);
    }
    if (state == ZoneState::Disabled)
        Switch(ZoneState::Idle, out);
    out.idleChanged = true;
}

void Zone::TurnOff(ZoneFrame& out)
{
    if (settings.kind != ZoneKind::Campfire)
        return;
    out.Clear();
    turnTime = timeGlobal + kCampfireFade;
    turnedOn = false;
    if (state != ZoneState::Disabled)
        Switch(ZoneState::Disabled, out);
    out.idleChanged = true;
}

float Zone::CampfireFade() const
{
    if (turnTime > timeGlobal)
    {
        const float k = static_cast<float>(turnTime - timeGlobal) / static_cast<float>(kCampfireFade);
        return turnedOn ? 1.0f - k : k;
    }
    return turnedOn ? 1.0f : 0.0f;
}
} // namespace noolith::game
