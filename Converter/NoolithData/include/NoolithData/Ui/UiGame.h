#pragma once

// The in-game UI (OpenXRay xrGame/UIGameCustom, UIGameSP): the HUD over the level, and the dialogs
// the game's keys open (the inventory, the PDA), as one dialog holder. Keys go through the
// player's bindings (inventory, active_jobs, quick_use_1..4, wpn_1..6, wpn_reload). Plain C++,
// no Unreal: the host draws its draw list and feeds it input.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <string>

namespace noolith::game
{
class Actor;
struct Item;
}

namespace noolith::ui
{
class Hud;
class ActorMenu;
class PdaWnd;
class KeyBindings;

class GameUi : public DialogHolder
{
public:
    NOOLITH_DATA_API GameUi();
    NOOLITH_DATA_API ~GameUi() override;

    /** Builds the HUD and the dialogs (from the current UI context). */
    NOOLITH_DATA_API bool Init();
    NOOLITH_DATA_API void SetActor(game::Actor* actor);
    void SetBindings(const KeyBindings* keys) { bindings = keys; }
    game::Actor* GetActor() const { return actor; }

    /** A frame: the HUD (unless a dialog covers it) and the open dialogs into the draw list. */
    NOOLITH_DATA_API void OnFrame();
    NOOLITH_DATA_API void Render();

    /**
     * A key pressed in the game (no dialog open, or one is: it gets it first). Opens and closes
     * the dialogs, uses the quick slots, picks the slot in hand. True if the UI took it.
     */
    NOOLITH_DATA_API bool OnGameKey(int dik, bool down);

    NOOLITH_DATA_API void ShowInventory(bool show);
    NOOLITH_DATA_API void ShowPda(bool show, const std::string& tab = "eptTasks");
    NOOLITH_DATA_API bool IsInventoryShown() const;
    NOOLITH_DATA_API bool IsPdaShown() const;
    /** Any dialog open (the game's input stops, the cursor shows). */
    bool AnyDialog() const { return OpenCount() > 0; }
    /** The HUD off (the hide_hud console command / cinematics). */
    bool hudVisible = true;

    /** The game's clock (X-Ray's game time) for the PDA. */
    NOOLITH_DATA_API void SetGameTime(std::uint64_t time);
    /** An item thrown out of the inventory, for the world (its section). */
    std::function<void(const game::Item& item)> onDropItem;
    /** kUSE (the use key): pick up what the player looks at, open a box, talk (the host decides). */
    std::function<void()> onUse;

    Hud* GetHud() const { return hud.get(); }
    ActorMenu* GetActorMenu() const { return actorMenu.get(); }
    PdaWnd* GetPda() const { return pda.get(); }

    /** Lets go of the weapon's trigger and zoom (a dialog or the menu takes the keys). */
    NOOLITH_DATA_API void ReleaseWeapon();

private:
    std::unique_ptr<Hud> hud;
    std::unique_ptr<ActorMenu> actorMenu;
    std::unique_ptr<PdaWnd> pda;
    game::Actor* actor = nullptr;
    const KeyBindings* bindings = nullptr;
};
} // namespace noolith::ui
