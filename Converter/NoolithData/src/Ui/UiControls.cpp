#include "NoolithData/Ui/UiControls.h"

#include "NoolithData/Console.h"

#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace noolith::ui
{
namespace
{
int Floor(float v) { return static_cast<int>(std::floor(v)); }
constexpr int DIK_LEFT = 0xCB, DIK_RIGHT = 0xCD, DIK_RETURN = 0x1C, DIK_BACK = 0x0E, DIK_ESCAPE = 0x01, DIK_NUMPADENTER = 0x9C,
              DIK_DELETE = 0xD3, DIK_HOME = 0xC7, DIK_END = 0xCF, DIK_TAB = 0x0F;
} // namespace

// --- ScrollBar ---------------------------------------------------------------------------------

ScrollBar::ScrollBar(const char* name) : Window(name) {}
ScrollBar::~ScrollBar() = default;

void ScrollBar::InitScrollBar(const Vec2& pos, float length, bool inHorizontal, const std::string& profile)
{
    horizontal = inHorizontal;
    SetWndPos(pos);
    DetachAll();
    decButton = new Button3t("scroll_dec");
    incButton = new Button3t("scroll_inc");
    box = new Static("scroll_box");
    back = new FrameLine("scroll_back");
    for (Window* w : {static_cast<Window*>(back), static_cast<Window*>(decButton), static_cast<Window*>(incButton), static_cast<Window*>(box)})
    {
        w->SetAutoDelete(true);
        AttachChild(w);
    }
    XmlReader xml;
    const bool loaded = HasUI() && UI().LoadXml(xml, "scroll_bar.xml");
    const std::string p = profile.empty() ? "default" : profile;
    if (loaded && xml.NodeExist(p))
    {
        thickness = xml.ReadAttribFlt(p, 0, horizontal ? "height" : "height_v", 15.0f);
        if (thickness <= 0.0f)
            thickness = 15.0f;
        XmlInit::Init3tButton(xml, p + (horizontal ? ":left_arrow" : ":up_arrow"), 0, decButton);
        XmlInit::Init3tButton(xml, p + (horizontal ? ":right_arrow" : ":down_arrow"), 0, incButton);
        XmlInit::InitFrameLine(xml, p + (horizontal ? ":back" : ":back_v"), 0, back);
        XmlInit::InitStatic(xml, p + (horizontal ? ":box" : ":box_v"), 0, box, false);
    }
    else
    {
        decButton->InitTexture(horizontal ? "ui_scroll_btn_left" : "ui_scroll_btn_up");
        incButton->InitTexture(horizontal ? "ui_scroll_btn_right" : "ui_scroll_btn_down");
        back->InitTexture("ui_scroll_back");
        box->InitTexture("ui_scroll_box");
    }
    back->SetVertical(!horizontal);
    back->SetStretch(true);
    box->SetStretchTexture(true);
    if (horizontal)
        SetWndSize(Vec2(length, thickness));
    else
        SetWndSize(Vec2(thickness, length));
    SetHeight(horizontal ? thickness : length);
}

void ScrollBar::SetHeight(float height)
{
    if (horizontal)
    {
        Window::SetHeight(height);
    }
    else
    {
        Window::SetWndSize(Vec2(thickness, height));
    }
    const float length = horizontal ? wndSize.x : wndSize.y;
    const float arrow = std::max(1.0f, horizontal ? (decButton ? decButton->GetWidth() : thickness) : (decButton ? decButton->GetHeight() : thickness));
    if (decButton && incButton && back && box)
    {
        if (horizontal)
        {
            decButton->SetWndPos(Vec2(0.0f, 0.0f));
            if (decButton->GetWidth() <= 0.0f)
                decButton->SetWndSize(Vec2(arrow, thickness));
            incButton->SetWndPos(Vec2(length - arrow, 0.0f));
            if (incButton->GetWidth() <= 0.0f)
                incButton->SetWndSize(Vec2(arrow, thickness));
            back->SetWndPos(Vec2(arrow, 0.0f));
            back->SetWndSize(Vec2(std::max(0.0f, length - 2.0f * arrow), thickness));
        }
        else
        {
            decButton->SetWndPos(Vec2(0.0f, 0.0f));
            if (decButton->GetHeight() <= 0.0f)
                decButton->SetWndSize(Vec2(thickness, arrow));
            incButton->SetWndPos(Vec2(0.0f, length - arrow));
            if (incButton->GetHeight() <= 0.0f)
                incButton->SetWndSize(Vec2(thickness, arrow));
            back->SetWndPos(Vec2(0.0f, arrow));
            back->SetWndSize(Vec2(thickness, std::max(0.0f, length - 2.0f * arrow)));
        }
    }
    UpdateBox();
}

void ScrollBar::SetRange(int min, int max)
{
    minRange = min;
    maxRange = std::max(min, max);
    SetScrollPos(scrollPos);
}

void ScrollBar::SetScrollPos(int pos)
{
    const int top = std::max(minRange, maxRange - pageSize);
    scrollPos = std::clamp(pos, minRange, top);
    UpdateBox();
}

void ScrollBar::ScrollBy(int delta)
{
    const int before = scrollPos;
    SetScrollPos(scrollPos + delta);
    if (scrollPos != before)
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, horizontal ? SCROLLBAR_HSCROLL : SCROLLBAR_VSCROLL);
}

void ScrollBar::TryScrollInc(bool byStep) { ScrollBy(byStep ? stepSize : pageSize); }
void ScrollBar::TryScrollDec(bool byStep) { ScrollBy(-(byStep ? stepSize : pageSize)); }

void ScrollBar::UpdateBox()
{
    if (!box || !back)
        return;
    const float track = horizontal ? back->GetWidth() : back->GetHeight();
    const float start = horizontal ? back->GetWndPos().x : back->GetWndPos().y;
    const int range = maxRange - minRange;
    float boxLength = track;
    float boxPos = start;
    if (range > pageSize && range > 0)
    {
        boxLength = std::max(8.0f, track * static_cast<float>(pageSize) / static_cast<float>(range));
        const float travel = track - boxLength;
        const int top = std::max(1, range - pageSize);
        boxPos = start + travel * static_cast<float>(scrollPos - minRange) / static_cast<float>(top);
    }
    if (horizontal)
    {
        box->SetWndPos(Vec2(boxPos, 0.0f));
        box->SetWndSize(Vec2(boxLength, thickness));
    }
    else
    {
        box->SetWndPos(Vec2(0.0f, boxPos));
        box->SetWndSize(Vec2(thickness, boxLength));
    }
}

void ScrollBar::Update()
{
    Window::Update();
    if (HasUI() && !UI().mouseDown[MOUSE_1])
        dragging = false;
}

void ScrollBar::Draw()
{
    if (back)
        back->Draw();
    if (decButton)
        decButton->Draw();
    if (incButton)
        incButton->Draw();
    if (box && (maxRange - minRange) > pageSize)
        box->Draw();
}

bool ScrollBar::OnMouseAction(float x, float y, int mouseAction)
{
    cursorPos.set(x, y);
    if (mouseAction == WINDOW_LBUTTON_DOWN)
    {
        if (decButton && decButton->GetWndRect().In(x, y))
        {
            TryScrollDec(true);
            return true;
        }
        if (incButton && incButton->GetWndRect().In(x, y))
        {
            TryScrollInc(true);
            return true;
        }
        if (box && box->GetWndRect().In(x, y))
        {
            dragging = true;
            dragOffset = horizontal ? x - box->GetWndPos().x : y - box->GetWndPos().y;
            return true;
        }
        if (back && back->GetWndRect().In(x, y))
        {
            const float boxStart = horizontal ? box->GetWndPos().x : box->GetWndPos().y;
            if ((horizontal ? x : y) < boxStart)
                TryScrollDec(false);
            else
                TryScrollInc(false);
            return true;
        }
    }
    else if (mouseAction == WINDOW_LBUTTON_UP)
    {
        dragging = false;
    }
    else if (mouseAction == WINDOW_MOUSE_MOVE && dragging && box && back)
    {
        const float track = horizontal ? back->GetWidth() : back->GetHeight();
        const float start = horizontal ? back->GetWndPos().x : back->GetWndPos().y;
        const float boxLength = horizontal ? box->GetWidth() : box->GetHeight();
        const float travel = std::max(1.0f, track - boxLength);
        const float where = (horizontal ? x : y) - dragOffset - start;
        const int range = std::max(1, maxRange - minRange - pageSize);
        const int before = scrollPos;
        SetScrollPos(minRange + Floor(where / travel * static_cast<float>(range) + 0.5f));
        if (scrollPos != before)
            if (Window* target = GetMessageTarget())
                target->SendMessage(this, horizontal ? SCROLLBAR_HSCROLL : SCROLLBAR_VSCROLL);
        return true;
    }
    else if (mouseAction == WINDOW_MOUSE_WHEEL_UP)
    {
        TryScrollDec(true);
        return true;
    }
    else if (mouseAction == WINDOW_MOUSE_WHEEL_DOWN)
    {
        TryScrollInc(true);
        return true;
    }
    return Window::OnMouseAction(x, y, mouseAction) || (back && back->GetWndRect().In(x, y));
}

// --- ScrollView --------------------------------------------------------------------------------

ScrollView::ScrollView(const char* name) : Window(name) {}
ScrollView::~ScrollView() { Clear(); }

void ScrollView::InitScrollView()
{
    if (!pad)
    {
        pad = new Window("Scroll view pad");
        pad->SetAutoDelete(true);
        AttachChild(pad);
    }
    pad->SetWndPos(Vec2(0.0f, 0.0f));
    if (!scrollBar)
    {
        scrollBar = new ScrollBar("scroll_v");
        scrollBar->SetAutoDelete(true);
        AttachChild(scrollBar);
        scrollBar->SetMessageTarget(this);
    }
    scrollBar->InitScrollBar(Vec2(wndSize.x, 0.0f), wndSize.y, false, scrollBarProfile);
    scrollBar->SetWndPos(Vec2(scrollBar->GetWndPos().x - scrollBar->GetWidth(), scrollBar->GetWndPos().y));
    scrollBar->SetStepSize(std::max(1, Floor(GetHeight() / 10.0f)));
    scrollBar->SetPageSize(Floor(GetHeight()));
    needRecalc = true;
}

void ScrollView::AddWindow(Window* w, bool deleteWithView)
{
    if (!pad)
        InitScrollView();
    if (deleteWithView)
        w->SetAutoDelete(true);
    pad->AttachChild(w);
    needRecalc = true;
}

void ScrollView::RemoveWindow(Window* w)
{
    // (A removed window may be deleted here: it can't stay the selected one.)
    if (selected == w)
        selected = nullptr;
    if (pad)
        pad->DetachChild(w);
    needRecalc = true;
}

void ScrollView::Clear()
{
    if (pad)
        pad->DetachAll();
    selected = nullptr;
    needRecalc = true;
    ScrollToBegin();
}

bool ScrollView::IsAdded(const Window* w) const { return pad && pad->IsChild(w); }

bool ScrollView::NeedShowScrollBar() const
{
    return fixedScrollBar || (pad && GetHeight() < pad->GetHeight());
}

float ScrollView::GetDesiredChildWidth() const
{
    if (NeedShowScrollBar() && scrollBar)
        return GetWidth() - scrollBar->GetWidth() - rightIndent - leftIndent;
    return GetWidth() - rightIndent - leftIndent;
}

Vec2 ScrollView::GetPadSize()
{
    if (needRecalc)
        RecalcSize();
    return pad ? pad->GetWndSize() : Vec2();
}

bool ScrollView::Empty() const { return !pad || pad->GetChildWndList().empty(); }
std::size_t ScrollView::GetSize() const { return pad ? pad->GetChildWndList().size() : 0; }
Window* ScrollView::GetItem(std::size_t index) const
{
    return pad && index < pad->GetChildWndList().size() ? pad->GetChildWndList()[index] : nullptr;
}

void ScrollView::SetSelected(Window* w)
{
    if (!itemsSelectable)
        return;
    selected = w;
}

Window* ScrollView::GetSelected() const { return selected; }

void ScrollView::ForceUpdate() { needRecalc = true; }

void ScrollView::RecalcSize()
{
    if (!pad)
        InitScrollView();
    Vec2 padSize(0.0f, upIndent + downIndent);
    Vec2 itemPos(leftIndent, vertInterval + upIndent);
    auto& items = pad->GetChildWndList();
    auto place = [&](Window* it) {
        it->SetWndPos(itemPos);
        itemPos.y += it->GetWndSize().y + vertInterval;
        padSize.y += it->GetWndSize().y + vertInterval;
        padSize.x = std::max(padSize.x, it->GetWndSize().x);
    };
    if (vertFlip)
        for (auto it = items.rbegin(); it != items.rend(); ++it)
            place(*it);
    else
        for (Window* it : items)
            place(it);
    pad->SetWndSize(padSize);
    if (inverseDir)
        pad->SetWndPos(Vec2(pad->GetWndPos().x, GetHeight() - pad->GetHeight()));
    UpdateScroll();
    needRecalc = false;
}

void ScrollView::UpdateScroll()
{
    if (!scrollBar || !pad)
        return;
    scrollBar->SetHeight(GetHeight());
    const float h = std::max(1.0f, scrollBar->GetHeight());
    const float scroll2view = (h + upIndent + downIndent) / h;
    scrollBar->SetRange(0, Floor(pad->GetHeight() * scroll2view));
    scrollBar->SetScrollPos(Floor(-pad->GetWndPos().y));
}

void ScrollView::OnScrollV()
{
    if (!scrollBar || !pad)
        return;
    pad->SetWndPos(Vec2(pad->GetWndPos().x, static_cast<float>(-scrollBar->GetScrollPos())));
}

int ScrollView::GetCurrentScrollPos() const { return scrollBar ? scrollBar->GetScrollPos() : 0; }

void ScrollView::SetCurrentScrollPos(int pos)
{
    if (needRecalc)
        RecalcSize();
    if (scrollBar)
    {
        scrollBar->SetScrollPos(pos);
        OnScrollV();
    }
}

void ScrollView::ScrollToBegin()
{
    if (scrollBar)
    {
        scrollBar->SetScrollPos(scrollBar->GetMinRange());
        OnScrollV();
    }
}

void ScrollView::ScrollToEnd()
{
    if (needRecalc)
        RecalcSize();
    if (scrollBar)
    {
        scrollBar->SetScrollPos(scrollBar->GetMaxRange());
        OnScrollV();
    }
}

void ScrollView::ScrollToWindow(Window* w)
{
    if (!w || !pad || !scrollBar)
        return;
    if (needRecalc)
        RecalcSize();
    const float top = w->GetWndPos().y;
    const float bottom = top + w->GetHeight();
    const float viewTop = static_cast<float>(scrollBar->GetScrollPos());
    const float viewBottom = viewTop + GetHeight();
    if (top < viewTop)
        SetCurrentScrollPos(Floor(top));
    else if (bottom > viewBottom)
        SetCurrentScrollPos(Floor(bottom - GetHeight()));
}

void ScrollView::SendMessage(Window* sender, int msg, void* data)
{
    if (sender == scrollBar && msg == SCROLLBAR_VSCROLL)
    {
        OnScrollV();
        return;
    }
    if (msg == CHILD_CHANGED_SIZE && pad && pad->IsChild(sender))
        needRecalc = true;
    Window::SendMessage(sender, msg, data);
}

void ScrollView::Update()
{
    if (needRecalc)
        RecalcSize();
    Window::Update();
}

void ScrollView::Draw()
{
    if (needRecalc)
        RecalcSize();
    if (!pad)
        return;
    Rect visible = GetAbsoluteRect();
    visible.y1 += upIndent;
    visible.y2 -= downIndent;
    UI().PushScissor(visible);
    for (Window* it : pad->GetChildWndList())
    {
        if (!it->IsShown())
            continue;
        if (visible.Intersects(it->GetAbsoluteRect()))
            it->Draw();
    }
    UI().PopScissor();
    if (NeedShowScrollBar() && scrollBar)
        scrollBar->Draw();
}

bool ScrollView::OnMouseAction(float x, float y, int mouseAction)
{
    if (Window::OnMouseAction(x, y, mouseAction))
        return true;
    if (!scrollBar)
        return false;
    if (mouseAction == WINDOW_MOUSE_WHEEL_UP)
    {
        scrollBar->TryScrollDec(true);
        OnScrollV();
        return true;
    }
    if (mouseAction == WINDOW_MOUSE_WHEEL_DOWN)
    {
        scrollBar->TryScrollInc(true);
        OnScrollV();
        return true;
    }
    return false;
}

// --- FrameWindow -------------------------------------------------------------------------------

FrameWindow::FrameWindow(const char* name) : Window(name) {}

void FrameWindow::InitTexture(const std::string& baseName)
{
    static const char* suffixes[9] = {"_lt", "_t", "_rt", "_l", "_back", "_r", "_lb", "_b", "_rb"};
    hasPieces = true;
    for (int i = 0; i < 9; ++i)
    {
        pieces[i].Init(baseName + suffixes[i]);
        if (!HasUI() || !UI().textures.Find(baseName + suffixes[i]))
            hasPieces = false;
    }
    if (!hasPieces)
    {
        // No frame pieces: the base name as one stretched texture.
        pieces[4].Init(baseName);
    }
}

void FrameWindow::Draw()
{
    const Rect r = GetAbsoluteRect();
    if (!hasPieces)
    {
        pieces[4].Render(Vec2(r.x1, r.y1), wndSize, color);
        Window::Draw();
        return;
    }
    const Vec2 lt = pieces[0].NativeSize(), rb = pieces[8].NativeSize();
    const float left = lt.x, top = lt.y, right = rb.x, bottom = rb.y;
    const float innerW = std::max(0.0f, wndSize.x - left - right);
    const float innerH = std::max(0.0f, wndSize.y - top - bottom);
    // corners
    pieces[0].Render(Vec2(r.x1, r.y1), lt, color);
    pieces[2].Render(Vec2(r.x2 - right, r.y1), Vec2(right, top), color);
    pieces[6].Render(Vec2(r.x1, r.y2 - bottom), Vec2(left, bottom), color);
    pieces[8].Render(Vec2(r.x2 - right, r.y2 - bottom), rb, color);
    // edges and the middle, stretched (the originals tile; stretching the thin pieces looks the same)
    pieces[1].Render(Vec2(r.x1 + left, r.y1), Vec2(innerW, top), color);
    pieces[7].Render(Vec2(r.x1 + left, r.y2 - bottom), Vec2(innerW, bottom), color);
    pieces[3].Render(Vec2(r.x1, r.y1 + top), Vec2(left, innerH), color);
    pieces[5].Render(Vec2(r.x2 - right, r.y1 + top), Vec2(right, innerH), color);
    pieces[4].Render(Vec2(r.x1 + left, r.y1 + top), Vec2(innerW, innerH), color);
    Window::Draw();
}

// --- FrameLine ---------------------------------------------------------------------------------

FrameLine::FrameLine(const char* name) : Window(name) {}
FrameLine::~FrameLine() = default;

void FrameLine::InitTexture(const std::string& baseName)
{
    hasTexture = HasUI() && UI().textures.Find(baseName + "_back") != nullptr;
    if (hasTexture)
    {
        begin.Init(baseName + "_b");
        back.Init(baseName + "_back");
        end.Init(baseName + "_e");
    }
    else
    {
        back.Init(baseName);
        hasTexture = true;
        begin = StaticItem();
        end = StaticItem();
    }
}

Static* FrameLine::Title()
{
    if (!title)
    {
        title = new Static("title");
        title->SetAutoDelete(true);
        AttachChild(title);
    }
    return title;
}

void FrameLine::Draw()
{
    if (hasTexture)
    {
        const Rect r = GetAbsoluteRect();
        const Vec2 b = begin.NativeSize(), e = end.NativeSize();
        if (!vertical)
        {
            const float h = stretch ? wndSize.y : std::max(b.y, back.NativeSize().y);
            float x = r.x1;
            if (begin.HasTexture() && b.x > 0.0f)
            {
                begin.Render(Vec2(x, r.y1), Vec2(b.x, h), color);
                x += b.x;
            }
            const float endWidth = end.HasTexture() ? e.x : 0.0f;
            const float middle = std::max(0.0f, r.x2 - endWidth - x);
            if (middle > 0.0f)
                back.Render(Vec2(x, r.y1), Vec2(middle, h), color);
            if (end.HasTexture() && endWidth > 0.0f)
                end.Render(Vec2(r.x2 - endWidth, r.y1), Vec2(endWidth, h), color);
        }
        else
        {
            const float w = stretch ? wndSize.x : std::max(b.x, back.NativeSize().x);
            float y = r.y1;
            if (begin.HasTexture() && b.y > 0.0f)
            {
                begin.Render(Vec2(r.x1, y), Vec2(w, b.y), color);
                y += b.y;
            }
            const float endHeight = end.HasTexture() ? e.y : 0.0f;
            const float middle = std::max(0.0f, r.y2 - endHeight - y);
            if (middle > 0.0f)
                back.Render(Vec2(r.x1, y), Vec2(w, middle), color);
            if (end.HasTexture() && endHeight > 0.0f)
                end.Render(Vec2(r.x1, r.y2 - endHeight), Vec2(w, endHeight), color);
        }
    }
    Window::Draw();
}

// --- ProgressBar -------------------------------------------------------------------------------

ProgressBar::ProgressBar(const char* name) : Window(name)
{
    progress = new Static("progress");
    progress->SetAutoDelete(true);
    AttachChild(progress);
    progress->SetStretchTexture(true);
    background = new Static("background");
    background->SetAutoDelete(true);
    AttachChild(background);
    background->SetStretchTexture(true);
}

ProgressBar::~ProgressBar() = default;

void ProgressBar::SetRange(float min, float max)
{
    minPos = min;
    maxPos = max;
    SetProgressPos(progressPos);
}

void ProgressBar::SetProgressPos(float pos)
{
    progressPos = std::clamp(pos, minPos, maxPos);
    if (inertion <= 0.0f)
        shownPos = progressPos;
}

void ProgressBar::Update()
{
    Window::Update();
    if (inertion > 0.0f)
    {
        const float d = progressPos - shownPos;
        shownPos += d * std::min(1.0f, inertion);
    }
    else
        shownPos = progressPos;
    if (progressSize.x <= 0.0f && progressSize.y <= 0.0f)
        progressSize = progress->GetWndSize();
}

void ProgressBar::Draw()
{
    if (progressSize.x <= 0.0f && progressSize.y <= 0.0f)
        progressSize = progress->GetWndSize();
    if (background->GetStaticItem().HasTexture())
        background->Draw();
    const float range = maxPos - minPos;
    const float t = range > 0.0f ? std::clamp((shownPos - minPos) / range, 0.0f, 1.0f) : 0.0f;
    if (useColor)
    {
        auto lerp = [](Color a, Color b, float k) {
            auto ch = [&](unsigned shift) {
                const float va = static_cast<float>((a >> shift) & 0xFF), vb = static_cast<float>((b >> shift) & 0xFF);
                return static_cast<unsigned>(va + (vb - va) * k) & 0xFF;
            };
            return ColorArgb(ch(24), ch(16), ch(8), ch(0));
        };
        progress->SetTextureColor(t < 0.5f ? lerp(minColor, middleColor, t * 2.0f) : lerp(middleColor, maxColor, (t - 0.5f) * 2.0f));
    }
    Vec2 size = progressSize;
    Vec2 pos = progress->GetWndPos();
    Rect texels = progress->GetTextureRect();
    const Rect full = texels;
    switch (mode)
    {
    case Mode::Horizontal:
        size.x *= t;
        texels.x2 = full.x1 + full.Width() * t;
        break;
    case Mode::Back:
        size.x *= t;
        pos.x += progressSize.x - size.x;
        texels.x1 = full.x2 - full.Width() * t;
        break;
    case Mode::Vertical:
        size.y *= t;
        pos.y += progressSize.y - size.y;
        texels.y1 = full.y2 - full.Height() * t;
        break;
    case Mode::Down:
        size.y *= t;
        texels.y2 = full.y1 + full.Height() * t;
        break;
    case Mode::FromCenter:
        size.x *= t;
        pos.x += (progressSize.x - size.x) / 2.0f;
        break;
    case Mode::VertFromCenter:
        size.y *= t;
        pos.y += (progressSize.y - size.y) / 2.0f;
        break;
    }
    if (size.x > 0.0f && size.y > 0.0f && progress->GetStaticItem().HasTexture())
    {
        const Rect r = GetAbsoluteRect();
        StaticItem item = progress->GetStaticItem();
        if (full.Width() > 0.0f)
            item.SetTextureRect(texels);
        item.Render(Vec2(r.x1 + pos.x, r.y1 + pos.y), size, progress->GetTextureColor());
    }
    for (Window* c : children)
        if (c != progress && c != background && c->IsShown())
            c->Draw();
}

// --- TabControl --------------------------------------------------------------------------------

TabControl::TabControl(const char* name) : Window(name) {}
TabControl::~TabControl() = default;

void TabControl::AddItem(Button3t* button, const std::string& id)
{
    button->SetAutoDelete(true);
    button->SetSwitch(true);
    button->SetWindowName(id);
    AttachChild(button);
    button->SetMessageTarget(this);
    tabs.push_back({button, id});
    if (active < 0)
        SetActiveTabByIndex(0);
}

void TabControl::SetActiveTab(const std::string& id)
{
    for (std::size_t i = 0; i < tabs.size(); ++i)
        if (tabs[i].id == id)
        {
            SetActiveTabByIndex(static_cast<int>(i));
            return;
        }
}

void TabControl::SetActiveTabByIndex(int index)
{
    if (index < 0 || index >= static_cast<int>(tabs.size()))
        return;
    active = index;
    for (std::size_t i = 0; i < tabs.size(); ++i)
        tabs[i].button->SetButtonState(static_cast<int>(i) == active ? Button::BUTTON_PUSHED : Button::BUTTON_NORMAL);
    if (Window* target = GetMessageTarget())
        target->SendMessage(this, TAB_CHANGED);
}

const std::string& TabControl::GetActiveId() const
{
    static const std::string none;
    return active >= 0 && active < static_cast<int>(tabs.size()) ? tabs[active].id : none;
}

int TabControl::GetActiveIndex() const { return active; }

void TabControl::SetCurrentOptValue()
{
    // CUITabControl::SetCurrentOptValue: the token's name is the tab's id.
    SetActiveTab(GetOptTokenValue());
}

void TabControl::SaveBackUpOptValue() { backupId = GetActiveId(); }
void TabControl::SaveOptValue() { SaveOptStringValue(GetActiveId()); }
void TabControl::UndoOptValue() { SetActiveTab(backupId); }
bool TabControl::IsChangedOptValue() const { return backupId != GetActiveId(); }

Button3t* TabControl::GetButtonById(const std::string& id) const
{
    for (const Tab& t : tabs)
        if (t.id == id)
            return t.button;
    return nullptr;
}

int TabControl::GetTabsCount() const { return static_cast<int>(tabs.size()); }

void TabControl::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == BUTTON_CLICKED)
    {
        for (std::size_t i = 0; i < tabs.size(); ++i)
            if (tabs[i].button == sender)
            {
                SetActiveTabByIndex(static_cast<int>(i));
                return;
            }
    }
    Window::SendMessage(sender, msg, data);
}

bool TabControl::OnKeyboardAction(int dik, int keyboardAction)
{
    if (Window::OnKeyboardAction(dik, keyboardAction))
        return true;
    if (keyboardAction == WINDOW_KEY_PRESSED && dik == DIK_TAB && !tabs.empty())
    {
        SetActiveTabByIndex((active + 1) % static_cast<int>(tabs.size()));
        return true;
    }
    return false;
}

// --- ListBoxItem -------------------------------------------------------------------------------

ListBoxItem::ListBoxItem(float height) : Button3t("CUIListBoxItem")
{
    SetWndSize(Vec2(0.0f, height));
    isSwitch = false;
    textItem = new Static("text");
    textItem->SetAutoDelete(true);
    AttachChild(textItem);
    textItem->SetWndPos(Vec2(0.0f, 0.0f));
    textItem->SetWndSize(Vec2(0.0f, height));
    textItem->SetVTextAlignment(VTextAlign::Center);
    textItem->SetTextAlignment(TextAlign::Left);
    textItem->SetTextComplexMode(false);
    textItem->Enable(false); // text fields take no mouse input
}

ListBoxItem::~ListBoxItem() = default;

Static* ListBoxItem::GetTextItem() { return textItem; }

Static* ListBoxItem::AddTextField(const std::string& text, float width)
{
    if (fieldX <= 0.0f)
        fieldX = textItem->GetWidth();
    Static* field = new Static("field");
    field->SetAutoDelete(true);
    AttachChild(field);
    field->Enable(false);
    field->SetWndPos(Vec2(fieldX, 0.0f));
    field->SetWndSize(Vec2(width, GetHeight()));
    field->SetFont(textItem->GetFont());
    field->SetTextColor(textColor);
    field->SetVTextAlignment(VTextAlign::Center);
    field->SetText(text);
    fieldX += width;
    fields.push_back(field);
    return field;
}

void ListBoxItem::SetSelected(bool s) { selected = s; }

void ListBoxItem::SetTextColor(Color c)
{
    textColor = c;
    textItem->SetTextColor(c);
    for (Static* f : fields)
        f->SetTextColor(c);
}

void ListBoxItem::Update()
{
    Button3t::Update();
    if (textItem->GetWidth() <= 0.0f)
        textItem->SetWndSize(Vec2(GetWidth(), GetHeight()));
}

void ListBoxItem::Draw()
{
    if (textItem->GetWidth() <= 0.0f)
        textItem->SetWndSize(Vec2(GetWidth(), GetHeight()));
    // The line's background shows while selected or under the cursor.
    if (selected || cursorOverWindow)
        Button3t::DrawTexture();
    Window::Draw();
}

bool ListBoxItem::OnMouseAction(float x, float y, int mouseAction)
{
    if (mouseAction == WINDOW_LBUTTON_DOWN)
    {
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, LIST_ITEM_SELECT);
        return true;
    }
    if (mouseAction == WINDOW_LBUTTON_DB_CLICK)
    {
        if (Window* target = GetMessageTarget())
        {
            target->SendMessage(this, LIST_ITEM_SELECT);
            target->SendMessage(this, WINDOW_LBUTTON_DB_CLICK);
        }
        return true;
    }
    return Window::OnMouseAction(x, y, mouseAction);
}

// --- ListBox -----------------------------------------------------------------------------------

ListBox::ListBox(const char* name) : ScrollView(name) { itemsSelectable = true; }

ListBoxItem* ListBox::AddTextItem(const std::string& text)
{
    ListBoxItem* item = new ListBoxItem(itemHeight);
    item->GetTextItem()->SetFont(font ? font : (HasUI() ? UI().fonts.Default() : nullptr));
    item->GetTextItem()->SetText(text);
    item->SetTextColor(textColor);
    AddExistingItem(item);
    return item;
}

void ListBox::AddExistingItem(ListBoxItem* item)
{
    item->InitTexture(itemTexture);
    item->SetWidth(GetDesiredChildWidth());
    if (item->GetHeight() <= 0.0f)
        item->SetHeight(itemHeight);
    item->GetTextItem()->SetWndSize(Vec2(item->GetWidth(), item->GetHeight()));
    if (!item->GetTextItem()->GetFont() && font)
        item->GetTextItem()->SetFont(font);
    item->SetMessageTarget(this);
    AddWindow(item, true);
}

void ListBox::RemoveItem(ListBoxItem* item)
{
    if (selected == item)
        selected = nullptr;
    RemoveWindow(item);
}

void ListBox::RemoveAll() { Clear(); }

ListBoxItem* ListBox::GetSelectedItem() const { return static_cast<ListBoxItem*>(selected); }

int ListBox::GetSelectedIndex() const
{
    if (!pad || !selected)
        return -1;
    const auto& items = pad->GetChildWndList();
    auto it = std::find(items.begin(), items.end(), selected);
    return it == items.end() ? -1 : static_cast<int>(it - items.begin());
}

void ListBox::SetSelectedIndex(int index) { SetSelected(GetItemByIndex(index)); }

ListBoxItem* ListBox::GetItemByIndex(int index) const
{
    return static_cast<ListBoxItem*>(GetItem(static_cast<std::size_t>(std::max(0, index))));
}

std::string ListBox::GetSelectedText() const
{
    ListBoxItem* item = GetSelectedItem();
    return item ? item->GetTextItem()->GetText() : std::string();
}

void ListBox::ShowSelectedItem(bool show) { showSelected = show; }

void ListBox::SetSelected(Window* w)
{
    if (pad)
        for (Window* it : pad->GetChildWndList())
            static_cast<ListBoxItem*>(it)->SetSelected(it == w && showSelected);
    selected = w;
}

void ListBox::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == LIST_ITEM_SELECT && pad && pad->IsChild(sender))
    {
        SetSelected(sender);
        if (Window* target = GetMessageTarget())
        {
            target->SendMessage(this, LIST_ITEM_SELECT);
            target->SendMessage(this, LIST_ITEM_CLICKED);
        }
        return;
    }
    if (msg == WINDOW_LBUTTON_DB_CLICK && pad && pad->IsChild(sender))
    {
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, WINDOW_LBUTTON_DB_CLICK);
        return;
    }
    ScrollView::SendMessage(sender, msg, data);
}

// --- EditBox -----------------------------------------------------------------------------------

EditBox::EditBox(const char* name) : FrameLine(name)
{
    text = new Static("edit_text");
    text->SetAutoDelete(true);
    AttachChild(text);
    text->SetVTextAlignment(VTextAlign::Center);
    text->SetTextComplexMode(false);
    text->Enable(false);
}

EditBox::~EditBox() = default;

void EditBox::SetText(const std::string& utf8) { text->SetText(utf8); }
std::string EditBox::GetText() const { return text->GetText(); }
void EditBox::SetFont(const Font* f) { text->SetFont(f); }
void EditBox::SetTextColor(Color c) { text->SetTextColor(c); }
Static* EditBox::TextStatic() { return text; }

void EditBox::CaptureFocus(bool capture)
{
    focused = capture;
    if (parent)
        parent->SetKeyboardCapture(this, capture);
    cursorBlinkStart = HasUI() ? UI().timeMs : 0;
}

bool EditBox::OnMouseDown(int mouseButton)
{
    if (mouseButton == MOUSE_1 && !readOnly)
    {
        CaptureFocus(true);
        return true;
    }
    return false;
}

bool EditBox::OnKeyboardAction(int dik, int keyboardAction)
{
    if (!focused || keyboardAction != WINDOW_KEY_PRESSED)
        return false;
    std::string t = GetText();
    switch (dik)
    {
    case DIK_RETURN:
    case DIK_NUMPADENTER:
        CaptureFocus(false);
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, EDIT_TEXT_COMMIT);
        return true;
    case DIK_ESCAPE:
        CaptureFocus(false);
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, EDIT_TEXT_CANCEL);
        return true;
    case DIK_BACK:
        if (!t.empty())
        {
            // Remove the last UTF-8 character.
            std::size_t n = t.size();
            while (n > 0 && (static_cast<unsigned char>(t[n - 1]) & 0xC0) == 0x80)
                --n;
            if (n > 0)
                --n;
            t.erase(n);
            SetText(t);
        }
        return true;
    default:
        return false;
    }
}

bool EditBox::OnTextInput(const std::string& utf8)
{
    if (!focused || readOnly)
        return false;
    for (unsigned char c : utf8)
    {
        if (c < 0x20)
            return true;
        if (numbersOnly && !(c >= '0' && c <= '9'))
            return true;
        if (fileNameMode && std::string("\\/:*?\"<>|").find(static_cast<char>(c)) != std::string::npos)
            return true;
    }
    std::string t = GetText();
    if (maxSymbols > 0 && static_cast<int>(t.size()) + static_cast<int>(utf8.size()) > maxSymbols)
        return true;
    SetText(t + utf8);
    return true;
}

void EditBox::Update()
{
    FrameLine::Update();
    if (text->GetWidth() <= 0.0f)
        text->SetWndSize(wndSize);
    text->TextItemControl()->SetPasswordMode(password);
    // A click anywhere else drops the focus.
    if (focused && HasUI() && UI().mouseDown[MOUSE_1] && !GetAbsoluteRect().In(UI().cursor))
        CaptureFocus(false);
}

void EditBox::Draw()
{
    FrameLine::Draw();
    if (focused && HasUI() && text->GetFont())
    {
        // A blinking cursor after the text.
        const std::uint32_t t = UI().timeMs - cursorBlinkStart;
        if ((t / 500) % 2 == 0)
        {
            const Rect r = text->GetAbsoluteRect();
            const float w = text->GetFont()->Width(text->GetText());
            const float h = text->GetFont()->Height();
            ui::DrawText(*text->GetFont(), "_", r.x1 + text->TextItemControl()->GetTextOffset().x + w, r.y1 + (text->GetHeight() - h) / 2.0f, text->GetTextColor());
        }
    }
}

// --- ComboBox ----------------------------------------------------------------------------------

ComboBox::ComboBox(const char* name) : Window(name) {}
ComboBox::~ComboBox() = default;

void ComboBox::InitComboBox(const Vec2& pos, float width)
{
    SetWndPos(pos);
    if (!line)
    {
        lineFrame = new FrameLine("combo_line_frame");
        lineFrame->SetAutoDelete(true);
        AttachChild(lineFrame);
        lineFrame->Enable(false);
        line = new Static("combo_line");
        line->SetAutoDelete(true);
        AttachChild(line);
        line->SetVTextAlignment(VTextAlign::Center);
        line->SetTextComplexMode(false);
        line->Enable(false);
        frame = new FrameWindow("combo_frame");
        frame->SetAutoDelete(true);
        AttachChild(frame);
        list = new ListBox("combo_list");
        list->SetAutoDelete(true);
        AttachChild(list);
        list->SetMessageTarget(this);
    }
    // CUIComboBox::InitComboBox: the line is a frame line (Call of Pripyat's names first, then
    // Shadow of Chernobyl's and Clear Sky's); the list's rows are as high as its line texture.
    const Vec2 lineSize(width, 20.0f); // CB_HEIGHT
    SetWndSize(lineSize);
    const bool inGame2 = HasUI() && UI().textures.Find("ui_inGame2_combobox_linetext_back") != nullptr;
    lineFrame->InitTexture(inGame2 ? "ui_inGame2_combobox_linetext" : "ui_cb_linetext_e");
    lineFrame->SetWndPos(Vec2(0.0f, 0.0f));
    lineFrame->SetWndSize(lineSize);
    line->SetWndPos(Vec2(5.0f, 0.0f));
    line->SetWndSize(Vec2(width - 5.0f, lineSize.y));
    line->SetFont(listFont ? listFont : (HasUI() ? UI().fonts.Default() : nullptr));
    float itemHeight = 0.0f;
    if (HasUI())
    {
        const TextureInfo* row = UI().textures.Find("ui_inGame2_combobox_line_b");
        if (!row)
            row = UI().textures.Find("ui_cb_listline_b");
        if (row)
            itemHeight = row->rect.Height();
    }
    frame->InitTexture(inGame2 ? "ui_inGame2_combobox" : "ui_cb_listbox");
    frame->SetWndPos(Vec2(0.0f, lineSize.y));
    list->SetWndPos(Vec2(5.0f, lineSize.y));
    list->itemHeight = itemHeight > 0.0f ? itemHeight : lineSize.y;
    list->itemTexture = inGame2 ? "ui_inGame2_combobox_line" : "ui_cb_listline";
    list->font = line->GetFont();
    list->fixedScrollBar = true;
    ShowList(false);
}

ListBoxItem* ComboBox::AddItem(const std::string& text, int tag)
{
    entries.push_back({text, tag, true});
    if (!list)
        InitComboBox(wndPos, wndSize.x);
    ListBoxItem* item = list->AddTextItem(text);
    item->tag = reinterpret_cast<void*>(static_cast<std::intptr_t>(tag));
    if (current < 0)
        SetItemIDX(0);
    return item;
}

void ComboBox::ClearList()
{
    entries.clear();
    if (list)
        list->RemoveAll();
    current = -1;
    if (line)
        line->SetText("");
}

void ComboBox::SetItemIDX(int index)
{
    if (index < 0 || index >= static_cast<int>(entries.size()))
        return;
    current = index;
    if (line)
    {
        line->SetText(entries[index].text);
        line->SetTextColor(entries[index].enabled ? textEnabled : textDisabled);
    }
    if (list)
        list->SetSelectedIndex(index);
}

void ComboBox::SetItemToken(int tag)
{
    for (std::size_t i = 0; i < entries.size(); ++i)
        if (entries[i].tag == tag)
        {
            SetItemIDX(static_cast<int>(i));
            return;
        }
}

int ComboBox::CurrentID() const { return current >= 0 && current < static_cast<int>(entries.size()) ? entries[current].tag : -1; }
std::string ComboBox::GetText() const { return current >= 0 && current < static_cast<int>(entries.size()) ? entries[current].text : std::string(); }

void ComboBox::ShowList(bool show)
{
    listShown = show;
    if (!list || !frame)
        return;
    const int rows = std::max(1, listLength);
    const float h = static_cast<float>(rows) * list->itemHeight;
    frame->SetWndSize(Vec2(wndSize.x, h));
    list->SetWndSize(Vec2(wndSize.x - 5.0f, h));
    list->ForceUpdate();
    frame->Show(show);
    list->Show(show);
    if (show && parent)
        parent->SetCapture(this, true);
    else if (parent)
        parent->SetCapture(this, false);
}

void ComboBox::EnableId(int tag)
{
    for (Entry& e : entries)
        if (e.tag == tag)
            e.enabled = true;
}

void ComboBox::DisableId(int tag)
{
    for (Entry& e : entries)
        if (e.tag == tag)
            e.enabled = false;
}

void ComboBox::SetTextColor(Color enabledColor, Color disabledColor)
{
    textEnabled = enabledColor;
    textDisabled = disabledColor;
    if (current >= 0)
        SetItemIDX(current);
}

bool ComboBox::OnMouseDown(int mouseButton)
{
    if (mouseButton != MOUSE_1 || !IsEnabled())
        return false;
    if (lineFrame && lineFrame->GetWndRect().In(cursorPos))
    {
        ShowList(!listShown);
        return true;
    }
    if (listShown && list && !list->GetWndRect().In(cursorPos))
    {
        ShowList(false);
        return true;
    }
    return false;
}

void ComboBox::SendMessage(Window* sender, int msg, void* data)
{
    if (sender == list && msg == LIST_ITEM_SELECT)
    {
        const int index = list->GetSelectedIndex();
        if (index >= 0 && index < static_cast<int>(entries.size()) && entries[index].enabled)
        {
            SetItemIDX(index);
            ShowList(false);
            if (Window* target = GetMessageTarget())
                target->SendMessage(this, LIST_ITEM_SELECT);
        }
        return;
    }
    Window::SendMessage(sender, msg, data);
}

void ComboBox::OnFocusLost()
{
    Window::OnFocusLost();
}

void ComboBox::Update() { Window::Update(); }

void ComboBox::Draw()
{
    if (lineFrame)
        lineFrame->Draw();
    if (line)
        line->Draw();
    if (listShown)
    {
        if (frame)
            frame->Draw();
        if (list)
            list->Draw();
    }
}

void ComboBox::SetCurrentOptValue()
{
    // CUIComboBox::SetCurrentOptValue: the variable's tokens, translated, the current one selected.
    ClearList();
    const std::vector<ConsoleToken>* tokens = HasUI() && UI().console ? UI().console->GetTokens(optionEntry) : nullptr;
    if (!tokens)
    {
        if (HasUI())
            UI().Warn("option " + optionEntry + " has no token list");
        return;
    }
    for (const ConsoleToken& t : *tokens)
        AddItem(HasUI() ? UI().strings.Translate(t.name) : t.name, t.id);
    const int id = HasUI() && UI().console ? UI().console->GetTokenId(optionEntry) : -1;
    SetItemToken(id);
}

void ComboBox::SaveBackUpOptValue() { backupTag = CurrentID(); }

void ComboBox::SaveOptValue()
{
    const std::vector<ConsoleToken>* tokens = HasUI() && UI().console ? UI().console->GetTokens(optionEntry) : nullptr;
    if (!tokens)
        return;
    const int id = CurrentID();
    for (const ConsoleToken& t : *tokens)
        if (t.id == id)
            SaveOptStringValue(t.name);
}

void ComboBox::UndoOptValue() { SetItemToken(backupTag); }

bool ComboBox::IsChangedOptValue() const { return backupTag != CurrentID(); }

// --- TrackBar ----------------------------------------------------------------------------------

TrackBar::TrackBar(const char* name) : FrameLine(name) {}
TrackBar::~TrackBar() = default;

void TrackBar::InitTrackBar(const Vec2& pos, const Vec2& size)
{
    SetWndPos(pos);
    SetWndSize(size);
    FrameLine::InitTexture("ui_slider_e");
    enabledTexture = true;
    if (!slider)
    {
        slider = new Static("slider_button");
        slider->SetAutoDelete(true);
        AttachChild(slider);
        slider->Enable(false);
    }
    slider->InitTexture("ui_slider_button_e");
    Vec2 knob = slider->GetStaticItem().NativeSize();
    if (knob.x <= 0.0f)
        knob = Vec2(size.y, size.y);
    slider->SetWndSize(knob);
    slider->SetStretchTexture(true);
    UpdatePos();
}

void TrackBar::SetOptFBounds(float min, float max)
{
    minValue = min;
    maxValue = max;
    boundsSet = true;
    SetFValue(value);
}

void TrackBar::SetCurrentOptValue()
{
    // CUITrackBar::SetCurrentOptValue: the value, and the console's range unless the XML gave one.
    float min, max;
    const float v = GetOptFloatValue(min, max);
    if (!boundsSet)
    {
        minValue = min;
        maxValue = max;
    }
    SetFValue(v);
}

void TrackBar::SaveBackUpOptValue() { backupValue = value; }

void TrackBar::SaveOptValue()
{
    char buf[64];
    if (isInteger)
        std::snprintf(buf, sizeof(buf), "%d", GetIValue());
    else
        std::snprintf(buf, sizeof(buf), "%f", static_cast<double>(value));
    SaveOptStringValue(buf);
}

void TrackBar::UndoOptValue() { SetFValue(backupValue); }

bool TrackBar::IsChangedOptValue() const
{
    return isInteger ? std::lround(backupValue) != std::lround(value) : std::fabs(backupValue - value) > 1e-4f;
}

void TrackBar::SetOptIBounds(int min, int max)
{
    isInteger = true;
    SetOptFBounds(static_cast<float>(min), static_cast<float>(max));
}

float TrackBar::GetFValue() const { return value; }
int TrackBar::GetIValue() const { return static_cast<int>(std::lround(value)); }

void TrackBar::SetFValue(float v)
{
    value = std::clamp(v, minValue, maxValue);
    if (isInteger)
        value = static_cast<float>(std::lround(value));
    UpdatePos();
}

void TrackBar::SetIValue(int v) { SetFValue(static_cast<float>(v)); }

void TrackBar::UpdatePos()
{
    if (!slider)
        return;
    const float range = maxValue - minValue;
    float t = range > 0.0f ? (value - minValue) / range : 0.0f;
    if (invert)
        t = 1.0f - t;
    const float travel = std::max(0.0f, wndSize.x - slider->GetWidth());
    slider->SetWndPos(Vec2(travel * t, (wndSize.y - slider->GetHeight()) / 2.0f));
    if (outputWindow)
    {
        char buffer[64];
        if (isInteger)
            std::snprintf(buffer, sizeof(buffer), "%d", GetIValue());
        else
            std::snprintf(buffer, sizeof(buffer), outputFormat.c_str(), value);
        outputWindow->SetText(buffer);
    }
}

void TrackBar::ValueFromCursor(float localX)
{
    if (!slider)
        return;
    const float travel = std::max(1.0f, wndSize.x - slider->GetWidth());
    float t = std::clamp((localX - slider->GetWidth() / 2.0f) / travel, 0.0f, 1.0f);
    if (invert)
        t = 1.0f - t;
    float v = minValue + (maxValue - minValue) * t;
    if (!isInteger && step > 0.0f)
        v = minValue + std::round((v - minValue) / step) * step;
    const float before = value;
    SetFValue(v);
    if (value != before)
        if (Window* target = GetMessageTarget())
            target->SendMessage(this, BUTTON_CLICKED);
}

bool TrackBar::OnMouseAction(float x, float y, int mouseAction)
{
    cursorPos.set(x, y);
    if (!IsEnabled())
        return false;
    if (mouseAction == WINDOW_LBUTTON_DOWN)
    {
        dragging = true;
        ValueFromCursor(x);
        return true;
    }
    if (mouseAction == WINDOW_LBUTTON_UP)
    {
        dragging = false;
        return true;
    }
    if (mouseAction == WINDOW_MOUSE_MOVE && dragging)
    {
        ValueFromCursor(x);
        return true;
    }
    return Window::OnMouseAction(x, y, mouseAction);
}

void TrackBar::Update()
{
    FrameLine::Update();
    if (HasUI() && !UI().mouseDown[MOUSE_1])
        dragging = false;
    const bool wantEnabled = IsEnabled();
    if (wantEnabled != enabledTexture)
    {
        enabledTexture = wantEnabled;
        FrameLine::InitTexture(wantEnabled ? "ui_slider_e" : "ui_slider_d");
        if (slider)
            slider->InitTexture(wantEnabled ? "ui_slider_button_e" : "ui_slider_button_d");
    }
}

void TrackBar::Draw() { FrameLine::Draw(); }
} // namespace noolith::ui
