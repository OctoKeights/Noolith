#pragma once

// The in-game UI (OpenXRay xrGame/UIGameCustom, UIGameSP): the HUD over the level, and the dialogs
// the game's keys open (the inventory, the PDA), as one dialog holder. Keys go through the
// player's bindings (inventory, active_jobs, quick_use_1..4, wpn_1..6, wpn_reload). Plain C++,
// no Unreal: the host draws its draw list and feeds it input.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"
#include "NoolithData/Ui/UiWindow.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace noolith::game
{
class Actor;
struct Item;
class Talk;
struct GameNews;
} // namespace noolith::game

namespace noolith::ui
{
class Hud;
class ActorMenu;
class SearchPartner;
class TradePartner;
class PdaWnd;
class TalkWnd;
class MessagesWnd;
class KeyBindings;
class XmlReader;

/**
 * A message on the HUD (SDrawStaticStruct): a static from ui_custom_msgs.xml, shown until endTime
 * (seconds of the scripts' time_global; below 0 for good). The scripts reach it as m_endTime and wnd().
 */
struct CustomStatic
{
    std::string id;
    std::unique_ptr<Static> wnd;
    float endTime = -1.0f;

    Static* Wnd() const { return wnd.get(); }
    bool IsActual(float now) const { return endTime < 0.0f || now < endTime; }
};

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
    /**
     * The talk window over a talk the game runs (CUIGameSP::StartTalk): the other dialogs close,
     * the weapon lets go. False if the game has no talk window. HideTalk closes it.
     */
    NOOLITH_DATA_API bool ShowTalk(game::Talk* talk, const std::string& ourName, const std::string& othersName, bool breakDisabled, bool trade);
    NOOLITH_DATA_API void HideTalk();
    NOOLITH_DATA_API bool IsTalkShown() const;
    /** News the actor received (CUIMainIngameWnd::ReceiveNews): onto the HUD's message list for its show time. */
    NOOLITH_DATA_API void AddNews(const game::GameNews& news);
    MessagesWnd* GetMessages() const { return messages.get(); }
    /**
     * What the actor's weapon did this frame, for the HUD: a jam, or the trigger pulled on a
     * jammed weapon, shows ui_custom_msgs.xml's "gun_jammed" for its ttl, once at a time
     * (CWeaponMagazined::FireStart and FireEnd).
     */
    NOOLITH_DATA_API void ShowWeaponFrame(bool misfire, bool emptyClick);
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
    /** kNIGHT_VISION: the night vision key (the host switches it if what's worn has one). */
    std::function<void()> onNightVision;

    Hud* GetHud() const { return hud.get(); }
    ActorMenu* GetActorMenu() const { return actorMenu.get(); }
    /**
     * The search window on a body or a box (CUIGameSP::StartCarBody); the partner must stay until
     * it's closed. onSearchClosed is called once when it has closed, however it did.
     */
    NOOLITH_DATA_API void ShowSearch(SearchPartner* partner);
    NOOLITH_DATA_API bool IsSearchShown() const;
    std::function<void()> onSearchClosed;
    /**
     * The trade window with a trader (CUIGameSP::StartTrade, the talk window's Trade button): over
     * the talk when one is on, which is there again when the trade closes. The partner must stay
     * until it's closed; onTradeClosed is called once then.
     */
    NOOLITH_DATA_API void ShowTrade(TradePartner* partner);
    NOOLITH_DATA_API bool IsTradeShown() const;
    std::function<void()> onTradeClosed;
    PdaWnd* GetPda() const { return pda.get(); }
    TalkWnd* GetTalkWnd() const { return talkWnd.get(); }

    /** Lets go of the weapon's trigger and zoom (a dialog or the menu takes the keys). */
    NOOLITH_DATA_API void ReleaseWeapon();

    /** The scripts' clock (time_global, ms): the custom statics' m_endTime counts in its seconds. */
    void SetTimeGlobal(std::uint32_t ms) { timeGlobal = ms; }
    float TimeGlobalSeconds() const { return static_cast<float>(timeGlobal) / 1000.0f; }

    /**
     * CUIGameCustom::AddCustomStatic: a new static laid out by ui_custom_msgs.xml's <id> (its ttl
     * sets the end time). With singleInstance, the one already shown is given back instead.
     */
    NOOLITH_DATA_API CustomStatic* AddCustomStatic(const std::string& id, bool singleInstance);
    /** The first static shown under the id, nullptr for none. */
    NOOLITH_DATA_API CustomStatic* GetCustomStatic(const std::string& id) const;
    /**
     * The active tasks for the key that shows them (kSCORES held: CUIGameSP::IR_UIOnKeyboardPress):
     * the storyline task's title as "main_task" and the additional one's as "secondary_task";
     * with only one, its description is the second line. String table ids or texts; empty for none.
     */
    NOOLITH_DATA_API void SetActiveTaskTexts(const std::string& storylineTitle, const std::string& storylineDescription, const std::string& additionalTitle,
        const std::string& additionalDescription);
    bool IsTaskShown() const { return taskShown; }
    /**
     * The actor tries to move this frame: when exhausted or carrying too much to walk, the HUD
     * says so ("cant_walk", "cant_walk_weight"; CActor::CanMove).
     */
    NOOLITH_DATA_API void ShowMoveAttempt(bool wantsToMove);
    /**
     * The scope's picture is over the screen: the actor aims a weapon whose scope has a texture
     * and the weapon has finished coming up to the eye (CWeapon::ZoomTexture, IsRotatingToZoom).
     * The HUD's indicators and the hands aren't drawn then (CWeapon::show_indicators).
     */
    bool IsScopeShown() const { return scopeShown; }
    const std::string& ScopeTexture() const { return scopeTexture; }
    /** Takes the first static shown under the id off the HUD. */
    NOOLITH_DATA_API void RemoveCustomStatic(const std::string& id);
    std::size_t CustomStaticCount() const { return customStatics.size(); }

private:
    std::vector<std::unique_ptr<CustomStatic>> customStatics;
    std::unique_ptr<XmlReader> messagesXml; // ui_custom_msgs.xml, read on first use
    bool messagesXmlTried = false;
    std::uint32_t timeGlobal = 0;
    // The scope (CWeapon::m_UIScope): the window of scopes.xml named by the texture, or, where
    // the game has no scopes.xml (Shadow of Chernobyl), the texture over the whole screen.
    void UpdateScope();
    std::unique_ptr<Window> scopeWnd;
    std::string scopeTexture;
    std::unique_ptr<XmlReader> scopesXml;
    bool scopesXmlTried = false, scopeShown = false;
    float zoomedSince = -1.0f;
    std::string taskTitle[2], taskDescription[2];
    bool taskShown = false;
    void ShowTask(bool show);

    std::unique_ptr<Hud> hud;
    std::unique_ptr<ActorMenu> actorMenu;
    std::unique_ptr<PdaWnd> pda;
    std::unique_ptr<TalkWnd> talkWnd;
    std::unique_ptr<MessagesWnd> messages;
    game::Actor* actor = nullptr;
    const KeyBindings* bindings = nullptr;
};
} // namespace noolith::ui
