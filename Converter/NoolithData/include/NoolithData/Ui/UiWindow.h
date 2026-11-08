#pragma once

// X-Ray's UI windows (OpenXRay xrUICore): CUIWindow with its tree, mouse and keyboard routing and
// messages, CUIWndCallback, CUIStatic with its texture (CUIStaticItem) and text (CUILines), and
// the buttons (CUIButton, CUI3tButton, CUICheckButton). Behaviour as the originals; drawing goes
// to the Context's draw list. Plain C++, no Unreal.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiCore.h"

#include <functional>
#include <memory>
#include <string>
#include <vector>

// X-Ray's names, which the Windows headers take for their own functions when they're included
// before this (SendMessageW, MessageBoxW).
#ifdef SendMessage
#undef SendMessage
#endif
#ifdef MessageBox
#undef MessageBox
#endif
#ifdef CreateWindow
#undef CreateWindow
#endif

namespace noolith::ui
{
/** EUIMessages (xrUICore/UIMessages.h), the values as OpenXRay has them. */
enum Msg : int
{
    WINDOW_LBUTTON_DOWN = 0,
    WINDOW_RBUTTON_DOWN,
    WINDOW_CBUTTON_DOWN,
    WINDOW_LBUTTON_UP,
    WINDOW_RBUTTON_UP,
    WINDOW_CBUTTON_UP,
    WINDOW_MOUSE_MOVE,
    WINDOW_MOUSE_WHEEL_UP,
    WINDOW_MOUSE_WHEEL_DOWN,
    WINDOW_MOUSE_WHEEL_LEFT,
    WINDOW_MOUSE_WHEEL_RIGHT,
    WINDOW_LBUTTON_DB_CLICK,
    WINDOW_KEY_PRESSED,
    WINDOW_KEY_RELEASED,
    WINDOW_KEY_HOLD,
    WINDOW_MOUSE_CAPTURE_LOST,
    WINDOW_KEYBOARD_CAPTURE_LOST,
    WINDOW_FOCUS_RECEIVED,
    WINDOW_FOCUS_LOST,
    BUTTON_CLICKED,
    BUTTON_DOWN,
    TAB_CHANGED,
    CHECK_BUTTON_SET,
    CHECK_BUTTON_RESET,
    RADIOBUTTON_SET,
    DRAG_DROP_ITEM_DRAG,
    DRAG_DROP_ITEM_DROP,
    DRAG_DROP_ITEM_DB_CLICK,
    DRAG_DROP_ITEM_LBUTTON_CLICK,
    DRAG_DROP_ITEM_RBUTTON_CLICK,
    DRAG_DROP_ITEM_SELECTED,
    DRAG_DROP_ITEM_FOCUSED_UPDATE,
    SCROLLBOX_MOVE,
    SCROLLBAR_VSCROLL,
    SCROLLBAR_HSCROLL,
    SCROLLBAR_NEEDUPDATE,
    CHILD_CHANGED_SIZE,
    LIST_ITEM_CLICKED,
    LIST_ITEM_SELECT,
    LIST_ITEM_UNSELECT,
    LIST_ITEM_FOCUS_RECEIVED,
    PROPERTY_CLICKED,
    MESSAGE_BOX_OK_CLICKED,
    MESSAGE_BOX_YES_CLICKED,
    MESSAGE_BOX_QUIT_WIN_CLICKED,
    MESSAGE_BOX_QUIT_GAME_CLICKED,
    MESSAGE_BOX_NO_CLICKED,
    MESSAGE_BOX_CANCEL_CLICKED,
    MESSAGE_BOX_COPY_CLICKED,
    TALK_DIALOG_TRADE_BUTTON_CLICKED,
    TALK_DIALOG_UPGRADE_BUTTON_CLICKED,
    TALK_DIALOG_QUESTION_CLICKED,
    PDA_TASK_SET_TARGET_MAP,
    PDA_TASK_SHOW_MAP_SPOT,
    PDA_TASK_HIDE_MAP_SPOT,
    PDA_TASK_SHOW_HINT,
    PDA_TASK_HIDE_HINT,
    PDA_TASK_RELOAD_FILTERS,
    INVENTORY_DROP_ACTION,
    INVENTORY_EAT_ACTION,
    INVENTORY_EAT2_ACTION,
    INVENTORY_EAT3_ACTION,
    INVENTORY_EAT4_ACTION,
    INVENTORY_EAT5_ACTION,
    INVENTORY_DONATE_ACTION,
    INVENTORY_PLAY_ACTION,
    INVENTORY_TO_BELT_ACTION,
    INVENTORY_TO_SLOT_ACTION,
    INVENTORY_TO_BAG_ACTION,
    INVENTORY_ATTACH_ADDON,
    INVENTORY_REPAIR,
    INVENTORY_ATTACH_SCOPE_ADDON,
    INVENTORY_DETACH_SCOPE_ADDON,
    INVENTORY_ATTACH_SILENCER_ADDON,
    INVENTORY_DETACH_SILENCER_ADDON,
    INVENTORY_ATTACH_GRENADE_LAUNCHER_ADDON,
    INVENTORY_DETACH_GRENADE_LAUNCHER_ADDON,
    INVENTORY_RELOAD_MAGAZINE,
    INVENTORY_UNLOAD_MAGAZINE,
    INVENTORY_SELL_ITEM,
    EDIT_TEXT_COMMIT,
    EDIT_TEXT_CANCEL,
    MAP_SHOW_HINT,
    MAP_HIDE_HINT,
    MAP_SELECT_SPOT,
    MAP_SELECT_SPOT2,
    MAP_CHANGE_SPOT_HINT_ACT,
    MAP_REMOVE_SPOT_ACT,
    MAIN_MENU_RELOADED,
};

enum class Alignment
{
    None,
    Left,
    Right,
    Top,
    Bottom,
    Center
};

enum class TextAlign
{
    Left,
    Right,
    Center
};

enum class VTextAlign
{
    Top,
    Center,
    Bottom
};

enum MouseButton
{
    MOUSE_1 = 0,
    MOUSE_2 = 1,
    MOUSE_3 = 2
};

class Window;

/** CUIWndCallback: named events (control + message) with a function. */
class WndCallback
{
public:
    using Function = std::function<void(Window* sender, void* data)>;

    NOOLITH_DATA_API void AddCallback(Window* control, int msg, Function f);
    NOOLITH_DATA_API void AddCallbackStr(const std::string& controlName, int msg, Function f);
    /** True if a callback matched. */
    NOOLITH_DATA_API bool OnEvent(Window* sender, int msg, void* data);
    NOOLITH_DATA_API void ClearCallbacks();

private:
    struct Callback
    {
        Window* control = nullptr;
        std::string controlName;
        int msg = 0;
        Function function;
    };
    std::vector<Callback> callbacks;
};

/**
 * CUIWindow: a rectangle in its parent's space with children drawn in order (the last on top),
 * mouse events going to the topmost child under the cursor, and messages going up to the
 * message target (the parent unless set).
 */
class Window
{
public:
    NOOLITH_DATA_API explicit Window(const char* windowName = "");
    NOOLITH_DATA_API virtual ~Window();
    Window(const Window&) = delete;
    Window& operator=(const Window&) = delete;

    // Tree
    NOOLITH_DATA_API void AttachChild(Window* child);
    NOOLITH_DATA_API void DetachChild(Window* child);
    NOOLITH_DATA_API void DetachAll();
    NOOLITH_DATA_API bool IsChild(const Window* child) const;
    NOOLITH_DATA_API Window* FindChild(const std::string& name) const;
    Window* GetParent() const { return parent; }
    void SetParent(Window* p) { parent = p; }
    const std::vector<Window*>& GetChildWndList() const { return children; }
    std::vector<Window*>& GetChildWndList() { return children; }
    void SetAutoDelete(bool b) { autoDelete = b; }
    bool IsAutoDelete() const { return autoDelete; }

    // Geometry (UI units, local to the parent)
    NOOLITH_DATA_API virtual void SetWndPos(const Vec2& pos);
    NOOLITH_DATA_API virtual void SetWndSize(const Vec2& size);
    NOOLITH_DATA_API virtual void SetWndRect(const Rect& rect);
    NOOLITH_DATA_API virtual void SetWidth(float width);
    NOOLITH_DATA_API virtual void SetHeight(float height);
    const Vec2& GetWndPos() const { return wndPos; }
    const Vec2& GetWndSize() const { return wndSize; }
    float GetWidth() const { return wndSize.x; }
    float GetHeight() const { return wndSize.y; }
    NOOLITH_DATA_API Rect GetWndRect() const; // with the alignment applied
    NOOLITH_DATA_API Rect GetAbsoluteRect() const;
    NOOLITH_DATA_API void GetAbsoluteRect(Rect& out) const { out = GetAbsoluteRect(); }
    void SetAlignment(Alignment a) { alignment = a; }
    Alignment GetAlignment() const { return alignment; }

    // Visibility
    NOOLITH_DATA_API virtual void Show(bool show);
    bool IsShown() const { return showMe; }
    NOOLITH_DATA_API virtual void Enable(bool enable);
    bool IsEnabled() const { return enabled; }
    NOOLITH_DATA_API void ShowChildren(bool show);
    void SetVisible(bool v) { showMe = v; }
    bool GetVisible() const { return showMe; }
    bool CursorOverWindow() const { return cursorOverWindow; }
    bool GetCustomDraw() const { return customDraw; }
    void SetCustomDraw(bool b) { customDraw = b; }

    const std::string& WindowName() const { return windowName; }
    void SetWindowName(const std::string& name) { windowName = name; }

    /** CUIOptionsItem: the console setting a control shows (<options_item entry group>), if any. */
    std::string optionEntry;
    std::string optionGroup;
    /** Registers the control with the options manager for its group (AssignProps). */
    NOOLITH_DATA_API void AssignOptionProps(const std::string& entry, const std::string& group);
    NOOLITH_DATA_API virtual void SetCurrentOptValue() {} // console -> control
    NOOLITH_DATA_API virtual void SaveBackUpOptValue() {} // control -> backup
    NOOLITH_DATA_API virtual void SaveOptValue() {}       // control -> console
    NOOLITH_DATA_API virtual void UndoOptValue() {}       // backup -> control
    NOOLITH_DATA_API virtual bool IsChangedOptValue() const { return false; }
    NOOLITH_DATA_API virtual void OnOptionsMessage(const std::string& message) { (void)message; }
    // The console value of this control's entry, through the context's console.
    NOOLITH_DATA_API bool GetOptBoolValue() const;
    NOOLITH_DATA_API float GetOptFloatValue(float& min, float& max) const;
    NOOLITH_DATA_API int GetOptIntegerValue(int& min, int& max) const;
    NOOLITH_DATA_API std::string GetOptTokenValue() const;
    NOOLITH_DATA_API void SaveOptStringValue(const std::string& value) const;

    // Each frame
    NOOLITH_DATA_API virtual void Update();
    NOOLITH_DATA_API virtual void Draw();

    // Input (coordinates local to this window, except at the root where they are UI space)
    NOOLITH_DATA_API virtual bool OnMouseAction(float x, float y, int mouseAction);
    NOOLITH_DATA_API virtual bool OnKeyboardAction(int dik, int keyboardAction);
    NOOLITH_DATA_API virtual bool OnTextInput(const std::string& utf8);
    NOOLITH_DATA_API virtual void OnMouseMove();
    NOOLITH_DATA_API virtual bool OnMouseDown(int mouseButton);
    NOOLITH_DATA_API virtual void OnMouseScroll(float direction);
    NOOLITH_DATA_API virtual bool OnDbClick();
    NOOLITH_DATA_API virtual void OnFocusReceive();
    NOOLITH_DATA_API virtual void OnFocusLost();
    NOOLITH_DATA_API virtual void OnMouseCaptureLost();
    const Vec2& GetCursorPos() const { return cursorPos; } // local, the last seen

    // Capture (routed down from the root)
    NOOLITH_DATA_API void SetCapture(Window* child, bool capture);
    NOOLITH_DATA_API void SetKeyboardCapture(Window* child, bool capture);
    NOOLITH_DATA_API void Reset();
    NOOLITH_DATA_API void ResetAll();

    // Messages
    NOOLITH_DATA_API virtual void SendMessage(Window* sender, int msg, void* data = nullptr);
    void SetMessageTarget(Window* target) { messageTarget = target; }
    NOOLITH_DATA_API Window* GetMessageTarget() const;

    /** The deepest shown and enabled child under the cursor (GetChildMouseHandler), or this. */
    NOOLITH_DATA_API Window* GetCurrentMouseHandler();

protected:
    NOOLITH_DATA_API Window* GetChildMouseHandler();

    Window* parent = nullptr;
    std::vector<Window*> children;
    Window* mouseCapturer = nullptr;
    Window* keyboardCapturer = nullptr;
    Window* messageTarget = nullptr;
    Vec2 wndPos;
    Vec2 wndSize;
    Vec2 cursorPos;
    Alignment alignment = Alignment::None;
    std::string windowName;
    bool showMe = true;
    bool enabled = true;
    bool autoDelete = false;
    bool cursorOverWindow = false;
    bool customDraw = false;
    std::uint32_t lastClickTime = 0;
    std::uint32_t focusReceiveTime = 0;
};

/** CUIStaticItem: a texture rectangle drawn at a position and size. */
class StaticItem
{
public:
    /** The texture: a description id ("ui_inGame2_slider") or a file ("ui\video_water_crop"). True if found. */
    NOOLITH_DATA_API bool Init(const std::string& textureName, const std::string& shader = "hud\\default");
    NOOLITH_DATA_API void Render(const Vec2& pos, const Vec2& size, Color color, float heading = 0.0f, const Vec2* pivot = nullptr);

    const std::string& Texture() const { return texture; }
    const Rect& TextureRect() const { return textureRect; }
    void SetTextureRect(const Rect& r)
    {
        textureRect = r;
        validTextureRect = true;
    }
    /** The rectangle's size (texels), or the texture's own size when the host knows it, or 0,0. */
    NOOLITH_DATA_API Vec2 NativeSize() const;
    bool HasTexture() const { return !texture.empty(); }
    bool additive = false;
    enum class Mirror
    {
        None,
        Horizontal,
        Vertical,
        Both
    } mirror = Mirror::None;

private:
    std::string texture;
    Rect textureRect;
    bool validTextureRect = false;
};

/** CUILines: text in a window: alignment, colour, font, word wrap (complex mode), "\n" and %c colours. */
class TextLines
{
public:
    NOOLITH_DATA_API void SetText(const std::string& utf8);
    const std::string& GetText() const { return text; }
    void SetFont(const Font* f)
    {
        font = f;
        needReparse = true;
    }
    const Font* GetFont() const { return font; }
    void SetTextColor(Color c) { textColor = c; }
    Color GetTextColor() const { return textColor; }
    void SetTextAlignment(TextAlign a) { align = a; }
    TextAlign GetTextAlignment() const { return align; }
    void SetVTextAlignment(VTextAlign a) { vAlign = a; }
    VTextAlign GetVTextAlignment() const { return vAlign; }
    void SetTextComplexMode(bool b)
    {
        complexMode = b;
        needReparse = true;
    }
    bool GetTextComplexMode() const { return complexMode; }
    void SetEllipsis(bool b) { ellipsis = b; }
    void SetPasswordMode(bool b) { password = b; }
    void SetTextOffset(const Vec2& o) { textOffset = o; }
    const Vec2& GetTextOffset() const { return textOffset; }
    void SetWndSize(const Vec2& s)
    {
        if (s.x != wndSize.x || s.y != wndSize.y)
            needReparse = true;
        wndSize = s;
    }
    NOOLITH_DATA_API float GetVisibleHeight();
    NOOLITH_DATA_API float GetTextWidth();
    NOOLITH_DATA_API void Draw(float absX, float absY);
    NOOLITH_DATA_API void ParseText(bool force = false);

private:
    struct SubLine
    {
        std::string text;
        Color color;
    };
    struct Line
    {
        std::vector<SubLine> parts;
        float Width(const Font* f) const;
    };
    std::vector<Line> ParseColors(const std::string& s) const;

    std::string text;
    const Font* font = nullptr;
    Color textColor = kWhite;
    TextAlign align = TextAlign::Left;
    VTextAlign vAlign = VTextAlign::Top;
    Vec2 textOffset;
    Vec2 wndSize;
    bool complexMode = false;
    bool ellipsis = false;
    bool password = false;
    bool needReparse = true;
    std::vector<Line> lines;
};

/** Draws a font's text at a point in UI units (the font's own alignment around x). */
NOOLITH_DATA_API void DrawText(const Font& font, const std::string& utf8, float x, float y, Color color, TextAlign align = TextAlign::Left);

/** CUIStatic: a window with a texture and text. */
class Static : public Window
{
public:
    NOOLITH_DATA_API explicit Static(const char* windowName = "CUIStatic");
    NOOLITH_DATA_API ~Static() override;

    NOOLITH_DATA_API void InitTexture(const std::string& textureName);
    NOOLITH_DATA_API void InitTextureEx(const std::string& textureName, const std::string& shader);
    NOOLITH_DATA_API void SetTextureRect(const Rect& r);
    NOOLITH_DATA_API Rect GetTextureRect() const;
    void SetTextureColor(Color c) { textureColor = c; }
    Color GetTextureColor() const { return textureColor; }
    void SetStretchTexture(bool b) { stretchTexture = b; }
    bool GetStretchTexture() const { return stretchTexture; }
    void SetTextureOffset(float x, float y) { textureOffset.set(x, y); }
    void TextureOn() { textureEnable = true; }
    void TextureOff() { textureEnable = false; }
    StaticItem& GetStaticItem() { return item; }
    const StaticItem& GetStaticItem() const { return item; }

    NOOLITH_DATA_API TextLines* TextItemControl();
    NOOLITH_DATA_API void SetText(const std::string& utf8);
    NOOLITH_DATA_API void SetTextST(const std::string& stringId); // translated
    NOOLITH_DATA_API std::string GetText() const;
    NOOLITH_DATA_API void SetFont(const Font* f);
    NOOLITH_DATA_API const Font* GetFont() const;
    NOOLITH_DATA_API void SetTextColor(Color c);
    NOOLITH_DATA_API Color GetTextColor() const;
    NOOLITH_DATA_API void SetTextAlignment(TextAlign a);
    NOOLITH_DATA_API void SetVTextAlignment(VTextAlign a);
    NOOLITH_DATA_API void SetTextComplexMode(bool b);
    NOOLITH_DATA_API void SetTextOffset(float x, float y);
    NOOLITH_DATA_API void SetEllipsis(bool b);
    NOOLITH_DATA_API void AdjustHeightToText();
    NOOLITH_DATA_API void AdjustWidthToText();

    void SetHeading(float radians) { heading = radians; }
    void EnableHeading(bool b) { headingEnabled = b; }
    void SetConstHeading(bool b) { constHeading = b; }
    void SetHint(const std::string& h) { hint = h; }

    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API virtual void DrawTexture();
    NOOLITH_DATA_API virtual void DrawText();

protected:
    StaticItem item;
    std::unique_ptr<TextLines> textControl;
    Vec2 textureOffset;
    Color textureColor = kWhite;
    bool stretchTexture = false;
    bool textureEnable = true;
    bool headingEnabled = false;
    bool constHeading = false;
    float heading = 0.0f;
    std::string hint;
};

/** CUIButton: a static that clicks (BUTTON_CLICKED) when pressed and released over it. */
class Button : public Static
{
public:
    enum State
    {
        BUTTON_NORMAL,
        BUTTON_PUSHED,
        BUTTON_UP
    };

    NOOLITH_DATA_API explicit Button(const char* windowName = "CUIButton");

    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void OnFocusLost() override;
    NOOLITH_DATA_API virtual void OnClick();
    NOOLITH_DATA_API void DrawTexture() override;
    State GetButtonState() const { return buttonState; }
    void SetButtonState(State s) { buttonState = s; }
    void SetSwitch(bool b) { isSwitch = b; }
    /** Keys (DIK codes) that click the button. */
    NOOLITH_DATA_API void AddAccelerator(int dik);
    void SetHint(const std::string& h) { buttonHint = h; }

protected:
    State buttonState = BUTTON_NORMAL;
    bool isSwitch = false;
    std::vector<int> accelerators;
    std::string buttonHint;
};

/** CUI3tButton: a button with a texture per state (_e enabled, _h highlighted, _t touched, _d disabled). */
class Button3t : public Button
{
public:
    enum StateIndex
    {
        S_Enabled = 0,
        S_Disabled = 1,
        S_Highlighted = 2,
        S_Touched = 3
    };

    NOOLITH_DATA_API explicit Button3t(const char* windowName = "CUI3tButton");
    NOOLITH_DATA_API ~Button3t() override;

    /** The four textures from a base name ("ui_inGame2_Mp_bigbuttone" + "_e" ...). */
    NOOLITH_DATA_API void InitTexture(const std::string& baseName);
    NOOLITH_DATA_API void InitStateTexture(StateIndex state, const std::string& textureName);
    NOOLITH_DATA_API void SetStateTextColor(StateIndex state, Color c);
    NOOLITH_DATA_API void SetWndSize(const Vec2& size) override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void DrawTexture() override;
    NOOLITH_DATA_API void OnFocusReceive() override;
    NOOLITH_DATA_API void OnClick() override;
    std::string soundHover; // "sound_h"
    std::string soundClick; // "sound_t"
    void SetFrameMode(bool b) { frameMode = b; }
    void SetVertical(bool b) { vertical = b; }

protected:
    StaticItem states[4];
    bool hasState[4] = {false, false, false, false};
    Color stateTextColor[4] = {kWhite, 0xFFAAAAAA, kWhite, kWhite};
    bool useStateTextColor[4] = {true, true, false, false};
    StateIndex current = S_Enabled;
    bool frameMode = false;
    bool vertical = false;
};

/** CUICheckButton: a switch 3t button with the text beside the box (CHECK_BUTTON_SET / RESET). */
class CheckButton : public Button3t
{
public:
    NOOLITH_DATA_API explicit CheckButton(const char* windowName = "CUICheckButton");
    NOOLITH_DATA_API void InitCheckButton(const std::string& textureName = "ui_checker");
    NOOLITH_DATA_API bool GetCheck() const;
    NOOLITH_DATA_API void SetCheck(bool check);
    NOOLITH_DATA_API bool OnMouseDown(int mouseButton) override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void SetDependControl(Window* w);
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void DrawTexture() override;
    NOOLITH_DATA_API void SetCurrentOptValue() override;
    NOOLITH_DATA_API void SaveBackUpOptValue() override;
    NOOLITH_DATA_API void SaveOptValue() override;
    NOOLITH_DATA_API void UndoOptValue() override;
    NOOLITH_DATA_API bool IsChangedOptValue() const override;

private:
    Window* dependControl = nullptr;
    bool backupCheck = false;
};
} // namespace noolith::ui
