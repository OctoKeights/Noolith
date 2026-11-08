#pragma once

// The games' items as X-Ray reads them from system.ltx (OpenXRay xrGame/inventory_item.cpp,
// eatable_item.cpp, WeaponMagazined.cpp, WeaponAmmo.cpp, CustomOutfit.cpp, Artefact.cpp): an item
// section's inventory icon (inv_grid_*), name, weight, cost, base slot and what it does (a weapon's
// magazine, an ammo box, food and medicine with its boosters, an outfit's protections, an
// artefact's effects). Plain C++, no Unreal.

#include "NoolithData/Export.h"

#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
/** inventory_space.h: the actor's slots (Call of Pripyat's, as OpenXRay numbers them). */
enum Slot : int
{
    NO_SLOT = 0,
    KNIFE_SLOT = 1,
    INV_SLOT_2 = 2, // pistol
    INV_SLOT_3 = 3, // rifle
    GRENADE_SLOT = 4,
    BINOCULAR_SLOT = 5,
    BOLT_SLOT = 6,
    OUTFIT_SLOT = 7,
    PDA_SLOT = 8,
    DETECTOR_SLOT = 9,
    TORCH_SLOT = 10,
    ARTEFACT_SLOT = 11,
    HELMET_SLOT = 12,
    SLOT_COUNT = 13
};

/** What kind of thing an item is, from its section's class (clsid). */
enum class ItemKind
{
    Other,
    Weapon,
    Knife,
    Binocular,
    Grenade,
    Bolt,
    Ammo,
    Outfit,
    Helmet,
    Artefact,
    Eatable,
    Detector,
    Torch,
    Pda,
    Addon
};

/** An item section's properties (read once, inherited sections resolved by the ini). */
struct ItemInfo
{
    std::string section;
    std::string className; // "WP_PM", "AMMO_S", "S_FOOD", "E_STLK"
    ItemKind kind = ItemKind::Other;
    std::string name;        // inv_name (a string table id)
    std::string nameShort;   // inv_name_short
    std::string description; // description
    // The icon: a rectangle of ui\ui_icon_equipment in 50-texel cells.
    int gridX = 0, gridY = 0, gridWidth = 1, gridHeight = 1;
    float weight = 0.0f;
    float cost = 0.0f;
    int slot = NO_SLOT;        // the base slot ("slot" + 1, as CInventoryItem::Load)
    bool belt = false;         // can go on the belt
    bool questItem = false;
    bool usingCondition = false;
    bool defaultToRuck = true; // an outfit goes on when taken unless this

    // Weapons
    int magSize = 0;
    int ammoElapsed = 0; // what a new one holds
    std::vector<std::string> ammoClasses;
    std::vector<std::string> grenadeClasses;
    std::string fireModes; // "1, -1"

    // Ammo
    int boxSize = 1;

    // Food and medicine (CEatableItem)
    int portions = 1;
    float eatHealth = 0.0f, eatPower = 0.0f, eatMaxPower = 0.0f, eatSatiety = 0.0f, eatRadiation = 0.0f;
    float eatAlcohol = 0.0f, woundsHeal = 0.0f;
    float boostTime = 0.0f;
    std::map<std::string, float> boosts; // boost_<name> = value (the non-zero ones)
    std::string useSound;

    // Outfits, helmets and artefacts: their protections and restore speeds (non-zero values by name).
    std::map<std::string, float> properties;
    float additionalWeight = 0.0f; // additional_inventory_weight2 (Call of Pripyat's) or _weight
    int artefactCount = 0;
    float powerLoss = 0.0f;

    bool IsWeapon() const { return kind == ItemKind::Weapon || kind == ItemKind::Knife; }
    /** A property's value (properties or boosts), 0 when missing. */
    NOOLITH_DATA_API float Property(const std::string& name) const;
};

/** The items of a game's system.ltx, read on first use. */
class ItemCatalogue
{
public:
    NOOLITH_DATA_API explicit ItemCatalogue(const Ini* systemIni = nullptr);
    NOOLITH_DATA_API ~ItemCatalogue();
    void SetIni(const Ini* systemIni) { ini = systemIni; }
    const Ini* GetIni() const { return ini; }

    /** The item for a section, or nullptr when the section isn't an inventory item. */
    NOOLITH_DATA_API const ItemInfo* Get(const std::string& section) const;

    /** Reads a value of any section (the ini's), with a default. */
    NOOLITH_DATA_API float Float(const std::string& section, const std::string& line, float defaultValue) const;
    NOOLITH_DATA_API std::string String(const std::string& section, const std::string& line, const std::string& defaultValue = "") const;

private:
    const Ini* ini = nullptr;
    mutable std::map<std::string, std::unique_ptr<ItemInfo>> items; // nullptr: not an item
};

/** The kind for an X-Ray class name ("WP_AK74" -> Weapon). */
NOOLITH_DATA_API ItemKind ItemKindOfClass(const std::string& className);
} // namespace noolith::game
