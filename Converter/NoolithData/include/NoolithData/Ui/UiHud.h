#pragma once

// The game's HUD (OpenXRay xrGame/ui/UIMainIngameWnd, UIHudStatesWnd) from maingame.xml: the
// health and stamina bars, the active weapon's ammo, the warning indicators (hunger, radiation,
// bleeding, overweight, a worn outfit, helmet or weapon), the boosters working, and the four quick
// slots with their counts. Plain C++, no Unreal.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiControls.h"

#include <array>
#include <string>

namespace noolith::game
{
class Actor;
struct ItemInfo;
}

namespace noolith::ui
{
class Hud : public Window
{
public:
    NOOLITH_DATA_API Hud();
    NOOLITH_DATA_API ~Hud() override;

    /** Builds the HUD from maingame.xml. False if the file isn't there. */
    NOOLITH_DATA_API bool Init();
    void SetActor(game::Actor* a) { actor = a; }

    NOOLITH_DATA_API void Update() override;
    /** The windows, then the crosshair (CHUDCrosshair) while a weapon is in hand and not zoomed. */
    NOOLITH_DATA_API void Draw() override;

    /** The item the player can pick up (its icon near the crosshair), nullptr for none. */
    NOOLITH_DATA_API void SetPickupItem(const game::ItemInfo* info);

    /**
     * What the use key would do with what the player looks at, as a string table id
     * ("character_use": Speak (F); "dead_character_use"; "inventory_item_use"; a box's or a
     * script's own tip), written at maingame.xml's quick_info; empty for nothing
     * (CUIMainIngameWnd's UIStaticQuickHelp, CActor::GetDefaultActionForObject).
     */
    NOOLITH_DATA_API void SetUseTip(const std::string& stringId);
    const std::string& UseTip() const { return useTip; }

    /** The quick slots' icons and counts (also drawn by the inventory). */
    NOOLITH_DATA_API void UpdateQuickSlots();

private:
    void UpdateIndicators();
    void UpdateActiveItem();
    void UpdateBoosters();
    void SetLevel(Static* indicator, const char* base, int level); // 0 hidden, 1 green, 2 yellow, 3 red

    void DrawCrosshair();
    Static* pickupIcon = nullptr;
    Rect pickupRect;
    Static* quickInfo = nullptr;
    std::string useTip;

    game::Actor* actor = nullptr;
    // [hud_cursor]
    bool crosshairLoaded = false;
    float crossLength = 0.015f, minRadius = 0.0f, maxRadius = 1.0f;
    std::uint32_t crossColor = 0x80B3B3B3u;
    // hud_states
    ProgressBar* health = nullptr;
    ProgressBar* stamina = nullptr;
    Static* curAmmo = nullptr;
    Static* fmjAmmo = nullptr;
    Static* apAmmo = nullptr;
    Static* grenade = nullptr;
    Static* weaponIcon = nullptr;
    Static* fireMode = nullptr;
    // The warning circles.
    Static* starvation = nullptr;
    Static* helmetBroken = nullptr;
    Static* outfitBroken = nullptr;
    Static* weaponBroken = nullptr;
    Static* overweight = nullptr;
    Static* radiation = nullptr;
    Static* bleeding = nullptr;
    std::array<std::string, 7> shownTexture;
    std::array<Static*, 8> boosters{};
    std::array<Static*, 4> quickIcons{};
    std::array<Static*, 4> quickCounters{};
    std::array<Static*, 4> quickTexts{};
};
} // namespace noolith::ui
