#pragma once

// The inventory's drag and drop lists (OpenXRay xrGame/ui/UIDragDropListEx, UICellItem,
// UICellContainer): a grid of cells holding cell items of their grid size (similar ones grouped
// with a count), placed in the first free room or where dropped, scrolling when it grows; an item
// dragged from one list and dropped on another or on itself. Plain C++, no Unreal.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiControls.h"

#include <string>
#include <vector>

namespace noolith::ui
{
class DragDropList;

struct Vec2i
{
    int x = 0, y = 0;
    Vec2i() = default;
    Vec2i(int ix, int iy) : x(ix), y(iy) {}
    bool operator==(const Vec2i& o) const { return x == o.x && y == o.y; }
};

/** CUICellItem: an item's icon in a list, with the similar ones it groups (shown as "xN"). */
class CellItem : public Static
{
public:
    NOOLITH_DATA_API CellItem();
    NOOLITH_DATA_API ~CellItem() override;

    void* data = nullptr; // what it stands for (a game::Item)
    Vec2i gridSize{1, 1};

    DragDropList* OwnerList() const { return ownerList; }
    void SetOwnerList(DragDropList* list) { ownerList = list; }

    /** Two items group when this says so (the same section and condition, for inventory items). */
    NOOLITH_DATA_API virtual bool EqualTo(const CellItem* other) const;
    NOOLITH_DATA_API void PushChild(CellItem* child);
    /** Takes a grouped one out (needed, or the last); the data moves so that `needed` stays this one's. */
    NOOLITH_DATA_API CellItem* PopChild(CellItem* needed);
    NOOLITH_DATA_API bool HasChild(const CellItem* child) const;
    std::size_t ChildsCount() const { return childs.size(); }
    const std::vector<CellItem*>& Childs() const { return childs; }
    /** The count text ("x3"), or a subclass's own (rounds in an ammo box). */
    NOOLITH_DATA_API virtual void UpdateItemText();
    /** Shows a text in the count's place (empty hides it). */
    NOOLITH_DATA_API void SetCountText(const std::string& text);
    /** The condition bar's fill (0..1), or a negative value for none. */
    virtual float ConditionValue() const { return -1.0f; }

    bool selected = false;
    bool mark = false;
    bool destroyChilds = true;

    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void Draw() override;
    /** Draws the icon at a rectangle (UI units), turned a quarter for vertical lists. */
    NOOLITH_DATA_API virtual void DrawIcon(const Rect& rect, bool turned, Color color);

    /** The count's static (cell_item_text of actor_menu_item.xml) and the condition bar. */
    NOOLITH_DATA_API void InitDecorations();

protected:
    DragDropList* ownerList = nullptr;
    std::vector<CellItem*> childs;
    Static* countText = nullptr;
    ProgressBar* conditionBar = nullptr;
};

/** CUIDragDropListEx with its CUICellContainer. */
class DragDropList : public Window
{
public:
    NOOLITH_DATA_API explicit DragDropList(const char* windowName = "CUIDragDropListEx");
    NOOLITH_DATA_API ~DragDropList() override;

    // Set up (CUIXmlInit::InitDragDropListEx)
    NOOLITH_DATA_API void InitDragDropList(const Vec2& pos, const Vec2& size);
    NOOLITH_DATA_API void SetCellSize(const Vec2i& s);
    NOOLITH_DATA_API void SetCellsSpacing(const Vec2i& s);
    NOOLITH_DATA_API void SetStartCellsCapacity(const Vec2i& c);
    NOOLITH_DATA_API void SetCellsCapacity(const Vec2i& c);
    const Vec2i& CellSize() const { return cellSize; }
    const Vec2i& CellsSpacing() const { return cellSpacing; }
    const Vec2i& CellsCapacity() const { return capacity; }
    bool autoGrow = false;
    bool grouping = false;
    bool customPlacement = true;
    bool verticalPlacement = false;
    bool alwaysShowScroll = false;
    bool conditionBar = false;
    bool virtualCells = false;
    int virtualAlignX = 0; // 0 left, 1 centre, 2 right
    int virtualAlignY = 0;
    Color backColor = kWhite;
    /** Shown behind the cells while an item that fits is dragged (the slots' _highlight statics), one per cell spacing apart. */
    Static* highlighter = nullptr;
    Vec2 highlighterSpacing;
    /** Drawn over the cells past the capacity up to maxCapacity (the belt's locked cells). */
    Static* blocker = nullptr;
    Vec2 blockerSpacing;
    Vec2i maxCapacity{0, 0};

    // Items
    /** Anywhere it fits (grouped with a similar one when grouping), growing if it can. */
    NOOLITH_DATA_API void SetItem(CellItem* item);
    /** At the cell under a point (UI space), when custom placement allows it and there's room. */
    NOOLITH_DATA_API void SetItem(CellItem* item, const Vec2& absPos);
    NOOLITH_DATA_API bool CanSetItem(const CellItem* item) const;
    /** Out of the list (a grouped one comes out of its group unless forceRoot). The item's still alive. */
    NOOLITH_DATA_API CellItem* RemoveItem(CellItem* item, bool forceRoot);
    NOOLITH_DATA_API void ClearAll(bool destroy);
    NOOLITH_DATA_API std::size_t ItemsCount() const;
    NOOLITH_DATA_API CellItem* GetItemIdx(std::size_t index) const;
    /** The item or a group holding it is in this list. */
    NOOLITH_DATA_API bool IsOwner(const CellItem* item) const;
    /** Every item in the list, groups opened up. */
    NOOLITH_DATA_API std::vector<CellItem*> AllItems() const;
    NOOLITH_DATA_API void Compact();
    NOOLITH_DATA_API Vec2i PickCell(const Vec2& absPos) const;

    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;

    // The item being dragged (one at a time), where it was grabbed, and the list under it.
    NOOLITH_DATA_API static CellItem* DragItem();
    NOOLITH_DATA_API static DragDropList* DragTarget();
    NOOLITH_DATA_API static void StartDrag(CellItem* item);
    NOOLITH_DATA_API static void EndDrag();
    /** Follows the cursor: the list under it (from candidates) becomes the target. */
    NOOLITH_DATA_API static void UpdateDrag(const std::vector<DragDropList*>& candidates);
    /** Draws the dragged item at the cursor. */
    NOOLITH_DATA_API static void DrawDragItem();

private:
    class Container;
    Container* container = nullptr;
    ScrollBar* scroll = nullptr;
    Vec2i cellSize{41, 41};
    Vec2i cellSpacing{0, 0};
    Vec2i capacity{0, 0};
    Vec2i startCapacity{0, 0};
    std::vector<CellItem*> cells; // capacity.x * capacity.y, the item covering each
    bool forwarding = false;      // an item's event is with the message target now

    Vec2i ItemCells(const CellItem* item) const; // the grid size as placed (turned for vertical lists)
    bool ValidCell(const Vec2i& p) const;
    CellItem*& CellAt(const Vec2i& p);
    CellItem* CellAt(const Vec2i& p) const;
    bool IsRoomFree(const Vec2i& pos, const Vec2i& size) const;
    bool FindFreeCell(const Vec2i& size, Vec2i& out);
    void PlaceItemAtPos(CellItem* item, const Vec2i& pos);
    Vec2i ItemPos(const CellItem* item) const;
    CellItem* FindSimilar(const CellItem* item) const;
    void Grow();
    void ReinitSize();
    void ReinitScroll();
    Rect ClientArea() const; // absolute
};
} // namespace noolith::ui
