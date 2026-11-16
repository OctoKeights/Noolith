#include "NoolithData/Ui/UiDragDrop.h"

#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <memory>

namespace noolith::ui
{
namespace
{
CellItem* gDragItem = nullptr;
DragDropList* gDragTarget = nullptr;
Vec2 gDragGrab;               // where in the item it was grabbed (UI units)
CellItem* gMouseSelected = nullptr; // the item the left button went down on

// actor_menu_item.xml, read once per context.
const XmlReader* CellItemXml()
{
    static std::unique_ptr<XmlReader> xml;
    static const Context* loadedFor = nullptr;
    if (!HasUI())
        return nullptr;
    if (!xml || loadedFor != &UI())
    {
        xml = std::make_unique<XmlReader>();
        loadedFor = &UI();
        if (!UI().LoadXml(*xml, "actor_menu_item.xml"))
        {
            xml.reset();
            return nullptr;
        }
    }
    return xml.get();
}
} // namespace

// --- CellItem ----------------------------------------------------------------------------------

CellItem::CellItem() : Static("Cell Item") { SetStretchTexture(true); }

CellItem::~CellItem()
{
    if (gMouseSelected == this)
        gMouseSelected = nullptr;
    if (gDragItem == this)
        DragDropList::EndDrag();
    if (destroyChilds)
        for (CellItem* c : childs)
            delete c;
}

void CellItem::InitDecorations()
{
    const XmlReader* xml = CellItemXml();
    if (!xml)
        return;
    if (xml->NavigateToNode("cell_item_text"))
    {
        countText = new Static("Text");
        countText->SetAutoDelete(true);
        AttachChild(countText);
        XmlInit::InitStatic(*xml, "cell_item_text", 0, countText, false);
        countText->Show(false);
    }
    for (const char* path : {"condition_progress_bar", "condition_progess_bar"})
        if (xml->NavigateToNode(path))
        {
            conditionBar = new ProgressBar("Condition");
            conditionBar->SetAutoDelete(true);
            AttachChild(conditionBar);
            XmlInit::InitProgressBar(*xml, path, 0, conditionBar);
            conditionBar->Show(false);
            break;
        }
}

bool CellItem::EqualTo(const CellItem* other) const
{
    return other && other->gridSize == gridSize;
}

void CellItem::PushChild(CellItem* child)
{
    if (!child || child == this)
        return;
    childs.push_back(child);
    child->SetOwnerList(ownerList);
    UpdateItemText();
}

CellItem* CellItem::PopChild(CellItem* needed)
{
    if (childs.empty())
        return nullptr;
    CellItem* popped = childs.back();
    childs.pop_back();
    // The one popped carries the data asked for; this one keeps standing for the rest.
    if (needed)
    {
        if (popped != needed)
            std::swap(popped->data, needed->data);
    }
    else
        std::swap(popped->data, data);
    popped->SetOwnerList(nullptr);
    UpdateItemText();
    popped->UpdateItemText();
    return popped;
}

bool CellItem::HasChild(const CellItem* child) const { return std::find(childs.begin(), childs.end(), child) != childs.end(); }

void CellItem::UpdateItemText()
{
    if (!countText)
        return;
    if (!childs.empty())
    {
        countText->SetText("x" + std::to_string(childs.size() + 1));
        countText->Show(true);
    }
    else
        countText->Show(false);
}

void CellItem::SetCountText(const std::string& text)
{
    if (!countText)
        return;
    countText->SetText(text);
    countText->Show(!text.empty());
}

bool CellItem::OnMouseAction(float x, float y, int mouseAction)
{
    cursorPos.set(x, y);
    Window* target = ownerList ? static_cast<Window*>(ownerList) : GetMessageTarget();
    switch (mouseAction)
    {
    case WINDOW_LBUTTON_DOWN:
        if (target)
            target->SendMessage(this, DRAG_DROP_ITEM_SELECTED);
        gMouseSelected = this;
        gDragGrab = cursorPos;
        return true;
    case WINDOW_MOUSE_MOVE:
        if (!gDragItem && gMouseSelected == this && HasUI() && UI().mouseDown[0] && target)
        {
            target->SendMessage(this, DRAG_DROP_ITEM_DRAG);
            return true;
        }
        break;
    case WINDOW_LBUTTON_DB_CLICK:
        gMouseSelected = nullptr;
        if (target)
            target->SendMessage(this, DRAG_DROP_ITEM_DB_CLICK);
        return true;
    case WINDOW_RBUTTON_DOWN:
        if (target)
            target->SendMessage(this, DRAG_DROP_ITEM_RBUTTON_CLICK);
        return true;
    case WINDOW_LBUTTON_UP:
        if (gMouseSelected == this)
        {
            gMouseSelected = nullptr;
            if (target)
                target->SendMessage(this, DRAG_DROP_ITEM_LBUTTON_CLICK);
            return true;
        }
        break;
    default: break;
    }
    return false;
}

void CellItem::Update()
{
    Static::Update();
    if (CursorOverWindow() && ownerList)
        ownerList->SendMessage(this, DRAG_DROP_ITEM_FOCUSED_UPDATE);
    if (conditionBar)
    {
        const float c = ownerList && ownerList->conditionBar ? ConditionValue() : -1.0f;
        if (c >= 0.0f)
        {
            // Under the item, as CUICellItem::UpdateConditionProgressBar places it.
            Vec2i cells = gridSize;
            if (ownerList && ownerList->verticalPlacement)
                std::swap(cells.x, cells.y);
            const float cellH = ownerList ? static_cast<float>(ownerList->CellSize().y + ownerList->CellsSpacing().y) : 41.0f;
            conditionBar->SetWndPos(Vec2(1.0f, cells.y * cellH - conditionBar->GetHeight() - 2.0f));
            conditionBar->SetProgressPos(std::ceil(c * 13.0f) / 13.0f);
            conditionBar->Show(true);
        }
        else
            conditionBar->Show(false);
    }
}

void CellItem::DrawIcon(const Rect& rect, bool turned, Color color)
{
    if (!item.HasTexture() || !HasUI())
        return;
    DrawQuad q;
    q.texture = item.Texture();
    q.texels = item.TextureRect();
    q.screen = rect;
    q.color = color;
    q.turn = turned ? 3 : 0; // CUICellItem: heading 90 degrees about the bottom left: the top of the icon to the left
    UI().AddQuad(std::move(q));
}

void CellItem::Draw()
{
    const Rect r = GetAbsoluteRect();
    DrawIcon(r, ownerList && ownerList->verticalPlacement, textureColor);
    Window::Draw();
}

// --- DragDropList ------------------------------------------------------------------------------

/** CUICellContainer: the window the items are children of (it scrolls). */
class DragDropList::Container : public Window
{
public:
    explicit Container(DragDropList* owner) : Window("CUICellContainer"), list(owner) {}
    void Draw() override {} // the list draws the cells and the items
    DragDropList* list;
};

DragDropList::DragDropList(const char* name) : Window(name)
{
    container = new Container(this);
    container->SetAutoDelete(true);
    AttachChild(container);
    scroll = new ScrollBar();
    scroll->SetAutoDelete(true);
    AttachChild(scroll);
}

DragDropList::~DragDropList()
{
    if (gDragTarget == this)
        gDragTarget = nullptr;
    if (gDragItem && gDragItem->OwnerList() == this)
        EndDrag();
    ClearAll(true);
}

void DragDropList::InitDragDropList(const Vec2& pos, const Vec2& size)
{
    SetWndPos(pos);
    SetWndSize(size);
    scroll->InitScrollBar(Vec2(size.x, 0.0f), size.y, false, "default");
    scroll->SetWndPos(Vec2(size.x - scroll->GetWidth(), 0.0f));
    scroll->SetStepSize(cellSize.y);
    scroll->Show(false);
}

void DragDropList::SetCellSize(const Vec2i& s)
{
    cellSize = s;
    scroll->SetStepSize(std::max(1, s.y));
    ReinitSize();
}

void DragDropList::SetCellsSpacing(const Vec2i& s)
{
    cellSpacing = s;
    ReinitSize();
}

void DragDropList::SetStartCellsCapacity(const Vec2i& c)
{
    startCapacity = c;
    SetCellsCapacity(c);
}

void DragDropList::SetCellsCapacity(const Vec2i& c)
{
    // Keep what's placed: the grid grows (rows are added at the bottom).
    std::vector<CellItem*> old = std::move(cells);
    const Vec2i oldCap = capacity;
    capacity = Vec2i(std::max(0, c.x), std::max(0, c.y));
    cells.assign(static_cast<std::size_t>(capacity.x * capacity.y), nullptr);
    for (int y = 0; y < std::min(oldCap.y, capacity.y); ++y)
        for (int x = 0; x < std::min(oldCap.x, capacity.x); ++x)
            cells[static_cast<std::size_t>(y * capacity.x + x)] = old[static_cast<std::size_t>(y * oldCap.x + x)];
    ReinitSize();
}

void DragDropList::ReinitSize()
{
    const float w = static_cast<float>((cellSize.x + cellSpacing.x) * capacity.x - cellSpacing.x);
    const float h = static_cast<float>((cellSize.y + cellSpacing.y) * capacity.y - cellSpacing.y);
    container->SetWndSize(Vec2(std::max(0.0f, w), std::max(0.0f, h)));
    ReinitScroll();
}

void DragDropList::ReinitScroll()
{
    const float over = container->GetHeight() - GetHeight();
    scroll->Show(alwaysShowScroll || over > 0.0f);
    scroll->SetRange(0, std::max(0, static_cast<int>(std::ceil(over))));
    scroll->SetPageSize(static_cast<int>(GetHeight()));
    if (scroll->GetScrollPos() > scroll->GetMaxRange())
        scroll->SetScrollPos(scroll->GetMaxRange());
    container->SetWndPos(Vec2(0.0f, -static_cast<float>(scroll->GetScrollPos())));
}

Rect DragDropList::ClientArea() const
{
    Rect r = GetAbsoluteRect();
    if (scroll->IsShown())
        r.x2 -= scroll->GetWidth();
    return r;
}

Vec2i DragDropList::ItemCells(const CellItem* item) const
{
    Vec2i s = item ? item->gridSize : Vec2i(1, 1);
    if (verticalPlacement)
        std::swap(s.x, s.y);
    return s;
}

bool DragDropList::ValidCell(const Vec2i& p) const { return p.x >= 0 && p.y >= 0 && p.x < capacity.x && p.y < capacity.y; }

CellItem*& DragDropList::CellAt(const Vec2i& p) { return cells[static_cast<std::size_t>(p.y * capacity.x + p.x)]; }

CellItem* DragDropList::CellAt(const Vec2i& p) const { return ValidCell(p) ? cells[static_cast<std::size_t>(p.y * capacity.x + p.x)] : nullptr; }

bool DragDropList::IsRoomFree(const Vec2i& pos, const Vec2i& size) const
{
    for (int x = pos.x; x < pos.x + size.x; ++x)
        for (int y = pos.y; y < pos.y + size.y; ++y)
            if (!ValidCell(Vec2i(x, y)) || CellAt(Vec2i(x, y)))
                return false;
    return true;
}

bool DragDropList::FindFreeCell(const Vec2i& size, Vec2i& out)
{
    for (int pass = 0; pass < 64; ++pass)
    {
        for (out.y = 0; out.y <= capacity.y - size.y; ++out.y)
            for (out.x = 0; out.x <= capacity.x - size.x; ++out.x)
                if (IsRoomFree(out, size))
                    return true;
        if (!autoGrow || size.x > capacity.x)
            break;
        Grow();
    }
    return false;
}

void DragDropList::Grow() { SetCellsCapacity(Vec2i(capacity.x, capacity.y + 1)); }

void DragDropList::PlaceItemAtPos(CellItem* item, const Vec2i& pos)
{
    const Vec2i cs = ItemCells(item);
    for (int x = 0; x < cs.x; ++x)
        for (int y = 0; y < cs.y; ++y)
            if (ValidCell(Vec2i(pos.x + x, pos.y + y)))
                CellAt(Vec2i(pos.x + x, pos.y + y)) = item;
    item->SetWndSize(Vec2(static_cast<float>(cellSize.x * cs.x), static_cast<float>(cellSize.y * cs.y)));
    if (!virtualCells)
        item->SetWndPos(Vec2(static_cast<float>((cellSpacing.x + cellSize.x) * pos.x), static_cast<float>((cellSpacing.y + cellSize.y) * pos.y)));
    else
    {
        Vec2 p;
        const float w = static_cast<float>(cs.x * (cellSpacing.x + cellSize.x)), h = static_cast<float>(cs.y * (cellSpacing.y + cellSize.y));
        if (virtualAlignX == 1)
            p.x = (GetWidth() - w) / 2.0f;
        else if (virtualAlignX == 2)
            p.x = GetWidth() - w;
        if (virtualAlignY == 1)
            p.y = (GetHeight() - h) / 2.0f;
        else if (virtualAlignY == 2)
            p.y = GetHeight() - h;
        item->SetWndPos(p);
    }
    item->SetOwnerList(this);
    for (CellItem* c : item->Childs())
        c->SetOwnerList(this);
    container->AttachChild(item);
    item->UpdateItemText();
}

Vec2i DragDropList::ItemPos(const CellItem* item) const
{
    for (int y = 0; y < capacity.y; ++y)
        for (int x = 0; x < capacity.x; ++x)
            if (CellAt(Vec2i(x, y)) == item)
                return Vec2i(x, y);
    return Vec2i(-1, -1);
}

CellItem* DragDropList::FindSimilar(const CellItem* item) const
{
    for (Window* w : container->GetChildWndList())
    {
        CellItem* c = static_cast<CellItem*>(w);
        if (c != item && c->EqualTo(item))
            return c;
    }
    return nullptr;
}

void DragDropList::SetItem(CellItem* item)
{
    if (!item)
        return;
    if (grouping && item->ChildsCount() == 0)
        if (CellItem* similar = FindSimilar(item))
        {
            similar->PushChild(item);
            item->SetOwnerList(this);
            return;
        }
    Vec2i pos;
    if (!FindFreeCell(ItemCells(item), pos))
    {
        if (!virtualCells)
        {
            // No room: it goes on top of the first cell rather than nowhere.
            pos = Vec2i(0, 0);
        }
        else
            pos = Vec2i(0, 0);
    }
    PlaceItemAtPos(item, pos);
}

void DragDropList::SetItem(CellItem* item, const Vec2& absPos)
{
    if (!item)
        return;
    if (customPlacement && !virtualCells)
    {
        const Vec2i cell = PickCell(absPos);
        if (ValidCell(cell) && IsRoomFree(cell, ItemCells(item)))
        {
            PlaceItemAtPos(item, cell);
            return;
        }
    }
    SetItem(item);
}

bool DragDropList::CanSetItem(const CellItem* item) const
{
    if (!item)
        return false;
    if (autoGrow || virtualCells)
        return true;
    if (grouping && FindSimilar(item))
        return true;
    const Vec2i s = ItemCells(item);
    for (int y = 0; y <= capacity.y - s.y; ++y)
        for (int x = 0; x <= capacity.x - s.x; ++x)
            if (IsRoomFree(Vec2i(x, y), s))
                return true;
    return false;
}

CellItem* DragDropList::RemoveItem(CellItem* item, bool forceRoot)
{
    if (!item)
        return nullptr;
    // One of a group: it comes out of the group.
    for (Window* w : container->GetChildWndList())
    {
        CellItem* root = static_cast<CellItem*>(w);
        if (root->HasChild(item))
            return root->PopChild(item);
    }
    if (!forceRoot && item->ChildsCount() > 0)
        return item->PopChild(nullptr);
    for (CellItem*& c : cells)
        if (c == item)
            c = nullptr;
    item->SetOwnerList(nullptr);
    container->DetachChild(item);
    return item;
}

void DragDropList::ClearAll(bool destroy)
{
    std::fill(cells.begin(), cells.end(), nullptr);
    while (!container->GetChildWndList().empty())
    {
        CellItem* c = static_cast<CellItem*>(container->GetChildWndList().back());
        container->DetachChild(c);
        if (gDragItem == c)
            EndDrag();
        if (destroy)
            delete c;
        else
            c->SetOwnerList(nullptr);
    }
    if (autoGrow)
        SetCellsCapacity(startCapacity);
}

std::size_t DragDropList::ItemsCount() const { return container->GetChildWndList().size(); }

CellItem* DragDropList::GetItemIdx(std::size_t index) const
{
    const auto& list = container->GetChildWndList();
    return index < list.size() ? static_cast<CellItem*>(list[index]) : nullptr;
}

bool DragDropList::IsOwner(const CellItem* item) const
{
    for (Window* w : container->GetChildWndList())
    {
        const CellItem* c = static_cast<const CellItem*>(w);
        if (c == item || c->HasChild(item))
            return true;
    }
    return false;
}

std::vector<CellItem*> DragDropList::AllItems() const
{
    std::vector<CellItem*> out;
    for (Window* w : container->GetChildWndList())
    {
        CellItem* c = static_cast<CellItem*>(w);
        out.push_back(c);
        for (CellItem* child : c->Childs())
            out.push_back(child);
    }
    return out;
}

void DragDropList::Compact()
{
    std::vector<CellItem*> items;
    for (Window* w : container->GetChildWndList())
        items.push_back(static_cast<CellItem*>(w));
    std::fill(cells.begin(), cells.end(), nullptr);
    for (CellItem* c : items)
        container->DetachChild(c);
    if (autoGrow)
        SetCellsCapacity(startCapacity);
    for (CellItem* c : items)
    {
        Vec2i pos;
        if (!FindFreeCell(ItemCells(c), pos))
            pos = Vec2i(0, 0);
        PlaceItemAtPos(c, pos);
    }
}

Vec2i DragDropList::PickCell(const Vec2& absPos) const
{
    const Rect r = container->GetAbsoluteRect();
    const float px = absPos.x - r.x1, py = absPos.y - r.y1;
    if (capacity.x <= 0 || capacity.y <= 0)
        return Vec2i(-1, -1);
    const Vec2i res(static_cast<int>(std::floor(px / (cellSize.x + cellSpacing.x * (capacity.x - 1) / static_cast<float>(capacity.x)))),
        static_cast<int>(std::floor(py / (cellSize.y + cellSpacing.y * (capacity.y - 1) / static_cast<float>(capacity.y)))));
    return ValidCell(res) ? res : Vec2i(-1, -1);
}

void DragDropList::Update()
{
    container->SetWndPos(Vec2(0.0f, -static_cast<float>(scroll->GetScrollPos())));
    Window::Update();
    if (highlighter)
        highlighter->Update();
}

void DragDropList::Draw()
{
    if (!HasUI())
        return;
    const Rect client = ClientArea();
    // A static drawn once (virtual cells) or once per cell, spacing apart (CUICellContainer::Draw).
    auto perCell = [&](Static* s, const Vec2& spacing, int x1, int x2, int y1, int y2) {
        if (virtualCells)
        {
            s->Draw();
            return;
        }
        const Vec2 old = s->GetWndPos();
        for (int x = x1; x < x2; ++x)
            for (int y = y1; y < y2; ++y)
            {
                s->SetWndPos(Vec2(old.x + spacing.x * x, old.y + spacing.y * y));
                s->Draw();
            }
        s->SetWndPos(old);
    };
    if (highlighter && highlighter->IsShown())
        perCell(highlighter, highlighterSpacing, 0, std::max(1, capacity.x), 0, std::max(1, capacity.y));

    // The cells (ui\ui_grid: four states side by side), the selected item's lighter.
    if (ColorA(backColor) > 0 && capacity.x > 0 && capacity.y > 0)
    {
        const Rect cr = container->GetAbsoluteRect();
        Vec2 gridSize = UI().textureSize ? UI().textureSize("ui\\ui_grid") : Vec2();
        if (gridSize.x <= 0.0f || gridSize.y <= 0.0f)
            gridSize = Vec2(256.0f, 64.0f);
        UI().PushScissor(client);
        for (int y = 0; y < capacity.y; ++y)
            for (int x = 0; x < capacity.x; ++x)
            {
                const float sx = cr.x1 + x * (cellSize.x + cellSpacing.x), sy = cr.y1 + y * (cellSize.y + cellSpacing.y);
                const Rect screen(sx, sy, sx + cellSize.x, sy + cellSize.y);
                if (!screen.Intersects(client))
                    continue;
                const CellItem* c = CellAt(Vec2i(x, y));
                const int mode = c ? (c->mark ? 2 : c->selected ? 1 : 0) : 0;
                DrawQuad q;
                q.texture = "ui\\ui_grid";
                q.screen = screen;
                q.texels = Rect(gridSize.x * 0.25f * mode, 0.0f, gridSize.x * 0.25f * (mode + 1), gridSize.y);
                q.color = backColor;
                UI().AddQuad(std::move(q));
            }
        UI().PopScissor();
    }
    UI().PushScissor(client);
    for (Window* w : container->GetChildWndList())
        if (w->IsShown() && w != gDragItem)
            w->Draw();
    UI().PopScissor();
    if (blocker && (maxCapacity.x > capacity.x || maxCapacity.y > capacity.y))
    {
        if (virtualCells)
            blocker->Draw();
        else
            perCell(blocker, blockerSpacing, maxCapacity.x > capacity.x ? capacity.x : maxCapacity.x - 1, maxCapacity.x,
                maxCapacity.y > capacity.y ? capacity.y : maxCapacity.y - 1, maxCapacity.y);
    }
    if (scroll->IsShown())
        scroll->Draw();
}

bool DragDropList::OnMouseAction(float x, float y, int mouseAction)
{
    if (mouseAction == WINDOW_MOUSE_WHEEL_DOWN || mouseAction == WINDOW_MOUSE_WHEEL_UP)
    {
        if (scroll->IsShown())
        {
            if (mouseAction == WINDOW_MOUSE_WHEEL_DOWN)
                scroll->TryScrollInc(true);
            else
                scroll->TryScrollDec(true);
            container->SetWndPos(Vec2(0.0f, -static_cast<float>(scroll->GetScrollPos())));
            return true;
        }
    }
    return Window::OnMouseAction(x, y, mouseAction);
}

void DragDropList::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == DRAG_DROP_ITEM_DRAG)
    {
        StartDrag(static_cast<CellItem*>(sender));
        return;
    }
    if (msg == SCROLLBAR_VSCROLL)
    {
        container->SetWndPos(Vec2(0.0f, -static_cast<float>(scroll->GetScrollPos())));
        return;
    }
    // Its items' events go to whoever handles the list (the actor menu), with the item as sender;
    // anything else is CUIWindow's broadcast to the children.
    auto* cell = dynamic_cast<CellItem*>(sender);
    if (cell && cell->OwnerList() == this)
    {
        // Handed back while it is being passed on (a target that doesn't take it sends it on to
        // its children, this list among them): it stops here, or it would go round without end.
        if (forwarding)
            return;
        if (Window* target = GetMessageTarget(); target && target != this)
        {
            forwarding = true;
            target->SendMessage(sender, msg, data);
            forwarding = false;
        }
        return;
    }
    Window::SendMessage(sender, msg, data);
}

CellItem* DragDropList::DragItem() { return gDragItem; }
DragDropList* DragDropList::DragTarget() { return gDragTarget; }

void DragDropList::StartDrag(CellItem* item)
{
    gDragItem = item;
    gDragTarget = item ? item->OwnerList() : nullptr;
}

void DragDropList::EndDrag()
{
    gDragItem = nullptr;
    gDragTarget = nullptr;
    gMouseSelected = nullptr;
}

void DragDropList::UpdateDrag(const std::vector<DragDropList*>& candidates)
{
    if (!gDragItem || !HasUI())
        return;
    gDragTarget = nullptr;
    for (DragDropList* l : candidates)
        if (l && l->IsShown() && l->GetAbsoluteRect().In(UI().cursor))
            gDragTarget = l;
}

void DragDropList::DrawDragItem()
{
    if (!gDragItem || !HasUI())
        return;
    // CUIDragItem: the icon at the cursor, the way it was grabbed, a little see-through.
    const DragDropList* from = gDragItem->OwnerList();
    const bool turned = from && from->verticalPlacement;
    Vec2 size = gDragItem->GetWndSize();
    const Vec2 grab = gDragGrab;
    const Rect r(UI().cursor.x - grab.x, UI().cursor.y - grab.y, UI().cursor.x - grab.x + size.x, UI().cursor.y - grab.y + size.y);
    gDragItem->DrawIcon(r, turned, (gDragItem->GetTextureColor() & 0x00FFFFFF) | 0xDC000000);
}

namespace XmlInit
{
bool InitDragDropList(const XmlReader& xml, const std::string& path, int index, DragDropList* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node || !w)
        return false;
    const Vec2 pos(xml.ReadAttribFlt(node, "x"), xml.ReadAttribFlt(node, "y"));
    const Vec2 size(xml.ReadAttribFlt(node, "width"), xml.ReadAttribFlt(node, "height"));
    w->SetCellSize(Vec2i(xml.ReadAttribInt(node, "cell_width"), xml.ReadAttribInt(node, "cell_height")));
    w->SetCellsSpacing(Vec2i(xml.ReadAttribInt(node, "cell_sp_x"), xml.ReadAttribInt(node, "cell_sp_y")));
    w->InitDragDropList(pos, size);
    InitAlignment(xml, path, index, w);
    w->SetStartCellsCapacity(Vec2i(xml.ReadAttribInt(node, "cols_num"), xml.ReadAttribInt(node, "rows_num")));
    w->autoGrow = xml.ReadAttribInt(node, "unlimited", 0) != 0;
    w->grouping = xml.ReadAttribInt(node, "group_similar", 0) != 0;
    w->customPlacement = xml.ReadAttribInt(node, "custom_placement", 1) != 0;
    w->verticalPlacement = xml.ReadAttribInt(node, "vertical_placement", 0) != 0;
    w->alwaysShowScroll = xml.ReadAttribInt(node, "always_show_scroll", 0) != 0;
    w->conditionBar = xml.ReadAttribInt(node, "condition_progress_bar", 0) != 0;
    w->virtualCells = xml.ReadAttribInt(node, "virtual_cells", 0) != 0;
    if (w->virtualCells)
    {
        auto align = [](const std::string& a, bool vertical) {
            if (a == "c")
                return 1;
            if (a == (vertical ? "b" : "r"))
                return 2;
            return 0;
        };
        w->virtualAlignY = align(xml.ReadAttrib(node, "vc_vert_align"), true);
        w->virtualAlignX = align(xml.ReadAttrib(node, "vc_horiz_align"), false);
    }
    w->backColor = GetColor(xml, node, kWhite);
    w->SetCellsCapacity(w->CellsCapacity()); // the scroll, now the size and flags are known
    return true;
}
} // namespace XmlInit
} // namespace noolith::ui
