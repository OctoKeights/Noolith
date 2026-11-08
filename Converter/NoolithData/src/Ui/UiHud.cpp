#include "NoolithData/Ui/UiHud.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace noolith::ui
{
using namespace noolith::game;

namespace
{
// INV_GRID_WIDTH: the equipment icons' cell, in texels.
constexpr float kIconCell = 50.0f;

Rect IconRect(const ItemInfo& info)
{
    return Rect(info.gridX * kIconCell, info.gridY * kIconCell, (info.gridX + info.gridWidth) * kIconCell, (info.gridY + info.gridHeight) * kIconCell);
}
} // namespace

Hud::Hud() : Window("CUIMainIngameWnd") {}
Hud::~Hud() = default;

bool Hud::Init()
{
    if (!HasUI())
        return false;
    XmlReader xml;
    if (!UI().LoadXml(xml, "maingame.xml"))
        return false;
    XmlInit::InitWindow(xml, "main", 0, this);

    using namespace XmlInit;
    // The warning circles (CUIMainIngameWnd::Init): their textures come with the level.
    starvation = CreateStatic(xml, "indicator_starvation", this);
    helmetBroken = CreateStatic(xml, "indicator_helmet_broken", this);
    outfitBroken = CreateStatic(xml, "indicator_outfit_broken", this);
    weaponBroken = CreateStatic(xml, "indicator_weapon_broken", this);
    overweight = CreateStatic(xml, "indicator_overweight", this);
    radiation = CreateStatic(xml, "indicator_radiation", this);
    bleeding = CreateStatic(xml, "indicator_bleeding", this);
    for (Static* s : {starvation, helmetBroken, outfitBroken, weaponBroken, overweight, radiation, bleeding})
        if (s)
        {
            s->SetStretchTexture(true);
            s->Show(false);
        }

    static const char* const kBoosters[] = {"indicator_booster_psy", "indicator_booster_radia", "indicator_booster_chem",
        "indicator_booster_wound", "indicator_booster_weight", "indicator_booster_health", "indicator_booster_power",
        "indicator_booster_rad"};
    for (std::size_t i = 0; i < boosters.size(); ++i)
        if ((boosters[i] = CreateStatic(xml, kBoosters[i], this)) != nullptr)
            boosters[i]->Show(false);

    for (int i = 0; i < 4; ++i)
    {
        const std::string slot = "quick_slot" + std::to_string(i);
        if ((quickIcons[static_cast<std::size_t>(i)] = CreateStatic(xml, slot, this)) != nullptr)
        {
            quickIcons[static_cast<std::size_t>(i)]->SetStretchTexture(true);
            quickCounters[static_cast<std::size_t>(i)] = CreateStatic(xml, slot + ":counter", quickIcons[static_cast<std::size_t>(i)]);
        }
        quickTexts[static_cast<std::size_t>(i)] = CreateStatic(xml, slot + "_text", this);
    }

    // CUIHudStatesWnd: the panel in the bottom right.
    if (Window* states = CreateWindow(xml, "hud_states", this))
    {
        XmlScope scope(xml, xml.NavigateToNode("hud_states"));
        CreateStatic(xml, "back", states);
        health = CreateProgressBar(xml, "progress_bar_health", states);
        stamina = CreateProgressBar(xml, "progress_bar_stamina", states);
        curAmmo = CreateStatic(xml, "static_cur_ammo", states);
        fmjAmmo = CreateStatic(xml, "static_fmj_ammo", states);
        apAmmo = CreateStatic(xml, "static_ap_ammo", states);
        grenade = CreateStatic(xml, "static_grenade", states);
        weaponIcon = CreateStatic(xml, "static_wpn_icon", states);
        fireMode = CreateStatic(xml, "static_fire_mode", states);
        if (weaponIcon)
            weaponIcon->SetStretchTexture(true);
    }
    UpdateQuickSlots();
    return true;
}

void Hud::SetLevel(Static* indicator, const char* base, int level)
{
    if (!indicator)
        return;
    if (level <= 0)
    {
        indicator->Show(false);
        return;
    }
    static const char* const kColours[] = {"", "_green", "_yellow", "_red"};
    indicator->InitTexture(std::string(base) + kColours[std::min(level, 3)]);
    indicator->SetStretchTexture(true);
    indicator->Show(true);
}

void Hud::UpdateIndicators()
{
    const ActorCondition& c = actor->condition;
    // CUIMainIngameWnd::UpdateMainIndicators.
    auto level3 = [](float v) { return v <= 0.0001f ? 0 : v < 0.35f ? 1 : v < 0.7f ? 2 : 3; };
    SetLevel(bleeding, "ui_inGame2_circle_bloodloose", level3(c.bleeding));
    SetLevel(radiation, "ui_inGame2_circle_radiation", level3(c.radiation));
    const float satietyK = (c.satiety - c.satietyCritical) / (c.satiety >= c.satietyCritical ? 1.0f - c.satietyCritical : c.satietyCritical);
    SetLevel(starvation, "ui_inGame2_circle_hunger", satietyK > 0.5f ? 0 : satietyK > 0.0f ? 1 : satietyK > -0.5f ? 2 : 3);
    auto worn = [](const Item* item) {
        if (!item)
            return 0;
        const float cond = item->condition;
        return cond >= 0.75f ? 0 : cond > 0.5f ? 1 : cond > 0.25f ? 2 : 3;
    };
    SetLevel(outfitBroken, "ui_inGame2_circle_Armorbroken", worn(actor->inventory.ItemFromSlot(OUTFIT_SLOT)));
    SetLevel(helmetBroken, "ui_inGame2_circle_Helmetbroken", worn(actor->inventory.ItemFromSlot(HELMET_SLOT)));
    const Item* weapon = actor->activeSlot == INV_SLOT_2 || actor->activeSlot == INV_SLOT_3 ? actor->ActiveItem() : nullptr;
    SetLevel(weaponBroken, "ui_inGame2_circle_Gunbroken", worn(weapon));
    const float weight = actor->inventory.TotalWeight(), maxWeight = actor->MaxCarryWeight();
    SetLevel(overweight, "ui_inGame2_circle_Overweight", weight >= maxWeight - 10.0f ? (weight > maxWeight ? 3 : 2) : 0);
}

void Hud::UpdateBoosters()
{
    // CUIMainIngameWnd::UpdateBoosterIndicators, in the order of maingame.xml.
    static const char* const kTypes[] = {"telepat_protection", "radiation_protection", "chemburn_protection", "bleeding_restore",
        "max_weight", "health_restore", "power_restore", "radiation_restore"};
    for (std::size_t i = 0; i < boosters.size(); ++i)
        if (boosters[i])
            boosters[i]->Show(actor->condition.BoostValue(kTypes[i]) != 0.0f);
}

void Hud::UpdateQuickSlots()
{
    for (std::size_t i = 0; i < quickTexts.size(); ++i)
        if (quickTexts[i] && HasUI())
        {
            // The key's name, three letters at most ("F1,": up to the comma).
            std::string key = UI().strings.Translate("quick_use_str_" + std::to_string(i + 1)).substr(0, 3);
            if (key.size() == 3 && key[2] == ',')
                key.resize(2);
            quickTexts[i]->SetText(key);
        }
    if (!actor)
        return;
    for (std::size_t i = 0; i < quickIcons.size(); ++i)
    {
        Static* slot = quickIcons[i];
        if (!slot)
            continue;
        const std::string& section = actor->quickSlots[i];
        const ItemInfo* info = section.empty() || !actor->inventory.Catalogue() ? nullptr : actor->inventory.Catalogue()->Get(section);
        if (!info)
        {
            slot->TextureOff();
            if (quickCounters[i])
                quickCounters[i]->Show(false);
            continue;
        }
        int count = 0;
        for (const Item* it : actor->inventory.All())
            if (it->section == section)
                count += std::max(1, it->portions);
        slot->InitTexture("ui\\ui_icon_equipment");
        slot->SetTextureRect(IconRect(*info));
        slot->SetStretchTexture(true);
        slot->TextureOn();
        slot->SetTextureColor(count ? kWhite : ColorArgb(100, 255, 255, 255));
        if (Static* counter = quickCounters[i])
        {
            counter->SetText("x" + std::to_string(count));
            counter->Show(true);
            counter->SetTextureColor(count ? kWhite : ColorArgb(0, 255, 255, 255));
            counter->SetTextColor(count ? kWhite : ColorArgb(0, 255, 255, 255));
        }
    }
}

void Hud::UpdateActiveItem()
{
    // CUIHudStatesWnd::UpdateActiveItemInfo with CWeapon::GetBriefInfo.
    const Item* item = actor->ActiveItem();
    const ItemInfo* info = item ? item->info : nullptr;
    const bool weapon = info && info->kind == ItemKind::Weapon && !info->ammoClasses.empty();
    const bool grenades = info && info->kind == ItemKind::Grenade;
    for (Static* s : {curAmmo, fmjAmmo, apAmmo, weaponIcon})
        if (s)
            s->Show(weapon || (grenades && s != apAmmo));
    if (fireMode)
        fireMode->Show(weapon);
    if (grenade)
        grenade->Show(false);
    if (!weapon && !grenades)
        return;
    const ItemCatalogue* catalogue = actor->inventory.Catalogue();
    if (grenades)
    {
        int n = 0;
        for (const Item* i : actor->inventory.All())
            if (i->info && i->info->kind == ItemKind::Grenade && i->section == item->section)
                ++n;
        if (curAmmo)
            curAmmo->SetText(std::to_string(n));
        if (fmjAmmo)
            fmjAmmo->SetText("");
        if (weaponIcon)
        {
            weaponIcon->InitTexture("ui\\ui_icon_equipment");
            weaponIcon->SetTextureRect(IconRect(*info));
            weaponIcon->SetStretchTexture(true);
        }
        return;
    }
    if (curAmmo)
        curAmmo->SetText(std::to_string(item->ammo));
    const auto& classes = info->ammoClasses;
    if (fmjAmmo)
        fmjAmmo->SetText(std::to_string(actor->inventory.AmmoCount(classes[0])));
    if (apAmmo)
        apAmmo->SetText(classes.size() > 1 ? std::to_string(actor->inventory.AmmoCount(classes[1])) : std::string());
    if (fireMode)
    {
        // "1, 3, -1": the first mode shown; -1 is automatic ("A").
        const std::string first = GetItem(info->fireModes, 0);
        fireMode->SetText(first == "-1" ? "A" : first);
    }
    const int type = std::clamp(item->ammoType, 0, static_cast<int>(classes.size()) - 1);
    if (const ItemInfo* ammo = catalogue ? catalogue->Get(classes[static_cast<std::size_t>(type)]) : nullptr; ammo && weaponIcon)
    {
        weaponIcon->InitTexture("ui\\ui_icon_equipment");
        weaponIcon->SetTextureRect(IconRect(*ammo));
        weaponIcon->SetStretchTexture(true);
    }
}

void Hud::Update()
{
    if (actor)
    {
        const ActorCondition& c = actor->condition;
        if (health)
            health->SetProgressPos(std::ceil(c.health * 100.0f * 35.0f) / 35.0f);
        if (stamina)
            stamina->SetProgressPos(std::ceil(c.power * 100.0f * 35.0f) / 35.0f);
        UpdateIndicators();
        UpdateBoosters();
        UpdateActiveItem();
        UpdateQuickSlots();
    }
    Window::Update();
}
} // namespace noolith::ui
