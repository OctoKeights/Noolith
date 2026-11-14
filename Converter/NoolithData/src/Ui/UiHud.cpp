#include "NoolithData/Ui/UiHud.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>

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
    // CUIMainIngameWnd's pick-up icon: the item the player looks at, near the crosshair.
    if ((pickupIcon = CreateStatic(xml, "pick_up_item", this)) != nullptr)
    {
        pickupRect = pickupIcon->GetWndRect();
        pickupIcon->Show(false);
    }
    // The tip for what the use key would do (UIStaticQuickHelp).
    if ((quickInfo = CreateStatic(xml, "quick_info", this)) != nullptr)
        quickInfo->Show(false);
    useTip.clear();
    UpdateQuickSlots();
    return true;
}

void Hud::SetUseTip(const std::string& stringId)
{
    if (stringId == useTip)
        return;
    useTip = stringId;
    if (!quickInfo)
        return;
    quickInfo->Show(!useTip.empty());
    if (!useTip.empty())
        quickInfo->SetText(HasUI() ? UI().strings.Translate(useTip) : useTip);
}

void Hud::SetPickupItem(const game::ItemInfo* info)
{
    // UpdatePickUpItem: the icon scaled down (never up) to fit the static's size, centred in it, a little faded.
    if (!pickupIcon)
        return;
    if (!info)
    {
        pickupIcon->Show(false);
        return;
    }
    const float w = info->gridWidth * kIconCell, h = info->gridHeight * kIconCell;
    const float scale = std::min(std::min(pickupRect.Width() / w, 1.0f), std::min(pickupRect.Height() / h, 1.0f));
    const float kx = UI().widescreen ? 0.8f : 1.0f; // get_current_kx: 4:3 widths on a 16:9 screen
    const float iw = w * scale * kx, ih = h * scale;
    pickupIcon->InitTexture("ui\\ui_icon_equipment");
    pickupIcon->SetTextureRect(IconRect(*info));
    pickupIcon->SetStretchTexture(true);
    const float x = pickupRect.x1 + (pickupRect.Width() - iw) / 2.0f, y = pickupRect.y1 + (pickupRect.Height() - ih) / 2.0f;
    pickupIcon->SetWndRect(Rect(x, y, x + iw, y + ih));
    pickupIcon->SetTextureColor(0xC0FFFFFFu);
    pickupIcon->Show(true);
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
        // The weapon's current queue size; -1 is automatic ("A"). Before it's in hand: its first mode.
        int mode = std::atoi(GetItem(info->fireModes, 0).c_str());
        if (info->fireModes.empty())
            mode = -1;
        if (actor->weapon.BoundItem() == item)
            mode = actor->weapon.FireMode();
        fireMode->SetText(mode < 0 ? "A" : std::to_string(mode));
    }
    const int type = std::clamp(item->ammoType, 0, static_cast<int>(classes.size()) - 1);
    if (const ItemInfo* ammo = catalogue ? catalogue->Get(classes[static_cast<std::size_t>(type)]) : nullptr; ammo && weaponIcon)
    {
        weaponIcon->InitTexture("ui\\ui_icon_equipment");
        weaponIcon->SetTextureRect(IconRect(*ammo));
        weaponIcon->SetStretchTexture(true);
    }
}

void Hud::Draw()
{
    Window::Draw();
    DrawCrosshair();
}

void Hud::DrawCrosshair()
{
    // CHUDCrosshair: four lines around the screen's centre, apart by the weapon's spread.
    if (!actor || actor->condition.IsDead() || !actor->weapon.Params() || actor->weapon.Zoomed())
        return;
    const ItemCatalogue* catalogue = actor->inventory.Catalogue();
    const Ini* ini = catalogue ? catalogue->GetIni() : nullptr;
    if (!crosshairLoaded)
    {
        crosshairLoaded = true;
        if (ini)
        {
            auto f = [&](const char* line, float& v) {
                if (const std::string* t = ini->ReadString("hud_cursor", line))
                    v = static_cast<float>(std::atof(t->c_str()));
            };
            f("cross_length", crossLength);
            f("min_radius", minRadius);
            f("max_radius", maxRadius);
            if (const std::string* c = ini->ReadString("hud_cursor", "cross_color"))
            {
                auto part = [&](int i, float fallback) {
                    const std::string p = GetItem(*c, static_cast<uint32_t>(i));
                    return p.empty() ? fallback : static_cast<float>(std::atof(p.c_str()));
                };
                const auto b = [](float v) { return static_cast<std::uint32_t>(std::clamp(v, 0.0f, 1.0f) * 255.0f + 0.5f); };
                crossColor = (b(part(3, 1.0f)) << 24) | (b(part(0, 0.7f)) << 16) | (b(part(1, 0.7f)) << 8) | b(part(2, 0.7f));
            }
        }
    }
    const Context& ui = UI();
    const float width = kBaseWidth, height = kBaseHeight;
    const float cx = width * 0.5f, cy = height * 0.5f;
    // SetDispersion: the spread at the near plane (0.2 m) through the projection, in screen widths.
    const float tanHalf = std::tan(std::clamp(ui.viewFov, 10.0f, 170.0f) * 3.14159265f / 360.0f);
    const float radiusPixels = std::fabs(0.2f * std::sin(actor->weapon.CurrentDispersion()) / tanHalf) * width * 0.5f;
    const float length = crossLength * width;
    const float r = std::clamp(radiusPixels, minRadius * width, maxRadius * width) + minRadius * width;
    const float thick = 1.0f;
    auto line = [&](float x1, float y1, float x2, float y2) {
        DrawQuad q;
        q.texture = "$white";
        q.screen = Rect{std::min(x1, x2), std::min(y1, y2), std::max(x1, x2) + (x1 == x2 ? thick : 0.0f), std::max(y1, y2) + (y1 == y2 ? thick : 0.0f)};
        q.texels = Rect{0.0f, 0.0f, -1.0f, -1.0f};
        q.color = crossColor;
        UI().AddQuad(q);
    };
    line(cx, cy + r, cx, cy + r + length);
    line(cx, cy - r - length, cx, cy - r);
    line(cx + r, cy, cx + r + length, cy);
    line(cx - r - length, cy, cx - r, cy);
    line(cx - 0.5f, cy, cx + 0.5f, cy);
    (void)height;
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
