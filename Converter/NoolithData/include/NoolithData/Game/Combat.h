#pragma once

// Hits and what they do, as X-Ray's game works them out (OpenXRay xrGame: Hit.h, hit_immunity.cpp,
// damage_manager.cpp, BoneProtections.cpp, CustomOutfit.cpp HitThroughArmor, EntityCondition.cpp
// ConditionHit, Wound.cpp): the hit types, immunities, the bones' hit and wound scales, outfits' and
// helmets' armour, wounds that bleed and close, and the health of anything alive (stalkers,
// monsters; the actor's own condition is in Actor.h and uses the same rules). Plain C++, no Unreal:
// the front end finds what was hit and which bone, the library works out the rest.

#include "NoolithData/Export.h"

#include <array>
#include <cstdint>
#include <map>
#include <random>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
/** ALife::EHitType, in X-Ray's order (saves and scripts use the numbers). */
enum class HitType : int
{
    Burn = 0,
    Shock,
    ChemicalBurn,
    Radiation,
    Telepatic,
    Wound,
    FireWound,
    Strike,
    Explosion,
    Wound2, // the knife's second attack
    LightBurn,
    PhysicStrike,
    Count
};
constexpr int kHitTypeCount = static_cast<int>(HitType::Count);

/** g_cafHitType2String: "burn", "fire_wound", ... */
NOOLITH_DATA_API const char* HitTypeName(HitType type);
/** g_tfString2HitType; Wound for a name it doesn't know. */
NOOLITH_DATA_API HitType HitTypeFromName(const std::string& name);

/** The game's difficulty (egdNovice .. egdMaster), for hit powers, immunities and hit probabilities. */
enum class Difficulty : int
{
    Novice = 0,
    Stalker,
    Veteran,
    Master,
    Count
};
/** "gd_novice", "gd_stalker", "gd_veteran", "gd_master". */
NOOLITH_DATA_API const char* DifficultyName(Difficulty d);
NOOLITH_DATA_API Difficulty DifficultyFromName(const std::string& name);

/** The game's random numbers (X-Ray's ::Random): one stream, seedable for tests. */
NOOLITH_DATA_API std::mt19937& GameRandom();
NOOLITH_DATA_API void SeedGameRandom(std::uint32_t seed);
/** Random.randF(from, to). */
NOOLITH_DATA_API float RandomFloat(float from, float to);
/** Random.randI(0, n) (n > 0). */
NOOLITH_DATA_API int RandomInt(int n);

/** SHit: one hit (a bullet, a knife, an anomaly's blow, an explosion). */
struct Hit
{
    HitType type = HitType::FireWound;
    float power = 0.0f;
    float impulse = 0.0f;
    float armorPiercing = 0.0f;  // the bullet's k_ap (fire wounds against armour)
    std::string bone;            // the bone hit (lower case), "" for none (BI_NONE: the whole body)
    float direction[3] = {0.0f, 0.0f, 1.0f};
    std::uint32_t who = 0xFFFF;  // the hitter's object id (0xFFFF: none)
    std::uint32_t weapon = 0xFFFF;
    bool aimBullet = false;      // the first, aimed bullet (the bones' aim scale)
    bool addWound = true;
};

/** CHitImmunity: a multiplier per hit type (1 = no immunity). */
struct Immunities
{
    std::array<float, kHitTypeCount> k{};
    Immunities() { k.fill(1.0f); }
    float operator[](HitType t) const { return k[static_cast<int>(t)]; }
    /** LoadImmunities: burn_immunity, strike_immunity, ... from a section (invert: Shadow of Chernobyl's artefacts). */
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section, bool invert = false);
    NOOLITH_DATA_API void Add(const Ini& ini, const std::string& section, bool invert = false);
};

/** CDamageManager: how much a hit on each bone counts (a damage section: bone = hit_scale, anim, wound_scale[, aim_scale]). */
class BoneDamage
{
public:
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section);
    /** HitScale: the hit and wound scales of a bone ("" for none). */
    NOOLITH_DATA_API void Scale(const std::string& bone, bool aimBullet, float& hitScale, float& woundScale) const;
    /** The bone's hit animation index (-1: none). */
    NOOLITH_DATA_API int AnimIndex(const std::string& bone) const;

private:
    struct Bone
    {
        float hit = 1.0f, wound = 1.0f, aim = 1.0f;
        int anim = -1;
    };
    float defaultHit = 1.0f, defaultWound = 1.0f;
    std::map<std::string, Bone> bones;
};

/** SBoneProtections: an outfit's or helmet's armour per bone (bones_koeff_protection). */
class BoneProtections
{
public:
    enum class Formula
    {
        ActorCop,  // hit_fraction_actor, Call of Pripyat
        ActorCs,   // hit_fraction_actor with fire_wound_protection, Clear Sky
        Npc,       // hit_fraction_npc
        Plain      // hit_fraction
    };
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section);
    NOOLITH_DATA_API float Protection(const std::string& bone) const;
    NOOLITH_DATA_API float Armor(const std::string& bone) const; // < 0: the bone has none
    NOOLITH_DATA_API bool PassBullet(const std::string& bone) const;

    float hitFraction = 0.1f;
    Formula formula = Formula::Plain;

private:
    struct Bone
    {
        float koeff = 1.0f, armor = 0.0f;
        bool passBullet = false;
    };
    Bone defaults;
    std::map<std::string, Bone> bones;
};

/**
 * A bullet against a bone's armour where the armour is the body's own (a stalker's visual's
 * bones_protection_sect, CAI_Stalker::Hit): Call of Pripyat's hit_fraction_npc rule, else Clear Sky's.
 */
NOOLITH_DATA_API float BoneArmorHit(const BoneProtections& bones, float hitPower, const std::string& bone, float armorPiercing, bool& addWound);

/** CCustomOutfit / CHelmet as armour: its protections and condition. */
struct Armor
{
    std::string section;
    std::array<float, kHitTypeCount> protection{};
    BoneProtections bones;
    float condition = 1.0f;
    float powerLoss = 1.0f;
    Immunities wear; // how the armour itself wears (its immunities: the outfit's condition loss per hit)

    /** From an outfit or helmet section (CCustomOutfit::Load, ReloadBonesProtection). */
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& section);
    /** HitThroughArmor: what gets through; wounds stop when a bullet doesn't. The armour wears (condition). */
    NOOLITH_DATA_API float HitThrough(float hitPower, const std::string& bone, float armorPiercing, bool& addWound, HitType type);
};

/** CWound: one bone's wound (its size per hit type), and the list an entity bleeds from. */
class Wounds
{
public:
    struct Wound
    {
        std::string bone;
        std::array<float, kHitTypeCount> size{};
        NOOLITH_DATA_API float Total() const;
        NOOLITH_DATA_API float Blood() const; // wound + fire wound
    };
    /** AddWound: a new wound on the bone, or bigger (the size randomised 0.5..1.5 as X-Ray does). */
    NOOLITH_DATA_API void Add(float hitPower, HitType type, const std::string& bone);
    /** BleedingSpeed: the wounds' average size. */
    NOOLITH_DATA_API float BleedingSpeed() const;
    /** ChangeBleeding: every wound closes by the amount; ones smaller than minSize are gone. */
    NOOLITH_DATA_API void Heal(float amount, float minSize);
    void Clear() { list.clear(); }
    bool Empty() const { return list.empty(); }
    const std::vector<Wound>& List() const { return list; }
    std::vector<Wound>& List() { return list; }

private:
    std::vector<Wound> list;
};

/** What one hit does to a condition (CEntityCondition::ConditionHit), before it's applied. */
struct HitEffect
{
    float health = 0.0f;    // health lost
    float power = 0.0f;     // stamina lost
    float radiation = 0.0f; // radiation taken
    float psyHealth = 0.0f; // psy health lost
    float woundSize = 0.0f; // a wound to add (0: none)
    float hitScale = 1.0f, woundScale = 1.0f;
};

/** The rules of a condition: parts of a hit that go to health and stamina, wounds. */
struct ConditionRules
{
    float healthHitPart = 1.0f;
    float powerHitPart = 0.5f;
    float minWoundSize = 0.0f;
    Immunities immunities;
    // Boosters (the actor's): immunities taken off, protections taken off first.
    std::array<float, kHitTypeCount> boostImmunity{};
    std::array<float, kHitTypeCount> boostProtection{};
};

/**
 * CEntityAlive::Hit + CEntityCondition::ConditionHit: the bone's scales, the armour (outfit then
 * helmet, either may be nullptr), the immunities, what goes to health, stamina, radiation and psy
 * health, and the wound. alive: wounds only open on the living.
 */
NOOLITH_DATA_API HitEffect ComputeHit(const Hit& hit, const ConditionRules& rules, const BoneDamage* bones, Armor* outfit, Armor* helmet, bool alive);

/**
 * CEntityCondition for something alive that isn't the actor (a stalker, a monster): health, stamina,
 * radiation, psy health, morale, wounds; hits and the game's time change them.
 */
class EntityCondition
{
public:
    /** From the entity's section: its condition_sect (rates, hit parts), immunities_sect, damage (bone scales). */
    NOOLITH_DATA_API void Load(const Ini& ini, const std::string& entitySection);

    /** A hit (with what it wears, either may be nullptr). Returns what it did. */
    NOOLITH_DATA_API HitEffect ApplyHit(const Hit& hit, Armor* outfit = nullptr, Armor* helmet = nullptr);
    /** gameSeconds of the game's clock go by: bleeding, radiation, restoring. */
    NOOLITH_DATA_API void Update(float gameSeconds);

    bool Alive() const { return health > 0.0f; }
    float BleedingSpeed() const { return wounds.BleedingSpeed(); }

    float health = 1.0f, power = 1.0f, radiation = 0.0f, psyHealth = 1.0f, morale = 1.0f;
    Wounds wounds;
    ConditionRules rules;
    BoneDamage bones;
    // SConditionChangeV
    float radiationV = 0.0f, radiationHealthV = 0.0f, moraleV = 0.0f, psyHealthV = 0.0f, bleedingV = 0.0f, woundIncarnationV = 0.0f,
          healthRestoreV = 0.0f;
    // Two hits to die (killing_hit_treshold, last_chance_health, invulnerable_time).
    float killHitThreshold = 0.0f, lastChanceHealth = 0.0f, invulnerableTime = 0.0f;
    std::uint32_t lastHitter = 0xFFFF;
    /** A stalker's own bone armour (its visual's bones_protection_sect), or nullptr. */
    const BoneProtections* boneArmor = nullptr;
    /** m_fRankImmunity: hits on a stalker scale with its rank (ranks_properties). */
    float rankImmunity = 1.0f;

private:
    float invulnerableLeft = 0.0f;
};
} // namespace noolith::game
