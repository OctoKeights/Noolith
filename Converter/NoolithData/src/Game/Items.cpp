#include "NoolithData/Game/Items.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cstdlib>

namespace noolith::game
{
namespace
{
float ToFloat(const std::string& s, float defaultValue)
{
    if (s.empty())
        return defaultValue;
    char* end = nullptr;
    const float v = std::strtof(s.c_str(), &end);
    return end == s.c_str() ? defaultValue : v;
}

std::vector<std::string> SplitList(const std::string& list)
{
    std::vector<std::string> out;
    const uint32_t n = ItemCount(list);
    for (uint32_t i = 0; i < n; ++i)
    {
        std::string item = GetItem(list, i);
        if (!item.empty())
            out.push_back(item);
    }
    return out;
}
} // namespace

float ItemInfo::Property(const std::string& n) const
{
    if (auto it = properties.find(n); it != properties.end())
        return it->second;
    if (auto it = boosts.find(n); it != boosts.end())
        return it->second;
    return 0.0f;
}

ItemKind ItemKindOfClass(const std::string& c)
{
    if (c == "WP_KNIFE")
        return ItemKind::Knife;
    if (c == "WP_BINOC")
        return ItemKind::Binocular;
    if (c == "WP_SCOPE" || c == "WP_SILEN" || c == "WP_GLAUN")
        return ItemKind::Addon;
    if (c.rfind("WP_", 0) == 0 || c.rfind("W_", 0) == 0)
        return ItemKind::Weapon;
    if (c.rfind("G_", 0) == 0)
        return ItemKind::Grenade;
    if (c == "II_BOLT")
        return ItemKind::Bolt;
    if (c == "AMMO_S" || c == "AMMO" || c == "S_VOG25" || c == "S_OG7B" || c == "S_M209")
        return ItemKind::Ammo;
    if (c == "E_STLK" || c == "EQU_STLK" || c == "E_SCIENT" || c == "E_EXO")
        return ItemKind::Outfit;
    if (c == "E_HLMET")
        return ItemKind::Helmet;
    if (c == "ARTEFACT" || c == "SCRPTART" || c.rfind("AF_", 0) == 0)
        return ItemKind::Artefact;
    if (c == "S_FOOD" || c == "II_FOOD" || c == "II_BOTTL" || c == "II_MEDKI" || c == "II_ANTIR" || c == "II_BANDG" ||
        c == "II_EATBL")
        return ItemKind::Eatable;
    if (c.rfind("DET_", 0) == 0 || c == "D_SIMDET" || c == "D_DET")
        return ItemKind::Detector;
    if (c == "TORCH_S" || c == "D_TORCH")
        return ItemKind::Torch;
    if (c == "D_PDA" || c == "S_PDA")
        return ItemKind::Pda;
    return ItemKind::Other;
}

ItemCatalogue::ItemCatalogue(const Ini* systemIni) : ini(systemIni) {}
ItemCatalogue::~ItemCatalogue() = default;

float ItemCatalogue::Float(const std::string& section, const std::string& line, float defaultValue) const
{
    if (!ini)
        return defaultValue;
    const std::string* v = ini->ReadString(section, line);
    return v ? ToFloat(*v, defaultValue) : defaultValue;
}

std::string ItemCatalogue::String(const std::string& section, const std::string& line, const std::string& defaultValue) const
{
    if (!ini)
        return defaultValue;
    const std::string* v = ini->ReadString(section, line);
    return v ? *v : defaultValue;
}

const ItemInfo* ItemCatalogue::Get(const std::string& section) const
{
    if (auto it = items.find(section); it != items.end())
        return it->second.get();
    std::unique_ptr<ItemInfo> info;
    if (ini && ini->SectionExist(section) && ini->LineExist(section, "inv_grid_x"))
    {
        info = std::make_unique<ItemInfo>();
        ItemInfo& i = *info;
        i.section = section;
        i.className = String(section, "class");
        i.kind = ItemKindOfClass(i.className);
        i.name = String(section, "inv_name", section);
        i.nameShort = String(section, "inv_name_short", i.name);
        i.description = String(section, "description");
        i.gridX = static_cast<int>(Float(section, "inv_grid_x", 0.0f));
        i.gridY = static_cast<int>(Float(section, "inv_grid_y", 0.0f));
        i.gridWidth = std::max(1, static_cast<int>(Float(section, "inv_grid_width", 1.0f)));
        i.gridHeight = std::max(1, static_cast<int>(Float(section, "inv_grid_height", 1.0f)));
        i.weight = Float(section, "inv_weight", 0.0f);
        i.cost = Float(section, "cost", 0.0f);
        // CInventoryItem::Load: "slot" counts from 0, the slots from 1.
        if (ini->LineExist(section, "slot"))
        {
            const int s = static_cast<int>(Float(section, "slot", -1.0f));
            i.slot = s >= 0 && s + 1 < SLOT_COUNT ? s + 1 : NO_SLOT;
        }
        const std::string beltValue = String(section, "belt", "false");
        i.belt = Ini::IsBool(beltValue) || i.kind == ItemKind::Artefact;
        i.questItem = Ini::IsBool(String(section, "quest_item", "false"));
        i.defaultToRuck = Ini::IsBool(String(section, "default_to_ruck", "true"));
        i.usingCondition = i.kind == ItemKind::Weapon || i.kind == ItemKind::Knife || i.kind == ItemKind::Outfit ||
                           i.kind == ItemKind::Helmet || Ini::IsBool(String(section, "use_condition", "false"));

        switch (i.kind)
        {
        case ItemKind::Weapon:
            i.magSize = static_cast<int>(Float(section, "ammo_mag_size", 0.0f));
            i.ammoElapsed = static_cast<int>(Float(section, "ammo_elapsed", static_cast<float>(i.magSize)));
            i.ammoClasses = SplitList(String(section, "ammo_class"));
            i.grenadeClasses = SplitList(String(section, "grenade_class"));
            i.fireModes = String(section, "fire_modes", "1");
            break;
        case ItemKind::Ammo:
            i.boxSize = std::max(1, static_cast<int>(Float(section, "box_size", 1.0f)));
            break;
        case ItemKind::Eatable:
        {
            i.portions = std::max(1, static_cast<int>(Float(section, "eat_portions_num", 1.0f)));
            i.eatHealth = Float(section, "eat_health", 0.0f);
            i.eatPower = Float(section, "eat_power", 0.0f);
            i.eatMaxPower = Float(section, "eat_max_power", 0.0f);
            i.eatSatiety = Float(section, "eat_satiety", 0.0f);
            i.eatRadiation = Float(section, "eat_radiation", 0.0f);
            i.eatAlcohol = Float(section, "eat_alcohol", 0.0f);
            i.woundsHeal = Float(section, "wounds_heal_perc", 0.0f);
            i.boostTime = Float(section, "boost_time", 0.0f);
            i.useSound = String(section, "use_sound");
            if (const Ini::Section* s = ini->FindSection(section))
                for (const Ini::Item& line : s->data)
                    if (line.name.rfind("boost_", 0) == 0 && line.name != "boost_time")
                    {
                        const float v = ToFloat(line.value, 0.0f);
                        if (v != 0.0f)
                            i.boosts[line.name.substr(6)] = v;
                    }
            break;
        }
        case ItemKind::Outfit:
        case ItemKind::Helmet:
        case ItemKind::Artefact:
        {
            static const char* const kProps[] = {"burn_protection", "shock_protection", "radiation_protection",
                "chemical_burn_protection", "telepatic_protection", "strike_protection", "explosion_protection",
                "wound_protection", "fire_wound_protection", "health_restore_speed", "radiation_restore_speed",
                "satiety_restore_speed", "power_restore_speed", "bleeding_restore_speed", "additional_inventory_weight",
                "additional_inventory_weight2", "burn_immunity", "shock_immunity", "radiation_immunity",
                "telepatic_immunity", "chemical_burn_immunity", "strike_immunity", "explosion_immunity",
                "wound_immunity", "fire_wound_immunity"};
            for (const char* p : kProps)
            {
                const float v = Float(section, p, 0.0f);
                if (v != 0.0f)
                    i.properties[p] = v;
            }
            // An artefact's hit immunities are in its hit_absorbation_sect.
            const std::string absorb = String(section, "hit_absorbation_sect");
            if (!absorb.empty())
                for (const char* p : kProps)
                {
                    const float v = Float(absorb, p, 0.0f);
                    if (v != 0.0f)
                        i.properties[p] = v;
                }
            i.additionalWeight = Float(section, "additional_inventory_weight2", Float(section, "additional_inventory_weight", 0.0f));
            i.artefactCount = static_cast<int>(Float(section, "artefact_count", 0.0f));
            i.powerLoss = Float(section, "power_loss", 0.0f);
            break;
        }
        default:
            break;
        }
    }
    const ItemInfo* result = info.get();
    items[section] = std::move(info);
    return result;
}
} // namespace noolith::game
