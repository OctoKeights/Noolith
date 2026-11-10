#include "NoolithData/Ui/UiGame.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiHud.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiPda.h"

#include <cstdlib>
#include <vector>

namespace noolith::ui
{
GameUi::GameUi() = default;

GameUi::~GameUi()
{
    // The dialogs go before the holder forgets them.
    for (DialogWnd* d : std::vector<DialogWnd*>(receivers))
        StopDialog(d);
}

bool GameUi::Init()
{
    hud = std::make_unique<Hud>();
    const bool hudOk = hud->Init();
    actorMenu = std::make_unique<ActorMenu>();
    if (!actorMenu->Init())
        actorMenu.reset();
    else
        actorMenu->onDrop = [this](const game::Item& item) {
            if (onDropItem)
                onDropItem(item);
        };
    pda = std::make_unique<PdaWnd>();
    if (!pda->Init())
        pda.reset();
    if (actor)
        SetActor(actor);
    return hudOk;
}

void GameUi::SetActor(game::Actor* a)
{
    actor = a;
    if (hud)
        hud->SetActor(a);
    if (actorMenu)
        actorMenu->SetActor(a);
    if (pda)
        pda->SetActor(a);
}

void GameUi::SetGameTime(std::uint64_t time)
{
    if (pda)
        pda->gameTime = time;
}

bool GameUi::IsInventoryShown() const { return actorMenu && IsDialogOpen(actorMenu.get()); }
bool GameUi::IsPdaShown() const { return pda && IsDialogOpen(pda.get()); }

void GameUi::ReleaseWeapon()
{
    // A dialog over the game takes the keys: the trigger and the zoom let go (X-Ray's IR_OnDeactivate).
    if (!actor)
        return;
    actor->weapon.SetTrigger(false);
    actor->weapon.SetTrigger2(false);
    actor->weapon.SetZoomed(false);
}

void GameUi::ShowInventory(bool show)
{
    if (!actorMenu || show == IsInventoryShown())
        return;
    if (show)
        ReleaseWeapon();
    if (show)
    {
        if (IsPdaShown())
            StopDialog(pda.get());
        if (bindings)
            actorMenu->inventoryKey = bindings->Key("inventory", 0);
        StartDialog(actorMenu.get(), true);
    }
    else
        StopDialog(actorMenu.get());
}

void GameUi::ShowPda(bool show, const std::string& tab)
{
    if (!pda)
        return;
    if (show)
        ReleaseWeapon();
    if (!show)
    {
        if (IsPdaShown())
            StopDialog(pda.get());
        return;
    }
    if (IsInventoryShown())
        StopDialog(actorMenu.get());
    pda->closeKeys.clear();
    if (bindings)
        for (const char* action : {"active_jobs", "map", "contacts"})
            for (int slot = 0; slot < 2; ++slot)
                if (const int k = bindings->Key(action, slot))
                    pda->closeKeys.push_back(k);
    pda->SetActiveTab(tab);
    if (!IsPdaShown())
        StartDialog(pda.get(), true);
}

bool GameUi::OnGameKey(int dik, bool down)
{
    // An open dialog takes the key first (Escape and its own key close it).
    if (AnyDialog())
        return OnKey(dik, down) || true;
    if (!bindings)
        return false;
    const std::string action = bindings->BindOfKey(dik);
    // The weapon's keys work held (CActor::IR_OnKeyboardPress / Release: kWPN_FIRE, kWPN_ZOOM).
    if (actor && (action == "wpn_fire" || action == "wpn_zoom"))
    {
        game::Weapon& w = actor->weapon;
        if (action == "wpn_fire")
            w.SetTrigger(down);
        else if (w.Params() && w.Params()->knife)
            w.SetTrigger2(down);
        else
            w.SetZoomed(down);
        return true;
    }
    if (!down)
        return false;
    if (action == "inventory")
    {
        ShowInventory(true);
        return true;
    }
    if (action == "active_jobs" || action == "map")
    {
        ShowPda(true, "eptTasks");
        return true;
    }
    if (action == "contacts")
    {
        ShowPda(true, "eptRanking");
        return true;
    }
    if (!actor)
        return false;
    if (action.rfind("quick_use_", 0) == 0)
    {
        const int index = std::atoi(action.c_str() + 10) - 1;
        if (index >= 0 && index < 4)
            actor->UseQuickSlot(index);
        return true;
    }
    if (action.rfind("wpn_", 0) == 0 && action.size() == 5 && action[4] >= '1' && action[4] <= '6')
    {
        // kWPN_1..6: knife, pistol, rifle, grenade, binoculars, bolt.
        actor->SelectSlot(action[4] - '0');
        return true;
    }
    if (action == "use")
    {
        if (onUse)
            onUse();
        return true;
    }
    if (action == "wpn_reload")
    {
        actor->StartReload();
        return true;
    }
    if (action == "wpn_firemode_next")
        return actor->weapon.NextFireMode() || true;
    if (action == "wpn_firemode_prev")
        return actor->weapon.PrevFireMode() || true;
    return false;
}

void GameUi::OnFrame()
{
    if (hud && hudVisible && !AnyDialog())
        hud->Update();
    DialogHolder::OnFrame();
}

void GameUi::Render()
{
    if (hud && hudVisible && !AnyDialog())
        hud->Draw();
    DoRenderDialogs();
}
} // namespace noolith::ui
