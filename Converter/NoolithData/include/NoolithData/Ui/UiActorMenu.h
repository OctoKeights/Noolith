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

/** The inventory window. */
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
};
} // namespace noolith::ui
