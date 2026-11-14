#include "NoolithData/Ui/UiGame.h"

#include "NoolithData/Game/Actor.h"
#include "NoolithData/Ui/UiActorMenu.h"
#include "NoolithData/Ui/UiHud.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiMessages.h"
#include "NoolithData/Ui/UiPda.h"
#include "NoolithData/Ui/UiTalk.h"
#include "NoolithData/Ui/UiXml.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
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
    talkWnd = std::make_unique<TalkWnd>();
    if (!talkWnd->Init())
        talkWnd.reset();
    messages = std::make_unique<MessagesWnd>();
    if (!messages->Init())
        messages.reset();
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
bool GameUi::IsTalkShown() const { return talkWnd && IsDialogOpen(talkWnd.get()); }

bool GameUi::ShowTalk(game::Talk* talk, const std::string& ourName, const std::string& othersName, bool breakDisabled, bool trade)
{
    if (!talkWnd || !talk)
        return false;
    ReleaseWeapon();
    if (IsInventoryShown())
        StopDialog(actorMenu.get());
    if (IsPdaShown())
        StopDialog(pda.get());
    talkWnd->SetTalk(talk, ourName, othersName, breakDisabled, trade);
    if (!IsTalkShown())
        StartDialog(talkWnd.get(), true);
    return true;
}

void GameUi::AddNews(const game::GameNews& news)
{
    if (messages)
        messages->AddNews(news);
}

void GameUi::HideTalk()
{
    if (!talkWnd)
        return;
    if (IsTalkShown())
        StopDialog(talkWnd.get());
    talkWnd->SetTalk(nullptr, std::string(), std::string(), false, false);
}

void GameUi::ReleaseWeapon()
{
    // A dialog over the game takes the keys: the trigger and the zoom let go (X-Ray's IR_OnDeactivate).
    if (!actor)
        return;
    actor->weapon.SetTrigger(false);
    actor->weapon.SetTrigger2(false);
    actor->weapon.SetZoomed(false);
}

bool GameUi::IsSearchShown() const { return IsInventoryShown() && actorMenu->Search() != nullptr; }

bool GameUi::IsTradeShown() const { return IsInventoryShown() && actorMenu->Trade() != nullptr; }

void GameUi::ShowTrade(TradePartner* partner)
{
    if (!actorMenu || !partner)
        return;
    if (IsInventoryShown())
        StopDialog(actorMenu.get());
    if (IsPdaShown())
        StopDialog(pda.get());
    ReleaseWeapon();
    if (actorMenu->Search())
    {
        actorMenu->SetSearch(nullptr);
        if (onSearchClosed)
            onSearchClosed();
    }
    actorMenu->SetTrade(partner);
    // A deal that can't be made says so on the HUD for two seconds (CUIActorMenu::ShowMessage).
    actorMenu->showMessage = [this](const std::string&, const std::string& customStatic) {
        if (CustomStatic* message = AddCustomStatic(customStatic, true))
            message->endTime = TimeGlobalSeconds() + 2.0f;
    };
    if (bindings)
        actorMenu->inventoryKey = bindings->Key("inventory", 0);
    // Over the talk, which stays under it.
    StartDialog(actorMenu.get(), true);
}

void GameUi::ShowSearch(SearchPartner* partner)
{
    if (!actorMenu || !partner)
        return;
    if (IsInventoryShown())
        ShowInventory(false);
    if (actorMenu->Trade())
    {
        actorMenu->SetTrade(nullptr);
        if (onTradeClosed)
            onTradeClosed();
    }
    actorMenu->SetSearch(partner);
    ShowInventory(true);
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
    // kSCORES: the active task over the screen while the key is held.
    if (action == "scores")
    {
        ShowTask(down);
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
        {
            // CActor::IR_OnKeyboardPress: what was used, on the HUD ("Item used: ...").
            const game::Item* item = actor->QuickSlotItem(index);
            const std::string name = item && item->info ? item->info->name : std::string();
            if (actor->UseQuickSlot(index))
                if (CustomStatic* used = AddCustomStatic("item_used", true))
                {
                    const bool strings = HasUI();
                    used->wnd->SetText((strings ? UI().strings.Translate("st_item_used") : std::string("st_item_used")) + ": " + (strings ? UI().strings.Translate(name) : name));
                    if (used->endTime < 0.0f)
                        used->endTime = TimeGlobalSeconds() + 3.0f; // (the older games' layout gives it no ttl)
                }
        }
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
    if (action == "night_vision")
    {
        if (onNightVision)
            onNightVision();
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
    // A search that has closed (its Back button, Escape, a talk or the PDA over it): the window
    // is the inventory again the next time, and the host hears of it once.
    if (actorMenu && actorMenu->Search() && !IsDialogOpen(actorMenu.get()))
    {
        actorMenu->SetSearch(nullptr);
        if (onSearchClosed)
            onSearchClosed();
    }
    if (actorMenu && actorMenu->Trade() && !IsDialogOpen(actorMenu.get()))
    {
        actorMenu->SetTrade(nullptr);
        if (onTradeClosed)
            onTradeClosed();
    }
    UpdateScope();
    if (hud && hudVisible && !AnyDialog())
        hud->Update();
    DialogHolder::OnFrame();
    if (messages)
        messages->Update();
    // CUIGameCustom::OnFrame: the custom statics past their end time go.
    const float now = TimeGlobalSeconds();
    for (auto it = customStatics.begin(); it != customStatics.end();)
        if ((*it)->IsActual(now))
        {
            (*it)->wnd->Update();
            ++it;
        }
        else
            it = customStatics.erase(it);
}

void GameUi::Render()
{
    // CUIGameCustom::Render: the custom statics, then the HUD and the dialogs.
    if (hudVisible)
        for (const std::unique_ptr<CustomStatic>& s : customStatics)
            s->wnd->Draw();
    // CUIGameCustom::Render: the item in hand's UI (the scope), under the indicators, which a scope hides.
    if (scopeShown && scopeWnd && !AnyDialog())
        scopeWnd->Draw();
    if (hud && hudVisible && !AnyDialog() && !scopeShown)
        hud->Draw();
    if (messages && hudVisible && !AnyDialog())
        messages->Draw();
    DoRenderDialogs();
}

void GameUi::SetActiveTaskTexts(const std::string& storylineTitle, const std::string& storylineDescription, const std::string& additionalTitle,
    const std::string& additionalDescription)
{
    taskTitle[0] = storylineTitle;
    taskDescription[0] = storylineDescription;
    taskTitle[1] = additionalTitle;
    taskDescription[1] = additionalDescription;
    if (taskShown)
        ShowTask(true);
}

void GameUi::ShowTask(bool show)
{
    // CUIGameSP: kSCORES down shows the tasks, the key let go takes them off (as a talk starting does).
    RemoveCustomStatic("main_task");
    RemoveCustomStatic("secondary_task");
    taskShown = show;
    if (!show)
        return;
    auto text = [](const std::string& id) { return HasUI() ? UI().strings.Translate(id) : id; };
    CustomStatic* first = AddCustomStatic("main_task", true);
    if (!first)
        return;
    const bool one = !taskTitle[0].empty(), two = !taskTitle[1].empty();
    if (!one && !two)
    {
        first->wnd->SetText(text("st_no_active_task"));
        return;
    }
    const int shown = one ? 0 : 1;
    first->wnd->SetText(text(taskTitle[shown]));
    if (CustomStatic* second = AddCustomStatic("secondary_task", true))
        second->wnd->SetText(text(one && two ? taskTitle[1] : taskDescription[shown]));
}

void GameUi::ShowMoveAttempt(bool wantsToMove)
{
    if (!actor || !wantsToMove || actor->condition.IsDead())
        return;
    if (actor->condition.IsCantWalk())
        AddCustomStatic("cant_walk", true);
    else if (actor->inventory.TotalWeight() > actor->MaxCarryWeight())
        AddCustomStatic("cant_walk_weight", true);
}

void GameUi::UpdateScope()
{
    // CWeapon::render_item_ui_query: zoomed, with a scope picture, and done turning to the eye.
    const game::Item* item = actor && !actor->condition.IsDead() ? actor->ActiveItem() : nullptr;
    const game::WeaponParams* params = item && actor->weapon.BoundItem() == item ? actor->weapon.Params() : nullptr;
    const game::WeaponParams::Scope* scope = params && actor->weapon.Zoomed() ? params->AttachedScope(item->addons) : nullptr;
    if (!scope || scope->texture.empty() || AnyDialog())
    {
        scopeShown = false;
        zoomedSince = -1.0f;
        return;
    }
    const float now = TimeGlobalSeconds();
    if (zoomedSince < 0.0f)
        zoomedSince = now;
    if (scope->texture != scopeTexture || !scopeWnd)
    {
        scopeTexture = scope->texture;
        scopeWnd = std::make_unique<Window>();
        if (!scopesXmlTried)
        {
            scopesXmlTried = true;
            auto xml = std::make_unique<XmlReader>();
            if (HasUI() && UI().LoadXml(*xml, "scopes.xml"))
                scopesXml = std::move(xml);
        }
        if (scopesXml && scopesXml->NavigateToNode(scopeTexture))
        {
            // CWeapon::LoadScope: the window and its statics as scopes.xml lays them out.
            XmlInit::InitWindow(*scopesXml, scopeTexture, 0, scopeWnd.get(), false);
            XmlInit::InitAutoStaticGroup(*scopesXml, scopeTexture, 0, scopeWnd.get());
        }
        else
        {
            // Shadow of Chernobyl's CUIStaticItem: the texture file stretched over the screen.
            scopeWnd->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
            auto picture = std::make_unique<Static>();
            picture->SetWndRect(Rect(0.0f, 0.0f, 1024.0f, 768.0f));
            picture->InitTexture(scopeTexture);
            picture->SetStretchTexture(true);
            picture->SetAutoDelete(true);
            scopeWnd->AttachChild(picture.release());
        }
    }
    scopeShown = now - zoomedSince >= params->zoomRotateTime;
    if (scopeShown)
        scopeWnd->Update();
}

void GameUi::ShowWeaponFrame(bool misfire, bool emptyClick)
{
    // CWeaponMagazined::FireStart / FireEnd: the actor's jammed weapon says so on the HUD.
    if (misfire || (emptyClick && actor && actor->weapon.IsMisfire()))
        AddCustomStatic("gun_jammed", true);
}

CustomStatic* GameUi::AddCustomStatic(const std::string& id, bool singleInstance)
{
    if (singleInstance)
        if (CustomStatic* shown = GetCustomStatic(id))
            return shown;
    if (!messagesXmlTried)
    {
        messagesXmlTried = true;
        auto xml = std::make_unique<XmlReader>();
        if (HasUI() && UI().LoadXml(*xml, "ui_custom_msgs.xml"))
            messagesXml = std::move(xml);
    }
    auto s = std::make_unique<CustomStatic>();
    s->id = id;
    s->wnd = std::make_unique<Static>();
    s->wnd->SetWindowName(id);
    if (messagesXml && messagesXml->NavigateToNode(id))
    {
        XmlInit::InitStatic(*messagesXml, id, 0, s->wnd.get(), false);
        const float ttl = messagesXml->ReadAttribFlt(id, 0, "ttl", -1.0f);
        if (ttl > 0.0f)
            s->endTime = TimeGlobalSeconds() + ttl;
    }
    customStatics.push_back(std::move(s));
    return customStatics.back().get();
}

CustomStatic* GameUi::GetCustomStatic(const std::string& id) const
{
    for (const std::unique_ptr<CustomStatic>& s : customStatics)
        if (s->id == id)
            return s.get();
    return nullptr;
}

void GameUi::RemoveCustomStatic(const std::string& id)
{
    const auto it = std::find_if(customStatics.begin(), customStatics.end(), [&](const std::unique_ptr<CustomStatic>& s) { return s->id == id; });
    if (it != customStatics.end())
        customStatics.erase(it);
}
} // namespace noolith::ui
