#include "NoolithData/Ui/UiWindow.h"

#include "NoolithData/Console.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

namespace noolith::ui
{
namespace
{
constexpr std::uint32_t kDoubleClickMs = 250;
constexpr float kPi = 3.14159265f;
} // namespace

// --- WndCallback -------------------------------------------------------------------------------

void WndCallback::AddCallback(Window* control, int msg, Function f)
{
    callbacks.push_back({control, control ? control->WindowName() : std::string(), msg, std::move(f)});
}

void WndCallback::AddCallbackStr(const std::string& controlName, int msg, Function f)
{
    callbacks.push_back({nullptr, controlName, msg, std::move(f)});
}

bool WndCallback::OnEvent(Window* sender, int msg, void* data)
{
    // CUIWndCallback::OnEvent: the first callback matching the event and the control (by
    // pointer, or by window name when it was added by name).
    for (Callback& c : callbacks)
    {
        if (c.msg != msg)
            continue;
        const bool match = c.control ? c.control == sender : sender && c.controlName == sender->WindowName();
        if (match)
        {
            if (c.function)
                c.function(sender, data);
            return true;
        }
    }
    return false;
}

void WndCallback::ClearCallbacks() { callbacks.clear(); }

// --- Window ------------------------------------------------------------------------------------

Window::Window(const char* name) : windowName(name ? name : "") {}

Window::~Window()
{
    if (HasUI() && !optionGroup.empty())
        UI().options.UnregisterItem(this);
    if (parent && !autoDelete)
        parent->DetachChild(this);
    DetachAll();
}

void Window::AssignOptionProps(const std::string& entry, const std::string& group)
{
    if (HasUI() && !optionGroup.empty())
        UI().options.UnregisterItem(this);
    optionEntry = entry;
    optionGroup = group;
    if (HasUI() && !group.empty())
        UI().options.RegisterItem(this, group);
}

bool Window::GetOptBoolValue() const
{
    return HasUI() && UI().console && UI().console->GetBool(optionEntry);
}

float Window::GetOptFloatValue(float& min, float& max) const
{
    min = 0.0f;
    max = 1.0f;
    return HasUI() && UI().console ? UI().console->GetFloat(optionEntry, &min, &max) : 0.0f;
}

int Window::GetOptIntegerValue(int& min, int& max) const
{
    min = 0;
    max = 1;
    return HasUI() && UI().console ? UI().console->GetInt(optionEntry, &min, &max) : 0;
}

std::string Window::GetOptTokenValue() const
{
    return HasUI() && UI().console ? UI().console->GetToken(optionEntry) : std::string();
}

void Window::SaveOptStringValue(const std::string& value) const
{
    if (HasUI() && UI().console)
        UI().console->Execute(optionEntry + " " + value);
}

void Window::AttachChild(Window* child)
{
    if (!child || IsChild(child))
        return;
    child->SetParent(this);
    children.push_back(child);
}

void Window::DetachChild(Window* child)
{
    if (!child)
        return;
    if (mouseCapturer == child)
        SetCapture(child, false);
    if (keyboardCapturer == child)
        SetKeyboardCapture(child, false);
    auto it = std::find(children.begin(), children.end(), child);
    if (it == children.end())
        return;
    children.erase(it);
    child->SetParent(nullptr);
    if (child->IsAutoDelete())
        delete child;
}

void Window::DetachAll()
{
    while (!children.empty())
        DetachChild(children.back());
}

bool Window::IsChild(const Window* child) const
{
    return std::find(children.begin(), children.end(), child) != children.end();
}

Window* Window::FindChild(const std::string& name) const
{
    if (windowName == name)
        return const_cast<Window*>(this);
    for (Window* c : children)
        if (Window* found = c->FindChild(name))
            return found;
    return nullptr;
}

void Window::SetWndPos(const Vec2& pos) { wndPos = pos; }
void Window::SetWndSize(const Vec2& size) { wndSize = size; }
void Window::SetWndRect(const Rect& rect)
{
    SetWndPos(Vec2(rect.x1, rect.y1));
    SetWndSize(Vec2(rect.Width(), rect.Height()));
}
void Window::SetWidth(float width) { SetWndSize(Vec2(width, wndSize.y)); }
void Window::SetHeight(float height) { SetWndSize(Vec2(wndSize.x, height)); }

Rect Window::GetWndRect() const
{
    switch (alignment)
    {
    case Alignment::Center:
        return Rect(wndPos.x - wndSize.x / 2.0f, wndPos.y - wndSize.y / 2.0f, wndPos.x + wndSize.x / 2.0f, wndPos.y + wndSize.y / 2.0f);
    case Alignment::Right:
        return Rect(kBaseWidth - wndSize.x, wndPos.y, kBaseWidth, wndPos.y + wndSize.y);
    case Alignment::Top:
        return Rect(wndPos.x, 0.0f, wndPos.x + wndSize.x, wndSize.y);
    case Alignment::Bottom:
        return Rect(wndPos.x, kBaseHeight - wndSize.y, wndPos.x + wndSize.x, kBaseHeight);
    default:
        return Rect(wndPos.x, wndPos.y, wndPos.x + wndSize.x, wndPos.y + wndSize.y);
    }
}

Rect Window::GetAbsoluteRect() const
{
    const Rect local = GetWndRect();
    if (!parent)
        return local;
    const Rect p = parent->GetAbsoluteRect();
    return Rect(p.x1 + local.x1, p.y1 + local.y1, p.x1 + local.x1 + wndSize.x, p.y1 + local.y1 + wndSize.y);
}

void Window::Show(bool show)
{
    SetVisible(show);
    Enable(show);
}

void Window::Enable(bool enable) { enabled = enable; }

void Window::ShowChildren(bool show)
{
    for (Window* c : children)
        c->Show(show);
}

void Window::Update()
{
    // Hover: the cursor entering or leaving the window's absolute rectangle.
    if (HasUI() && UI().cursorVisible)
    {
        const bool over = GetAbsoluteRect().In(UI().cursor);
        if (over != cursorOverWindow)
        {
            if (over)
                OnFocusReceive();
            else
                OnFocusLost();
        }
    }
    for (Window* c : children)
        if (c->IsShown())
            c->Update();
}

void Window::Draw()
{
    for (Window* c : children)
        if (c->IsShown() && !c->GetCustomDraw())
            c->Draw();
}

bool Window::OnMouseAction(float x, float y, int mouseAction)
{
    cursorPos.set(x, y);
    int action = mouseAction;
    if (action == WINDOW_LBUTTON_DOWN && HasUI())
    {
        const std::uint32_t now = UI().timeMs;
        if (lastClickTime != 0 && now - lastClickTime < kDoubleClickMs)
        {
            action = WINDOW_LBUTTON_DB_CLICK;
            lastClickTime = 0;
        }
        else
        {
            lastClickTime = now;
        }
    }
    if (!parent)
    {
        // The root takes UI-space coordinates.
        const Rect r = GetWndRect();
        if (!r.In(x, y))
            return false;
        cursorPos.set(x - r.x1, y - r.y1);
    }
    if (mouseCapturer)
    {
        const Rect r = mouseCapturer->GetWndRect();
        mouseCapturer->OnMouseAction(cursorPos.x - r.x1, cursorPos.y - r.y1, action);
        return true;
    }
    switch (action)
    {
    case WINDOW_MOUSE_MOVE: OnMouseMove(); break;
    case WINDOW_MOUSE_WHEEL_DOWN: OnMouseScroll(1.0f); break;
    case WINDOW_MOUSE_WHEEL_UP: OnMouseScroll(-1.0f); break;
    case WINDOW_LBUTTON_DOWN:
        if (OnMouseDown(MOUSE_1))
            return true;
        break;
    case WINDOW_RBUTTON_DOWN:
        if (OnMouseDown(MOUSE_2))
            return true;
        break;
    case WINDOW_CBUTTON_DOWN:
        if (OnMouseDown(MOUSE_3))
            return true;
        break;
    case WINDOW_LBUTTON_DB_CLICK:
        if (OnDbClick())
            return true;
        break;
    default: break;
    }
    // Children, topmost first; a child the cursor just left still gets the event (a pushed
    // button released off it).
    for (auto it = children.rbegin(); it != children.rend(); ++it)
    {
        Window* w = *it;
        if (!w->IsShown())
            continue;
        const Rect r = w->GetWndRect();
        if (r.In(cursorPos))
        {
            if (w->IsEnabled() && w->OnMouseAction(cursorPos.x - r.x1, cursorPos.y - r.y1, action))
                return true;
        }
        else if (w->IsEnabled() && w->CursorOverWindow())
        {
            if (w->OnMouseAction(cursorPos.x - r.x1, cursorPos.y - r.y1, action))
                return true;
        }
    }
    return false;
}

bool Window::OnKeyboardAction(int dik, int keyboardAction)
{
    if (keyboardCapturer && keyboardCapturer->OnKeyboardAction(dik, keyboardAction))
        return true;
    for (auto it = children.rbegin(); it != children.rend(); ++it)
    {
        Window* w = *it;
        if (w->IsEnabled() && w->IsShown() && w->OnKeyboardAction(dik, keyboardAction))
            return true;
    }
    return false;
}

bool Window::OnTextInput(const std::string& utf8)
{
    if (keyboardCapturer && keyboardCapturer->OnTextInput(utf8))
        return true;
    for (auto it = children.rbegin(); it != children.rend(); ++it)
    {
        Window* w = *it;
        if (w->IsEnabled() && w->IsShown() && w->OnTextInput(utf8))
            return true;
    }
    return false;
}

void Window::OnMouseMove() {}
bool Window::OnMouseDown(int) { return false; }
void Window::OnMouseScroll(float) {}

bool Window::OnDbClick()
{
    if (Window* target = GetMessageTarget())
        target->SendMessage(this, WINDOW_LBUTTON_DB_CLICK);
    return false;
}

void Window::OnFocusReceive()
{
    cursorOverWindow = true;
    focusReceiveTime = HasUI() ? UI().timeMs : 0;
    if (Window* target = GetMessageTarget())
        target->SendMessage(this, WINDOW_FOCUS_RECEIVED);
}

void Window::OnFocusLost()
{
    cursorOverWindow = false;
    if (Window* target = GetMessageTarget())
        target->SendMessage(this, WINDOW_FOCUS_LOST);
}

void Window::OnMouseCaptureLost() {}

void Window::SetCapture(Window* child, bool capture)
{
    if (parent)
        parent->SetCapture(this, capture);
    if (capture)
    {
        if (mouseCapturer && mouseCapturer != child)
            mouseCapturer->SendMessage(mouseCapturer, WINDOW_MOUSE_CAPTURE_LOST);
        mouseCapturer = child;
    }
    else
    {
        mouseCapturer = nullptr;
    }
}

void Window::SetKeyboardCapture(Window* child, bool capture)
{
    if (parent)
        parent->SetKeyboardCapture(this, capture);
    if (capture)
    {
        if (keyboardCapturer && keyboardCapturer != child)
            keyboardCapturer->SendMessage(keyboardCapturer, WINDOW_KEYBOARD_CAPTURE_LOST);
        keyboardCapturer = child;
    }
    else
    {
        keyboardCapturer = nullptr;
    }
}

void Window::Reset()
{
    mouseCapturer = nullptr;
    keyboardCapturer = nullptr;
}

void Window::ResetAll()
{
    Reset();
    for (Window* c : children)
        c->Reset();
}

void Window::SendMessage(Window* sender, int msg, void* data)
{
    // CUIWindow::SendMessage: to every enabled child, recursively.
    for (Window* c : children)
        if (c->IsEnabled())
            c->SendMessage(sender, msg, data);
}

Window* Window::GetMessageTarget() const { return messageTarget ? messageTarget : parent; }

Window* Window::GetCurrentMouseHandler()
{
    Window* handler = GetChildMouseHandler();
    return handler ? handler : this;
}

Window* Window::GetChildMouseHandler()
{
    for (auto it = children.rbegin(); it != children.rend(); ++it)
    {
        Window* w = *it;
        if (!w->IsShown() || !w->IsEnabled())
            continue;
        const Rect r = w->GetWndRect();
        if (r.In(cursorPos))
        {
            w->cursorPos.set(cursorPos.x - r.x1, cursorPos.y - r.y1);
            Window* deeper = w->GetChildMouseHandler();
            return deeper ? deeper : w;
        }
    }
    return nullptr;
}

// --- StaticItem --------------------------------------------------------------------------------

bool StaticItem::Init(const std::string& textureName, const std::string& shader)
{
    additive = shader.find("add") != std::string::npos;
    if (const TextureInfo* info = HasUI() ? UI().textures.Find(textureName) : nullptr)
    {
        texture = info->file;
        textureRect = info->rect;
        validTextureRect = true;
        return true;
    }
    // Not a description id: the name is the texture file itself, drawn whole.
    texture = textureName;
    validTextureRect = false;
    textureRect = Rect();
    return true;
}

Vec2 StaticItem::NativeSize() const
{
    if (validTextureRect)
        return Vec2(textureRect.Width(), textureRect.Height());
    if (HasUI() && UI().textureSize && !texture.empty())
        return UI().textureSize(texture);
    return Vec2(0.0f, 0.0f);
}

void StaticItem::Render(const Vec2& pos, const Vec2& size, Color color, float headingRadians, const Vec2* pivot)
{
    if (texture.empty() || !HasUI() || size.x <= 0.0f || size.y <= 0.0f)
        return;
    DrawQuad q;
    q.texture = texture;
    q.color = color;
    q.additive = additive;
    if (validTextureRect)
        q.texels = textureRect;
    else
    {
        // The whole texture: the front end fills in the size (texels of 0,0,-1,-1 say "all").
        q.texels = Rect(0.0f, 0.0f, -1.0f, -1.0f);
    }
    if (mirror == Mirror::Horizontal || mirror == Mirror::Both)
        std::swap(q.texels.x1, q.texels.x2);
    if (mirror == Mirror::Vertical || mirror == Mirror::Both)
        std::swap(q.texels.y1, q.texels.y2);
    q.screen = Rect(pos.x, pos.y, pos.x + size.x, pos.y + size.y);
    (void)headingRadians;
    (void)pivot; // rotation isn't drawn yet: the menu doesn't turn anything but the shniaga's wheels
    UI().AddQuad(std::move(q));
}

// --- TextLines ---------------------------------------------------------------------------------

float TextLines::Line::Width(const Font* f) const
{
    float w = 0.0f;
    if (!f)
        return w;
    for (const SubLine& s : parts)
        w += f->Width(s.text);
    return w;
}

void TextLines::SetText(const std::string& utf8)
{
    if (text == utf8)
        return;
    text = utf8;
    needReparse = true;
}

std::vector<TextLines::Line> TextLines::ParseColors(const std::string& s) const
{
    // "%c[a,r,g,b]" or "%c[name]" switch the colour; "%c[default]" goes back. "\n" (the two
    // characters) starts a new line.
    std::vector<Line> out;
    out.emplace_back();
    Color color = textColor;
    std::string current;
    auto flush = [&]() {
        if (!current.empty())
        {
            out.back().parts.push_back({current, color});
            current.clear();
        }
    };
    for (std::size_t i = 0; i < s.size();)
    {
        if (s.compare(i, 3, "%c[") == 0)
        {
            const auto end = s.find(']', i + 3);
            if (end != std::string::npos)
            {
                flush();
                const std::string spec = s.substr(i + 3, end - i - 3);
                Color named;
                if (spec == "default")
                    color = textColor;
                else if (HasUI() && UI().colors.Find(spec, named))
                    color = named;
                else
                {
                    unsigned v[4] = {255, 255, 255, 255};
                    int n = 0;
                    std::size_t start = 0;
                    while (n < 4 && start <= spec.size())
                    {
                        std::size_t comma = spec.find(',', start);
                        if (comma == std::string::npos)
                            comma = spec.size();
                        v[n++] = static_cast<unsigned>(std::atoi(spec.substr(start, comma - start).c_str())) & 0xFF;
                        start = comma + 1;
                    }
                    if (n == 4)
                        color = ColorArgb(v[0], v[1], v[2], v[3]);
                }
                i = end + 1;
                continue;
            }
        }
        if (s.compare(i, 2, "\\n") == 0)
        {
            flush();
            out.emplace_back();
            i += 2;
            continue;
        }
        if (s[i] == '\n')
        {
            flush();
            out.emplace_back();
            ++i;
            continue;
        }
        current += s[i++];
    }
    flush();
    return out;
}

void TextLines::ParseText(bool force)
{
    if (!force && !needReparse)
        return;
    needReparse = false;
    lines.clear();
    if (!font)
        return;
    std::vector<Line> raw = ParseColors(text);
    if (!complexMode)
    {
        // One line: the whole text (new lines are still recognised).
        lines = std::move(raw);
        return;
    }
    // Word wrap each line to the window's width.
    const float maxWidth = wndSize.x;
    for (const Line& line : raw)
    {
        Line current;
        float currentWidth = 0.0f;
        for (const SubLine& part : line.parts)
        {
            std::size_t start = 0;
            while (start < part.text.size())
            {
                // The next word with its trailing space.
                std::size_t end = part.text.find(' ', start);
                end = end == std::string::npos ? part.text.size() : end + 1;
                const std::string word = part.text.substr(start, end - start);
                const float w = font->Width(word);
                if (currentWidth > 0.0f && maxWidth > 0.0f && currentWidth + font->Width(word.back() == ' ' ? word.substr(0, word.size() - 1) : word) > maxWidth)
                {
                    lines.push_back(std::move(current));
                    current = Line();
                    currentWidth = 0.0f;
                }
                if (!current.parts.empty() && current.parts.back().color == part.color)
                    current.parts.back().text += word;
                else
                    current.parts.push_back({word, part.color});
                currentWidth += w;
                start = end;
            }
        }
        lines.push_back(std::move(current));
    }
}

float TextLines::GetVisibleHeight()
{
    if (!font)
        return 0.0f;
    ParseText();
    const float h = font->Height();
    return complexMode ? h * static_cast<float>(std::max<std::size_t>(1, lines.size())) : h;
}

float TextLines::GetTextWidth()
{
    if (!font)
        return 0.0f;
    ParseText();
    float w = 0.0f;
    for (const Line& l : lines)
        w = std::max(w, l.Width(font));
    return w;
}

void TextLines::Draw(float absX, float absY)
{
    if (!font || text.empty())
        return;
    ParseText();
    const float lineHeight = font->Height();
    const float visibleHeight = complexMode ? lineHeight * static_cast<float>(lines.size()) : lineHeight;
    float x = absX + textOffset.x;
    float y = absY + textOffset.y;
    switch (align)
    {
    case TextAlign::Center: x += wndSize.x / 2.0f; break;
    case TextAlign::Right: x += wndSize.x; break;
    default: break;
    }
    switch (vAlign)
    {
    case VTextAlign::Center: y += (wndSize.y - visibleHeight) / 2.0f; break;
    case VTextAlign::Bottom: y += wndSize.y - visibleHeight; break;
    default: break;
    }
    for (const Line& line : lines)
    {
        // The line's parts in a row, the whole line aligned around x.
        const float width = line.Width(font);
        float px = align == TextAlign::Center ? x - width / 2.0f : align == TextAlign::Right ? x - width : x;
        for (const SubLine& part : line.parts)
        {
            std::string shown = part.text;
            if (password)
                shown.assign(shown.size(), '*');
            ui::DrawText(*font, shown, px, y, part.color, TextAlign::Left);
            px += font->Width(part.text);
        }
        y += lineHeight;
        if (!complexMode)
            break;
    }
}

void DrawText(const Font& font, const std::string& utf8, float x, float y, Color color, TextAlign align)
{
    if (!HasUI() || font.texture.empty())
        return;
    const float width = align == TextAlign::Left ? 0.0f : font.Width(utf8);
    float px = align == TextAlign::Center ? x - width / 2.0f : align == TextAlign::Right ? x - width : x;
    const float h = font.Height();
    for (unsigned code : font.Codes(utf8))
    {
        const Font::Glyph* g = font.GetGlyph(code);
        if (!g)
            continue;
        const float w = g->width * font.scale;
        if (w > 0.0f && code != ' ')
        {
            DrawQuad q;
            q.texture = font.texture;
            q.color = color;
            q.texels = Rect(g->x, g->y, g->x + g->width, g->y + font.height);
            q.screen = Rect(px, y, px + w, y + h);
            UI().AddQuad(std::move(q));
        }
        px += w * font.interval;
    }
}

// --- Static ------------------------------------------------------------------------------------

Static::Static(const char* name) : Window(name) {}
Static::~Static() = default;

void Static::InitTexture(const std::string& textureName) { InitTextureEx(textureName, "hud\\default"); }

void Static::InitTextureEx(const std::string& textureName, const std::string& shader)
{
    item.Init(textureName, shader);
}

void Static::SetTextureRect(const Rect& r) { item.SetTextureRect(r); }
Rect Static::GetTextureRect() const { return item.TextureRect(); }

TextLines* Static::TextItemControl()
{
    if (!textControl)
    {
        textControl = std::make_unique<TextLines>();
        textControl->SetFont(HasUI() ? UI().fonts.Default() : nullptr);
        textControl->SetWndSize(wndSize);
    }
    return textControl.get();
}

void Static::SetText(const std::string& utf8) { TextItemControl()->SetText(utf8); }
void Static::SetTextST(const std::string& stringId) { SetText(HasUI() ? UI().strings.Translate(stringId) : stringId); }
std::string Static::GetText() const { return textControl ? textControl->GetText() : std::string(); }
void Static::SetFont(const Font* f) { TextItemControl()->SetFont(f); }
const Font* Static::GetFont() const { return textControl ? textControl->GetFont() : nullptr; }
void Static::SetTextColor(Color c) { TextItemControl()->SetTextColor(c); }
Color Static::GetTextColor() const { return textControl ? textControl->GetTextColor() : kWhite; }
void Static::SetTextAlignment(TextAlign a) { TextItemControl()->SetTextAlignment(a); }
void Static::SetVTextAlignment(VTextAlign a) { TextItemControl()->SetVTextAlignment(a); }
void Static::SetTextComplexMode(bool b) { TextItemControl()->SetTextComplexMode(b); }
void Static::SetTextOffset(float x, float y) { TextItemControl()->SetTextOffset(Vec2(x, y)); }
void Static::SetEllipsis(bool b) { TextItemControl()->SetEllipsis(b); }

void Static::AdjustHeightToText()
{
    if (textControl)
        SetHeight(textControl->GetVisibleHeight());
}

void Static::AdjustWidthToText()
{
    if (textControl)
        SetWidth(textControl->GetTextWidth());
}

void Static::Update()
{
    Window::Update();
}

void Static::Draw()
{
    DrawTexture();
    Window::Draw();
    DrawText();
}

void Static::DrawTexture()
{
    if (!textureEnable || !item.HasTexture())
        return;
    const Rect r = GetAbsoluteRect();
    const Vec2 pos(r.x1 + textureOffset.x, r.y1 + textureOffset.y);
    Vec2 size;
    if (stretchTexture)
        size = wndSize;
    else
    {
        size = item.NativeSize();
        if (size.x <= 0.0f || size.y <= 0.0f)
            size = wndSize;
    }
    item.Render(pos, size, textureColor, headingEnabled ? heading : 0.0f);
}

void Static::DrawText()
{
    if (!textControl)
        return;
    textControl->SetWndSize(wndSize);
    const Rect r = GetAbsoluteRect();
    textControl->Draw(r.x1, r.y1);
}

// --- Button ------------------------------------------------------------------------------------

Button::Button(const char* name) : Static(name)
{
    SetTextAlignment(TextAlign::Center);
    SetVTextAlignment(VTextAlign::Center);
    SetTextComplexMode(false);
}

void Button::AddAccelerator(int dik)
{
    if (dik > 0)
        accelerators.push_back(dik);
}

bool Button::OnMouseAction(float x, float y, int mouseAction)
{
    if (Static::OnMouseAction(x, y, mouseAction))
        return true;
    switch (buttonState)
    {
    case BUTTON_NORMAL:
        if (mouseAction == WINDOW_LBUTTON_DOWN || mouseAction == WINDOW_LBUTTON_DB_CLICK)
        {
            buttonState = BUTTON_PUSHED;
            if (Window* target = GetMessageTarget())
                target->SendMessage(this, BUTTON_DOWN);
            return true;
        }
        break;
    case BUTTON_PUSHED:
        if (mouseAction == WINDOW_LBUTTON_UP)
        {
            if (cursorOverWindow)
                OnClick();
            if (!isSwitch)
                buttonState = BUTTON_NORMAL;
            return true;
        }
        if (mouseAction == WINDOW_MOUSE_MOVE && !cursorOverWindow && !isSwitch)
            buttonState = BUTTON_UP;
        break;
    case BUTTON_UP:
        if (mouseAction == WINDOW_MOUSE_MOVE && cursorOverWindow)
            buttonState = BUTTON_PUSHED;
        else if (mouseAction == WINDOW_LBUTTON_UP)
            buttonState = BUTTON_NORMAL;
        break;
    }
    return false;
}

bool Button::OnKeyboardAction(int dik, int keyboardAction)
{
    if (Static::OnKeyboardAction(dik, keyboardAction))
        return true;
    if (keyboardAction == WINDOW_KEY_PRESSED)
    {
        for (int a : accelerators)
            if (a == dik)
            {
                OnClick();
                return true;
            }
    }
    return false;
}

void Button::OnFocusLost()
{
    Static::OnFocusLost();
    if (buttonState == BUTTON_PUSHED && HasUI() && UI().mouseDown[MOUSE_1] && !isSwitch)
        buttonState = BUTTON_NORMAL;
}

void Button::OnClick()
{
    if (Window* target = GetMessageTarget())
        target->SendMessage(this, BUTTON_CLICKED);
}

void Button::DrawTexture()
{
    // Shifted a pixel while pushed.
    if (buttonState == BUTTON_PUSHED)
    {
        textureOffset.x += 1.0f;
        textureOffset.y += 1.0f;
        Static::DrawTexture();
        textureOffset.x -= 1.0f;
        textureOffset.y -= 1.0f;
    }
    else
    {
        Static::DrawTexture();
    }
}

// --- Button3t ----------------------------------------------------------------------------------

Button3t::Button3t(const char* name) : Button(name) {}
Button3t::~Button3t() = default;

void Button3t::InitTexture(const std::string& baseName)
{
    InitStateTexture(S_Enabled, baseName + "_e");
    InitStateTexture(S_Disabled, baseName + "_d");
    InitStateTexture(S_Touched, baseName + "_t");
    InitStateTexture(S_Highlighted, baseName + "_h");
}

void Button3t::InitStateTexture(StateIndex state, const std::string& textureName)
{
    // Only description ids count: a missing state falls back to the enabled one.
    if (HasUI() && UI().textures.Find(textureName))
    {
        states[state].Init(textureName);
        hasState[state] = true;
    }
    else if (state == S_Enabled)
    {
        states[state].Init(textureName);
        hasState[state] = true;
    }
}

void Button3t::SetStateTextColor(StateIndex state, Color c)
{
    stateTextColor[state] = c;
    useStateTextColor[state] = true;
}

void Button3t::SetWndSize(const Vec2& size) { Button::SetWndSize(size); }

void Button3t::Update()
{
    Button::Update();
    if (!IsEnabled())
        current = S_Disabled;
    else if (buttonState == BUTTON_PUSHED)
        current = S_Touched;
    else if (cursorOverWindow)
        current = S_Highlighted;
    else
        current = S_Enabled;
    if (textControl)
    {
        const StateIndex colorState = useStateTextColor[current] ? current : S_Enabled;
        textControl->SetTextColor(stateTextColor[colorState]);
    }
}

void Button3t::DrawTexture()
{
    StateIndex s = current;
    if (!hasState[s])
        s = S_Enabled;
    if (!hasState[s])
        return;
    const Rect r = GetAbsoluteRect();
    states[s].Render(Vec2(r.x1, r.y1), wndSize, textureColor);
}

void Button3t::OnFocusReceive()
{
    Button::OnFocusReceive();
    if (!soundHover.empty() && HasUI() && UI().playSound)
        UI().playSound(soundHover);
}

void Button3t::OnClick()
{
    if (!soundClick.empty() && HasUI() && UI().playSound)
        UI().playSound(soundClick);
    Button::OnClick();
}

// --- CheckButton -------------------------------------------------------------------------------

CheckButton::CheckButton(const char* name) : Button3t(name)
{
    isSwitch = true;
    SetTextAlignment(TextAlign::Left);
}

void CheckButton::InitCheckButton(const std::string& textureName)
{
    Button3t::InitTexture(textureName);
    // The text starts after the box.
    const Vec2 box = states[S_Enabled].NativeSize();
    SetTextOffset(box.x + 2.0f, 0.0f);
}

bool CheckButton::GetCheck() const { return buttonState == BUTTON_PUSHED; }

void CheckButton::SetCheck(bool check) { buttonState = check ? BUTTON_PUSHED : BUTTON_NORMAL; }

bool CheckButton::OnMouseDown(int mouseButton)
{
    if (mouseButton != MOUSE_1)
        return false;
    SetCheck(!GetCheck());
    if (Window* target = GetMessageTarget())
    {
        target->SendMessage(this, GetCheck() ? CHECK_BUTTON_SET : CHECK_BUTTON_RESET);
        target->SendMessage(this, BUTTON_CLICKED);
    }
    return true;
}

bool CheckButton::OnMouseAction(float x, float y, int mouseAction)
{
    // Not the button state machine: a click toggles at once.
    return Static::OnMouseAction(x, y, mouseAction);
}

void CheckButton::SetDependControl(Window* w) { dependControl = w; }

void CheckButton::Update()
{
    Button3t::Update();
    if (dependControl)
        dependControl->Enable(GetCheck());
}

void CheckButton::DrawTexture()
{
    // The box at its own size, not stretched to the whole control.
    StateIndex s = current;
    if (!hasState[s])
        s = S_Enabled;
    if (!hasState[s])
        return;
    const Rect r = GetAbsoluteRect();
    Vec2 size = states[s].NativeSize();
    if (size.x <= 0.0f)
        size = Vec2(wndSize.y, wndSize.y);
    states[s].Render(Vec2(r.x1, r.y1 + (wndSize.y - size.y) / 2.0f), size, textureColor);
}

void CheckButton::SetCurrentOptValue() { SetCheck(GetOptBoolValue()); }
void CheckButton::SaveBackUpOptValue() { backupCheck = GetCheck(); }
void CheckButton::SaveOptValue() { SaveOptStringValue(GetCheck() ? "1" : "0"); }
void CheckButton::UndoOptValue() { SetCheck(backupCheck); }
bool CheckButton::IsChangedOptValue() const { return backupCheck != GetCheck(); }
} // namespace noolith::ui
