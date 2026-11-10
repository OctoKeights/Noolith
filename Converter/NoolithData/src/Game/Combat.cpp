#include "NoolithData/Game/Combat.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

namespace noolith::game
{
namespace
{
const char* const kHitTypeNames[kHitTypeCount] = {"burn", "shock", "chemical_burn", "radiation", "telepatic", "wound", "fire_wound", "strike",
    "explosion", "wound_2", "light_burn", "physic_strike"};

const char* const kDifficultyNames[static_cast<int>(Difficulty::Count)] = {"gd_novice", "gd_stalker", "gd_veteran", "gd_master"};

/** hit_immunity.cpp's table: the line for each hit type (physic strike's is optional). */
struct ImmunityLine
{
    HitType type;
    const char* line;
    bool optional;
};
const ImmunityLine kImmunityLines[] = {
    {HitType::Burn, "burn_immunity", false},
    {HitType::Strike, "strike_immunity", false},
    {HitType::Shock, "shock_immunity", false},
    {HitType::Wound, "wound_immunity", false},
    {HitType::Radiation, "radiation_immunity", false},
    {HitType::Telepatic, "telepatic_immunity", false},
    {HitType::ChemicalBurn, "chemical_burn_immunity", false},
    {HitType::Explosion, "explosion_immunity", false},
    {HitType::FireWound, "fire_wound_immunity", false},
    {HitType::LightBurn, "burn_immunity", false},
    {HitType::PhysicStrike, "physic_strike_wound_immunity", true},
};

float Number(const std::string& text) { return static_cast<float>(std::atof(text.c_str())); }

const std::string* Read(const Ini& ini, const std::string& section, const char* line) { return ini.ReadString(section, line); }

float ReadFloat(const Ini& ini, const std::string& section, const char* line, float fallback)
{
    const std::string* v = Read(ini, section, line);
    return v ? Number(*v) : fallback;
}

constexpr float kWoundMax = 10.0f; // WOUND_MAX
} // namespace

const char* HitTypeName(HitType type)
{
    const int i = static_cast<int>(type);
    return i >= 0 && i < kHitTypeCount ? kHitTypeNames[i] : "wound";
}

HitType HitTypeFromName(const std::string& name)
{
    const std::string n = Ini::Lower(name);
    for (int i = 0; i < kHitTypeCount; ++i)
        if (n == kHitTypeNames[i])
            return static_cast<HitType>(i);
    return HitType::Wound;
}

const char* DifficultyName(Difficulty d)
{
    const int i = static_cast<int>(d);
    return i >= 0 && i < static_cast<int>(Difficulty::Count) ? kDifficultyNames[i] : "gd_stalker";
}

Difficulty DifficultyFromName(const std::string& name)
{
    const std::string n = Ini::Lower(name);
    for (int i = 0; i < static_cast<int>(Difficulty::Count); ++i)
        if (n == kDifficultyNames[i])
            return static_cast<Difficulty>(i);
    return Difficulty::Stalker;
}

std::mt19937& GameRandom()
{
    static std::mt19937 rng{0x5EED1234u};
    return rng;
}

void SeedGameRandom(std::uint32_t seed) { GameRandom().seed(seed); }

float RandomFloat(float from, float to)
{
    if (to <= from)
        return from;
    std::uniform_real_distribution<float> d(from, to);
    return d(GameRandom());
}

int RandomInt(int n)
{
    if (n <= 1)
        return 0;
    std::uniform_int_distribution<int> d(0, n - 1);
    return d(GameRandom());
}

// --- Immunities ----------------------------------------------------------------------------------

void Immunities::Load(const Ini& ini, const std::string& section, bool invert)
{
    if (!ini.SectionExist(section))
        return;
    for (const ImmunityLine& l : kImmunityLines)
    {
        const std::string* v = Read(ini, section, l.line);
        if (!v)
            continue; // (X-Ray asserts on the required ones; a missing line keeps 1)
        const float value = Number(*v);
        k[static_cast<int>(l.type)] = invert ? 1.0f - value : value;
    }
}

void Immunities::Add(const Ini& ini, const std::string& section, bool invert)
{
    if (!ini.SectionExist(section))
        return;
    for (const ImmunityLine& l : kImmunityLines)
        if (const std::string* v = Read(ini, section, l.line))
        {
            const float value = Number(*v);
            k[static_cast<int>(l.type)] += invert ? 1.0f - value : value;
        }
}

// --- BoneDamage ----------------------------------------------------------------------------------

void BoneDamage::Load(const Ini& ini, const std::string& section)
{
    defaultHit = defaultWound = 1.0f;
    bones.clear();
    const Ini::Section* s = ini.FindSection(section);
    if (!s)
        return;
    if (const Ini::Item* d = s->Find("default"))
    {
        defaultHit = Number(GetItem(d->value, 0));
        defaultWound = Number(GetItem(d->value, 2));
    }
    for (const Ini::Item& line : s->data)
    {
        if (line.name == "default" || !line.hasValue)
            continue;
        Bone b;
        b.hit = Number(GetItem(line.value, 0));
        b.anim = std::atoi(GetItem(line.value, 1).c_str());
        b.wound = Number(GetItem(line.value, 2));
        b.aim = ItemCount(line.value) >= 4 ? Number(GetItem(line.value, 3)) : b.hit;
        bones[Ini::Lower(line.name)] = b;
    }
}

void BoneDamage::Scale(const std::string& bone, bool aimBullet, float& hitScale, float& woundScale) const
{
    if (bone.empty())
    {
        hitScale = defaultHit;
        woundScale = defaultWound;
        return;
    }
    auto it = bones.find(Ini::Lower(bone));
    if (it == bones.end())
    {
        // init_bones: a bone the section doesn't list has the defaults.
        hitScale = defaultHit;
        woundScale = defaultWound;
        return;
    }
    float scale = aimBullet ? it->second.aim : 0.0f;
    if (!aimBullet || scale == 0.0f)
        scale = it->second.hit;
    hitScale = scale;
    woundScale = it->second.wound;
}

int BoneDamage::AnimIndex(const std::string& bone) const
{
    auto it = bones.find(Ini::Lower(bone));
    return it == bones.end() ? -1 : it->second.anim;
}

// --- BoneProtections -----------------------------------------------------------------------------

void BoneProtections::Load(const Ini& ini, const std::string& section)
{
    defaults = Bone();
    bones.clear();
    const Ini::Section* s = ini.FindSection(section);
    if (!s)
        return;
    if (formula != Formula::ActorCop && formula != Formula::ActorCs)
    {
        if (const Ini::Item* f = s->Find("hit_fraction_npc"))
        {
            formula = Formula::Npc;
            hitFraction = Number(f->value);
        }
        else if (const Ini::Item* f2 = s->Find("hit_fraction"))
        {
            formula = Formula::Plain;
            hitFraction = Number(f2->value);
        }
    }
    for (const Ini::Item& line : s->data)
    {
        if (line.name == "hit_fraction" || line.name == "hit_fraction_npc" || !line.hasValue)
            continue;
        Bone b;
        b.koeff = Number(GetItem(line.value, 0));
        b.armor = Number(GetItem(line.value, 1));
        b.passBullet = Number(GetItem(line.value, 2)) > 0.5f;
        if (line.name == "default")
            defaults = b;
        else
            bones[Ini::Lower(line.name)] = b;
    }
}

float BoneProtections::Protection(const std::string& bone) const
{
    auto it = bones.find(Ini::Lower(bone));
    return it == bones.end() ? defaults.koeff : it->second.koeff;
}

float BoneProtections::Armor(const std::string& bone) const
{
    auto it = bones.find(Ini::Lower(bone));
    return it == bones.end() ? defaults.armor : it->second.armor;
}

bool BoneProtections::PassBullet(const std::string& bone) const
{
    auto it = bones.find(Ini::Lower(bone));
    return it == bones.end() ? defaults.passBullet : it->second.passBullet;
}

float BoneArmorHit(const BoneProtections& bones, float hitPower, const std::string& bone, float ap, bool& addWound)
{
    const float boneArmor = bones.Armor(bone);
    if (bones.formula == BoneProtections::Formula::Npc)
    {
        // Call of Pripyat (CAI_Stalker::Hit): bones without armour take the whole hit.
        if (std::fabs(boneArmor) <= 1e-6f)
            return hitPower;
        if (ap > boneArmor)
            return hitPower * std::max((ap - boneArmor) / ap, bones.hitFraction);
        addWound = false;
        return hitPower * bones.hitFraction;
    }
    // Clear Sky
    if (ap > 1e-6f && ap > boneArmor)
        return std::max(hitPower * (ap - boneArmor) / ap, bones.hitFraction);
    addWound = false;
    return hitPower * bones.hitFraction;
}

// --- Armor ---------------------------------------------------------------------------------------

void Armor::Load(const Ini& ini, const std::string& s)
{
    section = s;
    protection.fill(0.0f);
    auto p = [&](HitType t, const char* line) { protection[static_cast<int>(t)] = ReadFloat(ini, s, line, 0.0f); };
    p(HitType::Burn, "burn_protection");
    p(HitType::Strike, "strike_protection");
    p(HitType::Shock, "shock_protection");
    p(HitType::Wound, "wound_protection");
    p(HitType::Radiation, "radiation_protection");
    p(HitType::Telepatic, "telepatic_protection");
    p(HitType::ChemicalBurn, "chemical_burn_protection");
    p(HitType::Explosion, "explosion_protection");
    p(HitType::FireWound, "fire_wound_protection");
    protection[static_cast<int>(HitType::PhysicStrike)] = ReadFloat(ini, s, "physic_strike_protection", protection[static_cast<int>(HitType::Strike)]);
    protection[static_cast<int>(HitType::LightBurn)] = protection[static_cast<int>(HitType::Burn)];
    protection[static_cast<int>(HitType::Wound2)] = protection[static_cast<int>(HitType::Wound)];

    bones = BoneProtections();
    if (const std::string* frac = Read(ini, s, "hit_fraction_actor"))
    {
        bones.hitFraction = Number(*frac);
        // Clear Sky's outfits have fire_wound_protection too; Call of Pripyat's don't (CCustomOutfit::Load).
        bones.formula = ini.LineExist(s, "fire_wound_protection") ? BoneProtections::Formula::ActorCs : BoneProtections::Formula::ActorCop;
    }
    if (const std::string* bonesSection = Read(ini, s, "bones_koeff_protection"))
        bones.Load(ini, *bonesSection);
    powerLoss = std::clamp(ReadFloat(ini, s, "power_loss", 1.0f), 0.0f, 1.0f);
    wear = Immunities();
    if (const std::string* imm = Read(ini, s, "immunities_sect"))
        wear.Load(ini, *imm);
}

float Armor::HitThrough(float hitPower, const std::string& bone, float ap, bool& addWound, HitType type)
{
    float result = hitPower;
    const auto prot = [&](HitType t) { return protection[static_cast<int>(t)] * condition; };
    switch (bones.formula)
    {
    case BoneProtections::Formula::ActorCs:
        if (type == HitType::FireWound)
        {
            const float boneArmor = bones.Armor(bone) * condition;
            if (ap > 1e-6f && ap > boneArmor)
            {
                result *= (ap - boneArmor) / ap;
                if (result < bones.hitFraction)
                    result = bones.hitFraction;
                result = std::max(result, 0.0f);
            }
            else
            {
                result *= bones.hitFraction;
                addWound = false;
            }
        }
        else
        {
            result *= 1.0f - prot(type);
            result = std::max(result, 0.0f);
        }
        break;
    case BoneProtections::Formula::Npc:
    case BoneProtections::Formula::Plain:
        if (type == HitType::FireWound)
            result = BoneArmorHit(bones, result, bone, ap, addWound);
        else
            result = std::max(0.0f, result - prot(type));
        break;
    case BoneProtections::Formula::ActorCop:
    default:
        if (type == HitType::FireWound)
        {
            const float ba = bones.Armor(bone);
            if (ba < 0.0f)
                break;
            const float boneArmor = ba * condition;
            if (ap > boneArmor)
            {
                // Pierced: in a single-player game the whole hit goes through (CCustomOutfit::HitThroughArmor).
            }
            else
            {
                result *= bones.hitFraction;
                addWound = false;
            }
        }
        else
        {
            float one = 0.1f;
            if (type == HitType::Strike || type == HitType::Wound || type == HitType::Wound2 || type == HitType::Explosion)
                one = 1.0f;
            result = std::max(0.0f, result - prot(type) * one);
        }
        break;
    }
    // The armour wears with the hit (CCustomOutfit::Hit).
    condition = std::clamp(condition - hitPower * wear[type], 0.0f, 1.0f);
    return result;
}

// --- Wounds --------------------------------------------------------------------------------------

float Wounds::Wound::Total() const
{
    float t = 0.0f;
    for (float s : size)
        t += s;
    return t;
}

float Wounds::Wound::Blood() const { return size[static_cast<int>(HitType::Wound)] + size[static_cast<int>(HitType::FireWound)]; }

void Wounds::Add(float hitPower, HitType type, const std::string& bone)
{
    const std::string b = Ini::Lower(bone);
    auto it = std::find_if(list.begin(), list.end(), [&](const Wound& w) { return w.bone == b; });
    if (it == list.end())
    {
        list.push_back(Wound{});
        it = list.end() - 1;
        it->bone = b;
    }
    float& s = it->size[static_cast<int>(type)];
    s = std::clamp(s + hitPower * RandomFloat(0.5f, 1.5f), 0.0f, kWoundMax);
}

float Wounds::BleedingSpeed() const
{
    if (list.empty())
        return 0.0f;
    float total = 0.0f;
    for (const Wound& w : list)
        total += w.Total();
    return total / static_cast<float>(list.size());
}

void Wounds::Heal(float amount, float minSize)
{
    for (Wound& w : list)
    {
        if (w.Total() <= 0.0f)
        {
            w.size.fill(0.0f);
            continue;
        }
        for (float& s : w.size)
        {
            s -= amount;
            if (s < minSize)
                s = 0.0f;
        }
    }
    list.erase(std::remove_if(list.begin(), list.end(), [](const Wound& w) { return w.Total() <= 0.0f; }), list.end());
}

// --- The hit -------------------------------------------------------------------------------------

HitEffect ComputeHit(const Hit& hit, const ConditionRules& rules, const BoneDamage* bones, Armor* outfit, Armor* helmet, bool alive)
{
    HitEffect e;
    HitType type = hit.type == HitType::Wound2 ? HitType::Wound : hit.type; // CEntityAlive::Hit
    if (bones)
        bones->Scale(hit.bone, hit.aimBullet, e.hitScale, e.woundScale);

    bool addWound = hit.addWound;
    float power = hit.power;
    if (outfit)
        power = outfit->HitThrough(power, hit.bone, hit.armorPiercing, addWound, type);
    if (helmet)
        power = helmet->HitThrough(power, hit.bone, hit.armorPiercing, addWound, type);

    const int t = static_cast<int>(type);
    const auto immune = [&](HitType it) { return rules.immunities[it] - rules.boostImmunity[static_cast<int>(it)]; };
    switch (type)
    {
    case HitType::Telepatic:
        power = std::max(0.0f, power - rules.boostProtection[t]) * immune(type);
        e.psyHealth = power;
        e.health = power * rules.healthHitPart;
        e.power = power * rules.powerHitPart;
        addWound = false;
        break;
    case HitType::LightBurn:
    case HitType::Burn:
        power *= immune(HitType::Burn);
        e.health = power * rules.healthHitPart * e.hitScale;
        e.power = power * rules.powerHitPart;
        addWound = false;
        break;
    case HitType::ChemicalBurn:
        power = std::max(0.0f, power - rules.boostProtection[t]) * immune(type);
        e.health = power * rules.healthHitPart;
        e.power = power * rules.powerHitPart;
        addWound = false;
        break;
    case HitType::Shock:
        power *= immune(type);
        e.health = power * rules.healthHitPart;
        e.power = power * rules.powerHitPart;
        addWound = false;
        break;
    case HitType::Radiation:
        power = std::max(0.0f, power - rules.boostProtection[t]) * immune(type);
        e.radiation = power;
        return e; // no wound, no health at once
    case HitType::Explosion:
        power *= immune(type);
        e.health = power * rules.healthHitPart;
        e.power = power * rules.powerHitPart;
        break;
    case HitType::Strike:
    case HitType::PhysicStrike:
        power *= immune(type);
        e.health = power * rules.healthHitPart;
        e.power = power * rules.powerHitPart;
        addWound = false;
        break;
    case HitType::FireWound:
    case HitType::Wound:
    default:
        power *= immune(type);
        e.health = power * rules.healthHitPart * e.hitScale;
        e.power = power * rules.powerHitPart;
        break;
    }
    if (addWound && alive)
        e.woundSize = power * e.woundScale;
    return e;
}

// --- EntityCondition -----------------------------------------------------------------------------

void EntityCondition::Load(const Ini& ini, const std::string& entitySection)
{
    const std::string section = [&] {
        const std::string* c = Read(ini, entitySection, "condition_sect");
        return c ? *c : entitySection;
    }();
    rules = ConditionRules();
    rules.healthHitPart = ReadFloat(ini, section, "health_hit_part", 1.0f);
    rules.powerHitPart = ReadFloat(ini, section, "power_hit_part", 0.5f);
    rules.minWoundSize = ReadFloat(ini, section, "min_wound_size", 0.0f);
    killHitThreshold = ReadFloat(ini, section, "killing_hit_treshold", 0.0f);
    lastChanceHealth = ReadFloat(ini, section, "last_chance_health", 0.0f);
    invulnerableTime = ReadFloat(ini, section, "invulnerable_time", 0.0f) / 1000.0f;
    radiationV = ReadFloat(ini, section, "radiation_v", 0.0f);
    radiationHealthV = ReadFloat(ini, section, "radiation_health_v", 0.0f);
    moraleV = ReadFloat(ini, section, "morale_v", 0.0f);
    psyHealthV = ReadFloat(ini, section, "psy_health_v", 0.0f);
    bleedingV = ReadFloat(ini, section, "bleeding_v", 0.0f);
    woundIncarnationV = ReadFloat(ini, section, "wound_incarnation_v", 0.0f);
    healthRestoreV = ReadFloat(ini, section, "health_restore_v", 0.0f);
    if (const std::string* imm = Read(ini, entitySection, "immunities_sect"))
        rules.immunities.Load(ini, *imm);
    if (const std::string* dmg = Read(ini, entitySection, "damage"))
        bones.Load(ini, *dmg);
    health = power = psyHealth = morale = 1.0f;
    radiation = 0.0f;
    wounds.Clear();
}

HitEffect EntityCondition::ApplyHit(const Hit& hit, Armor* outfit, Armor* helmet)
{
    const bool alive = Alive();
    Hit h = hit;
    h.power *= rankImmunity;
    if (boneArmor && h.type == HitType::FireWound)
        h.power = BoneArmorHit(*boneArmor, h.power, h.bone, h.armorPiercing, h.addWound);
    HitEffect e = ComputeHit(h, rules, &bones, outfit, helmet, alive);
    if (!alive)
        return e;
    lastHitter = hit.who;
    if (e.woundSize > 0.0f)
        wounds.Add(e.woundSize, hit.type == HitType::Wound2 ? HitType::Wound : hit.type, hit.bone);
    // UpdateCondition's two-hits death: a killing hit from above the threshold leaves the last chance.
    if (invulnerableLeft <= 0.0f)
    {
        if (health > killHitThreshold && health - e.health < 0.0f && killHitThreshold > 0.0f)
        {
            health = lastChanceHealth;
            invulnerableLeft = invulnerableTime;
        }
        else
            health -= e.health;
    }
    power -= e.power;
    radiation += e.radiation;
    psyHealth -= e.psyHealth;
    health = std::clamp(health, 0.0f, 1.0f);
    power = std::clamp(power, 0.0f, 1.0f);
    radiation = std::clamp(radiation, 0.0f, 1.0f);
    psyHealth = std::clamp(psyHealth, 0.0f, 1.0f);
    return e;
}

void EntityCondition::Update(float dt)
{
    if (!Alive() || dt <= 0.0f)
        return;
    invulnerableLeft = std::max(0.0f, invulnerableLeft - dt);
    // UpdateHealth: bleeding, restoring, wounds closing.
    float deltaHealth = -wounds.BleedingSpeed() * dt * bleedingV + dt * healthRestoreV;
    wounds.Heal(woundIncarnationV * dt, rules.minWoundSize);
    // UpdateRadiation
    if (radiation > 0.0f)
    {
        radiation -= radiationV * dt;
        deltaHealth -= radiationHealthV * radiation * dt;
    }
    psyHealth += psyHealthV * dt;
    if (morale < 1.0f)
        morale += moraleV * dt;
    health = std::clamp(health + deltaHealth, 0.0f, 1.0f);
    radiation = std::clamp(radiation, 0.0f, 1.0f);
    psyHealth = std::clamp(psyHealth, 0.0f, 1.0f);
    morale = std::clamp(morale, 0.0f, 1.0f);
}
} // namespace noolith::game
