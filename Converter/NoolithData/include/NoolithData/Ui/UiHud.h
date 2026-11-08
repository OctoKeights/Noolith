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

    /** The quick slots' icons and counts (also drawn by the inventory). */
    NOOLITH_DATA_API void UpdateQuickSlots();

private:
    void UpdateIndicators();
    void UpdateActiveItem();
    void UpdateBoosters();
    void SetLevel(Static* indicator, const char* base, int level); // 0 hidden, 1 green, 2 yellow, 3 red

    game::Actor* actor = nullptr;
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
