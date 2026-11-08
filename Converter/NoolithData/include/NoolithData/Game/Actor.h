#pragma once

// The player as X-Ray's game keeps it (OpenXRay xrGame): the inventory (CInventory: the slots, the
// belt and the ruck, what fits where, the weight), the actor's condition (CActorCondition with
// CEntityCondition: health, stamina, radiation, satiety, bleeding, the boosters of food and
// medicine, worked out over the game's time), money, the quick slots, and the character's profile
// (the actor's specific_character: name, icon, community, the supplies a new game starts with).
// Plain C++, no Unreal; the front end feeds it the player's movement and draws it through the UI.

#include "NoolithData/Export.h"
#include "NoolithData/Game/Items.h"

#include <array>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith::game
{
enum class Place
{
    Ruck,
    Belt,
    Slot
};

/** One item the actor carries (an ammo box with its rounds, a weapon with what's loaded). */
struct Item
{
    std::uint32_t id = 0;
    std::string section;
    const ItemInfo* info = nullptr;
    float condition = 1.0f;
    int ammo = 0;          // an ammo box's rounds; a weapon's rounds in the magazine
    int ammoType = 0;      // a weapon's loaded ammo (index in ammoClasses)
    int portions = 1;      // food and medicine left
    Place place = Place::Ruck;
    int slot = NO_SLOT;    // when in a slot

    NOOLITH_DATA_API float Weight() const;
    NOOLITH_DATA_API float Cost() const;
};

/** CInventory: what the actor carries and where. */
class Inventory
{
public:
    NOOLITH_DATA_API explicit Inventory(const ItemCatalogue* catalogue = nullptr);
    void SetCatalogue(const ItemCatalogue* c) { catalogue = c; }
    const ItemCatalogue* Catalogue() const { return catalogue; }

    /** Takes a new item (CInventory::Take): into its slot when that's free (and it's not one for the ruck), else the ruck. */
    NOOLITH_DATA_API Item* Add(const std::string& section, bool toSlotIfFree = true);
    /** Ammo: count rounds in boxes of the section's box_size (the last box partly full). */
    NOOLITH_DATA_API void AddAmmo(const std::string& section, int rounds);
    NOOLITH_DATA_API bool Remove(const Item* item);
    NOOLITH_DATA_API void Clear();

    NOOLITH_DATA_API Item* Find(std::uint32_t id) const;
    NOOLITH_DATA_API Item* FindSection(const std::string& section) const;
    NOOLITH_DATA_API Item* ItemFromSlot(int slot) const;
    NOOLITH_DATA_API std::vector<Item*> Ruck() const;
    NOOLITH_DATA_API std::vector<Item*> Belt() const;
    NOOLITH_DATA_API std::vector<Item*> All() const;
    std::size_t Count() const { return items.size(); }

    /** CanPutInSlot / ToSlot (what was there goes to the ruck) / ToBelt / ToRuck. */
    NOOLITH_DATA_API bool CanPutInSlot(const Item* item, int slot) const;
    NOOLITH_DATA_API bool ToSlot(Item* item, int slot);
    NOOLITH_DATA_API bool CanPutInBelt(const Item* item) const;
    NOOLITH_DATA_API bool ToBelt(Item* item);
    NOOLITH_DATA_API bool ToRuck(Item* item);

    /** The belt's size: the outfit's artefact_count (Call of Pripyat), at most max_belt. */
    NOOLITH_DATA_API int BeltWidth() const;
    NOOLITH_DATA_API float TotalWeight() const;
    /** All rounds of an ammo section carried. */
    NOOLITH_DATA_API int AmmoCount(const std::string& section) const;
    /** Takes rounds of an ammo section out of the boxes (the emptiest first); how many it got. */
    NOOLITH_DATA_API int TakeAmmo(const std::string& section, int rounds);

    int maxBelt = 5;
    float maxWeight = 50.0f; // [inventory] max_weight

private:
    const ItemCatalogue* catalogue = nullptr;
    std::vector<std::unique_ptr<Item>> items; // in the order taken
    std::uint32_t nextId = 1;
};

/** What the player is doing this frame, for the stamina (mstate_real). */
struct Motion
{
    bool moving = false;
    bool accelerated = false; // running (X-Ray's default walk is a run: accel unless walk is held)
    bool sprinting = false;
    bool jumped = false;      // a jump started this frame
};

/** CActorCondition: the actor's state, changed over the game's time. Values 0..1. */
class ActorCondition
{
public:
    float health = 1.0f;
    float power = 1.0f;
    float maxPower = 1.0f;
    float radiation = 0.0f;
    float satiety = 1.0f;
    float bleeding = 0.0f; // wounds, as CEntityCondition's bleeding speed
    float psyHealth = 1.0f;
    float alcohol = 0.0f;

    struct Booster
    {
        std::string type; // "health_restore", "power_restore", "radiation_restore", "bleeding_restore", "max_weight", ...
        float value = 0.0f;
        float time = 0.0f; // real seconds left
    };
    std::vector<Booster> boosters;

    /** The actor's [actor_condition] section (the rates). */
    NOOLITH_DATA_API void Load(const ItemCatalogue& ini, const std::string& section);
    /**
     * A frame: gameSeconds of the game's clock (the time factor applied), realSeconds of real time
     * (the boosters run in it), with the load carried against the most it can.
     */
    NOOLITH_DATA_API void Update(float gameSeconds, float realSeconds, const Motion& motion, float weight, float maxWeight, float restoreHealth,
        float restoreRadiation, float restorePower, float restoreBleeding, float restoreSatiety);
    /** CEatableItem::UseBy: what food or medicine does. */
    NOOLITH_DATA_API void Eat(const ItemInfo& item);
    NOOLITH_DATA_API float BoostValue(const std::string& type) const;
    bool IsDead() const { return health <= 0.0f; }
    bool IsCantWalk() const { return cantWalk; }
    bool IsCantSprint() const { return cantSprint; }
    bool IsLimping() const { return limping; }

    // [actor_condition]
    float satietyV = 0.0000162f, radiationV = 0.0f, satietyPowerV = 0.005f, satietyHealthV = 0.0001f, satietyCritical = 0.3f;
    float radiationHealthV = 0.002f, bleedingV = 0.002f, healthRestoreV = 0.0001f, psyHealthV = 0.0f, alcoholV = 0.0f;
    float jumpPower = 0.01f, jumpWeightPower = 0.05f, overweightJumpK = 5.0f, standPower = -0.001f, walkPower = 0.00002f;
    float walkWeightPower = 0.0002f, overweightWalkK = 5.0f, accelK = 3.0f, sprintK = 100.0f, powerLeakSpeed = 0.0f;
    float limpingBegin = 0.1f, limpingEnd = 0.2f, cantWalkBegin = 0.01f, cantWalkEnd = 0.1f, cantSprintBegin = 0.1f, cantSprintEnd = 0.3f;
    float maxWalkWeight = 60.0f;

private:
    bool limping = false, cantWalk = false, cantSprint = false;
};

/** The four quick slots: item sections (Call of Pripyat keeps sections, not items). */
using QuickSlots = std::array<std::string, 4>;

/** The actor: profile, inventory, condition, money. */
class Actor
{
public:
    NOOLITH_DATA_API Actor();
    NOOLITH_DATA_API ~Actor();

    /**
     * A new game's actor (CSE_ALifeTraderAbstract with the actor's specific_character): the
     * condition rates and inventory limits from system.ltx's actor and [inventory], the profile and
     * supplies from configs/gameplay's character descriptions (readXml reads a file of configs).
     */
    NOOLITH_DATA_API void NewGame(const ItemCatalogue& catalogue, const std::function<bool(const std::string& path, std::string& text)>& readConfig);

    std::string name = "st_actor_name"; // string table id
    std::string icon = "ui_inGame2_Hero";
    std::string community = "actor";
    int rank = 0;
    int reputation = 0;
    int money = 0;
    Inventory inventory;
    ActorCondition condition;
    QuickSlots quickSlots;
    /** The slot in the hands (kWPN_1..6 choose it), or NO_SLOT. */
    int activeSlot = NO_SLOT;
    Item* ActiveItem() const { return activeSlot != NO_SLOT ? inventory.ItemFromSlot(activeSlot) : nullptr; }
    /** kWPN_N: the slot's item into the hands, or out of them when it's there already. */
    NOOLITH_DATA_API void SelectSlot(int slot);
    /** Where the player is, in X-Ray space (metres) with the heading (radians), for the maps. */
    float position[3] = {0.0f, 0.0f, 0.0f};
    float heading = 0.0f;
    std::string level;

    /** The most the actor carries before overweight: max_walk_weight with the outfit's and artefacts' additions. */
    NOOLITH_DATA_API float MaxCarryWeight() const;
    /** The sum of a property over the belt's artefacts (and the outfit's own). */
    NOOLITH_DATA_API float BeltProperty(const std::string& property) const;

    /** A frame of the condition. */
    NOOLITH_DATA_API void Update(float gameSeconds, float realSeconds, const Motion& motion);

    /** Uses an item (eats food, takes medicine): a portion goes; the item goes when none are left. True if used. */
    NOOLITH_DATA_API bool Use(Item* item);
    /** The quick slot's item (the first one of its section carried), or nullptr. */
    NOOLITH_DATA_API Item* QuickSlotItem(int index) const;
    /** quick_use_N: uses the quick slot's item. */
    NOOLITH_DATA_API bool UseQuickSlot(int index);
    /** Drops an item (it's gone from the inventory; the front end may place it in the world). */
    NOOLITH_DATA_API bool Drop(Item* item);
    /** Loads a weapon from the ammo carried (its current type, else any it takes). True if any went in. */
    NOOLITH_DATA_API bool Reload(Item* weapon);
    /** Unloads a weapon's magazine into ammo boxes. */
    NOOLITH_DATA_API bool Unload(Item* weapon);

    /** The parts a saved game keeps (JSON object text) and back. */
    NOOLITH_DATA_API std::string ToJson() const;
    NOOLITH_DATA_API bool FromJson(const std::string& json, const ItemCatalogue& catalogue);

    /** Called when an item was used, dropped or reloaded ("use", "drop", "reload": sounds, the hands, the world's copy). */
    std::function<void(const Item& item, const std::string& what)> onItemEvent;
    /** Dead: the condition's health ran out this frame. */
    bool justDied = false;
};
} // namespace noolith::game
