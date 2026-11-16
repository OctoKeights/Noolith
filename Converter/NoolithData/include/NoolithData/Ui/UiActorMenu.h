#pragma once

// The inventory (OpenXRay xrGame/ui/UIActorMenu*, Call of Pripyat's actor_menu.xml; inventory
// mode): the slots (pistol, rifle, outfit, helmet, detector), the belt of artefacts, the backpack,
// the quick slots, the side where items are dropped; items moved by dragging or double clicking,
// the right click's menu (CUIPropertiesBox), the item's description when the mouse rests on it
// (CUIItemInfo), the actor's state (ui_actor_state_wnd), weight and money. Plain C++, no Unreal:
// it works on a game::Actor.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiDialog.h"
#include "NoolithData/Ui/UiDragDrop.h"

#include <array>
#include <functional>
#include <string>
#include <vector>

namespace noolith::game
{
class Actor;
struct Item;
} // namespace noolith::game

namespace noolith::ui
{
class XmlReader;

/** CUIInventoryCellItem: an inventory item's icon (an ammo box shows its rounds). */
class InventoryCellItem : public CellItem
{
public:
    NOOLITH_DATA_API explicit InventoryCellItem(game::Item* item);
    game::Item* Item() const { return static_cast<game::Item*>(data); }
    NOOLITH_DATA_API bool EqualTo(const CellItem* other) const override;
    NOOLITH_DATA_API void UpdateItemText() override;
    NOOLITH_DATA_API float ConditionValue() const override;
};

/** CUIPropertiesBox: the right click's menu of actions. */
class PropertiesBox : public FrameWindow
{
public:
    NOOLITH_DATA_API PropertiesBox();
    /** From actor_menu.xml's properties_box (texture, the list's fonts and item height). */
    NOOLITH_DATA_API void Init(const XmlReader& xml);
    NOOLITH_DATA_API void RemoveAll();
    NOOLITH_DATA_API void AddItem(const std::string& stringId, int tag, void* data = nullptr);
    /** Shows it at a point (UI space), inside a rectangle. */
    NOOLITH_DATA_API void ShowAt(const Rect& parentRect, const Vec2& point);
    NOOLITH_DATA_API void Hide();
    bool Empty() const { return items.empty(); }
    int ClickedTag() const { return clickedTag; }
    void* ClickedData() const { return clickedData; }

    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void Draw() override;

private:
    struct Entry
    {
        std::string text;
        int tag;
        void* data;
    };
    std::vector<Entry> items;
    const Font* font = nullptr;
    Color color = 0xFF969696, colorSelected = 0xFFDCDCDC;
    float itemHeight = 18.0f, left = 20.0f, right = 10.0f, top = 10.0f, bottom = 10.0f;
    int hovered = -1;
    int clickedTag = -1;
    void* clickedData = nullptr;
};

/** CUIItemInfo: what an item is (name, weight, cost, description), shown by the cursor. */
class ItemInfoWnd : public Window
{
public:
    NOOLITH_DATA_API ItemInfoWnd();
    NOOLITH_DATA_API bool Init();
    NOOLITH_DATA_API void SetItem(const game::Item* item, const game::Actor* actor);
    float delayMs = 810.0f;
    NOOLITH_DATA_API void Draw() override;

private:
    FrameWindow* frame = nullptr;
    Static* name = nullptr;
    Static* weight = nullptr;
    Static* cost = nullptr;
    Static* line = nullptr;
    Static* description = nullptr;
    Vec2 descriptionPos;
    float descriptionWidth = 265.0f;
};

/**
 * Someone else's things for the search window: a body's (a CInventoryOwner) or a box's
 * (CInventoryBox), CUIActorMenu's m_pPartnerInvOwner or m_pInvBox in its dead body search mode. The
 * host keeps the items and moves them (move_item_from_to); the window shows what Items() gives.
 */
class SearchPartner
{
public:
    virtual ~SearchPartner() = default;
    /** A person's name, community and portrait (a UI texture id); a box has none and shows no character info. */
    std::string name, community, icon;
    bool person = true;
    /** What can be taken, as it is now. */
    virtual std::vector<game::Item*> Items() = 0;
    /** One of Items() goes to the actor. */
    virtual void Take(game::Item* item) = 0;
    /** One of the actor's items goes to them; false if they take nothing (deadbody_can_take_status, a box's can_take). */
    virtual bool Give(game::Item* item) = 0;
};

/**
 * A trader for the trade window (CUIActorMenu's mmTrade: m_pPartnerInvOwner with its CTrade and
 * trade parameters). The host answers for their things, money and prices, and makes the deal.
 */
class TradePartner
{
public:
    virtual ~TradePartner() = default;
    std::string name, community, icon;
    /** What they offer, as it is now (CInventory::AddAvailableItems for trade). */
    virtual std::vector<game::Item*> Items() = 0;
    /** Their money; negative: without end (InfinitiveMoney), shown as "---". */
    virtual int Money() = 0;
    /** CTrade::GetItemPrice: what they pay for one of the actor's items (theyBuy), or ask for one of theirs. */
    virtual int Price(const game::Item* item, bool theyBuy) = 0;
    /** The first checks of CanMoveToPartner: the item can be traded, they buy its kind, in its condition. */
    virtual bool Buys(const game::Item* item) = 0;
    /** What they carry and what they can (CalcTotalWeight, MaxCarryWeight). */
    virtual float Weight() = 0;
    virtual float MaxWeight() = 0;
    /**
     * The deal (CTrade::TransferItem for each item, OnPerformTrade): the actor's items go to
     * them, theirs to the actor, and the money with them (what the actor is paid and pays).
     */
    virtual void Perform(const std::vector<game::Item*>& fromActor, const std::vector<game::Item*>& toActor, int actorGets, int actorPays) = 0;
};

/** The inventory window; with a partner the search window or the trade window (CUIActorMenu's mmInventory, mmDeadBodySearch and mmTrade). */
class ActorMenu : public DialogWnd
{
public:
    NOOLITH_DATA_API ActorMenu();
    NOOLITH_DATA_API ~ActorMenu() override;

    /** Builds it from actor_menu.xml (and actor_menu_item.xml). False if the file isn't there. */
    NOOLITH_DATA_API bool Init();
    NOOLITH_DATA_API void SetActor(game::Actor* a);
    /** The lists again from the actor's inventory (after it changed outside). */
    NOOLITH_DATA_API void UpdateContents();
    /**
     * The search window on a body or a box (set before it's shown); nullptr: the inventory. The
     * partner must stay until the window is hidden or another is set.
     */
    NOOLITH_DATA_API void SetSearch(SearchPartner* partner);
    SearchPartner* Search() const { return search; }
    /** The trade window with a trader (set before it's shown); nullptr: the inventory. */
    NOOLITH_DATA_API void SetTrade(TradePartner* partner);
    TradePartner* Trade() const { return trade; }
    /** A deal that can't be made: the text's id and the HUD message's ("not_enough_money_actor", "not_enough_money_mine"). */
    std::function<void(const std::string& text, const std::string& customStatic)> showMessage;

    /** A sound ("interface\inv_slot", a sound path without extension) for the host to play. */
    std::function<void(const std::string& sound)> playSound;
    /** An item dropped out of the inventory (as it was: its rounds, condition), for the world. */
    std::function<void(const game::Item& item)> onDrop;
    /** The inventory key (DIK code), which closes it too. */
    int inventoryKey = 0;

    NOOLITH_DATA_API void Show(bool show) override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    bool StopAnyMove() const override { return true; }

private:
    enum ListId
    {
        PistolList,
        AutomaticList,
        OutfitList,
        HelmetList,
        DetectorList,
        BeltList,
        BagList,
        TrashList,
        QuickList,
        DeadBodyList,
        ActorTradeList,
        ActorTradeBagList,
        PartnerTradeList,
        PartnerBagList,
        ListCount
    };

    void Clear();
    void AddToList(ListId id, game::Item* item);
    ListId ListOf(const DragDropList* list) const;
    game::Item* ItemOf(Window* sender) const;
    void OnItemDrop(InventoryCellItem* item, DragDropList* target);
    void OnItemDbClick(InventoryCellItem* item);
    void ShowProperties(InventoryCellItem* item);
    void OnProperty();
    void UpdateInfo();
    void PlayActionSound(const char* which);
    bool ToSlot(game::Item* item, int slot);
    bool ToRuck(game::Item* item);
    bool ToBelt(game::Item* item);
    bool Use(game::Item* item);
    void Drop(game::Item* item, bool all);
    int QuickSlotAt(const Vec2& absPos) const;
    void ApplyMode();
    bool TakeFromPartner(game::Item* item);
    bool ToDeadBodyBag(game::Item* item);
    void TakeAllFromPartner();
    bool Known(const game::Item* item) const;
    void Forget();
    bool PartnerHas(const game::Item* item) const;
    bool CanMoveToPartner(const game::Item* item) const;
    bool ToActorTrade(game::Item* item);
    bool ToPartnerTrade(game::Item* item);
    void UpdatePrices();
    void PerformTrade(bool buy, bool sell);
    static bool Offered(const std::vector<game::Item*>& offer, const game::Item* item);
    static void Withdraw(std::vector<game::Item*>& offer, const game::Item* item);

    game::Actor* actor = nullptr;
    std::array<DragDropList*, ListCount> lists{};
    std::array<ProgressBar*, 4> slotConditions{}; // pistol, rifle, outfit, helmet
    std::array<Static*, 4> quickTexts{};
    Static* name = nullptr;
    Static* community = nullptr;
    Static* icon = nullptr;
    Static* money = nullptr;
    Static* weight = nullptr;
    Static* weightMax = nullptr;
    Button3t* exitButton = nullptr;
    // The search window's own parts.
    SearchPartner* search = nullptr;
    Static* leftBackground = nullptr;
    Window* partnerInfo = nullptr;
    Static* partnerName = nullptr;
    Static* partnerCommunity = nullptr;
    Static* partnerIcon = nullptr;
    Color partnerDeadColor = 0xFFFFFFFFu;
    Static* partnerWeightCaption = nullptr;
    Static* partnerWeight = nullptr;
    Button3t* takeAllButton = nullptr;
    // The trade window's.
    TradePartner* trade = nullptr;
    std::vector<game::Item*> actorOffer, partnerOffer; // what lies in the two trade lists
    Static* partnerMoney = nullptr;
    struct TradeBar
    {
        Window* wnd = nullptr;
        Static* price = nullptr;
        Static* weight = nullptr;
    };
    TradeBar actorBar, partnerBar;
    Button3t* buyButton = nullptr;
    Button3t* sellButton = nullptr;
    // ui_actor_state_wnd
    ProgressBar* healthState = nullptr;
    std::array<Static*, 3> bleedingIcons{};
    std::array<Static*, 3> radiationIcons{};
    struct Sensor
    {
        ProgressBar* progress = nullptr;
        Static* icon = nullptr;
        float magnitude = 100.0f;
    };
    std::array<Sensor, 8> sensors{}; // radia, acid, shock, fire, psi, wound, fire_wound, power
    PropertiesBox* properties = nullptr;
    ItemInfoWnd* itemInfo = nullptr;
    game::Item* focused = nullptr;
    game::Item* propertiesItem = nullptr;
    std::uint32_t focusTime = 0;
    std::array<std::string, 10> sounds; // open, close, to slot, to belt, to ruck, properties, drop, attach, detach, use
    bool dirty = false;

    // Shadow of Chernobyl has no actor_menu.xml: its inventory (inventory_new.xml), body search
    // (carbody_new.xml) and trade (trade.xml) are three windows of their own (CUIInventoryWnd,
    // CUICarBodyWnd, CUITradeWnd). Here they are three layouts of this one window, shown by mode.
    bool InitSoc();
    struct SocMode
    {
        Window* wnd = nullptr;
        Static* name = nullptr;
        Static* community = nullptr;
        Static* icon = nullptr;
        Window* partnerInfo = nullptr;
        Static* partnerName = nullptr;
        Static* partnerCommunity = nullptr;
        Static* partnerIcon = nullptr;
        Static* money = nullptr;
        Button3t* exit = nullptr;
        DragDropList* bag = nullptr;
    };
    bool socLayout = false;
    std::array<SocMode, 3> socModes{}; // inventory, search, trade
};
} // namespace noolith::ui
