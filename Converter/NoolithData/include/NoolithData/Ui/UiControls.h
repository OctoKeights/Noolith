#pragma once

// The rest of X-Ray's controls (OpenXRay xrUICore): scroll bar and scroll view, frame windows and
// lines, progress bar, tabs, list box, edit box, combo box and track bar. Enough of each for the
// main menu and its dialogs; the parts the games' other screens need come with them.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiWindow.h"

#include <string>
#include <vector>

namespace noolith::ui
{
class FrameLine;

/** CUIScrollBar: a vertical (or horizontal) bar with arrows and a box; SCROLLBAR_VSCROLL when moved. */
class ScrollBar : public Window
{
public:
    NOOLITH_DATA_API explicit ScrollBar(const char* windowName = "CUIScrollBar");
    NOOLITH_DATA_API ~ScrollBar() override;

    /** From a scroll_bar.xml profile ("default"), at pos, length long. */
    NOOLITH_DATA_API void InitScrollBar(const Vec2& pos, float length, bool horizontal, const std::string& profile = "default");
    NOOLITH_DATA_API void SetRange(int min, int max);
    NOOLITH_DATA_API void SetScrollPos(int pos);
    int GetScrollPos() const { return scrollPos; }
    int GetMinRange() const { return minRange; }
    int GetMaxRange() const { return maxRange; }
    void SetStepSize(int s) { stepSize = s; }
    void SetPageSize(int s) { pageSize = s; }
    int GetPageSize() const { return pageSize; }
    NOOLITH_DATA_API void TryScrollInc(bool byStep);
    NOOLITH_DATA_API void TryScrollDec(bool byStep);
    NOOLITH_DATA_API void SetHeight(float height) override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    bool IsHorizontal() const { return horizontal; }

private:
    void UpdateBox();
    void ScrollBy(int delta);

    Button3t* decButton = nullptr;
    Button3t* incButton = nullptr;
    Static* box = nullptr;
    FrameLine* back = nullptr; // CUIFrameLineWnd: the track, a _b, _back, _e line
    int minRange = 0;
    int maxRange = 0;
    int scrollPos = 0;
    int stepSize = 1;
    int pageSize = 1;
    bool horizontal = false;
    bool dragging = false;
    float dragOffset = 0.0f;
    float thickness = 15.0f;
};

/** CUIScrollView: children stacked vertically in a scrolling pad. */
class ScrollView : public Window
{
public:
    NOOLITH_DATA_API explicit ScrollView(const char* windowName = "CUIScrollView");
    NOOLITH_DATA_API ~ScrollView() override;

    NOOLITH_DATA_API void InitScrollView();
    NOOLITH_DATA_API void AddWindow(Window* w, bool autoDelete);
    NOOLITH_DATA_API void RemoveWindow(Window* w);
    NOOLITH_DATA_API void Clear();
    NOOLITH_DATA_API bool IsAdded(const Window* w) const;
    NOOLITH_DATA_API float GetDesiredChildWidth() const;
    NOOLITH_DATA_API Vec2 GetPadSize();
    NOOLITH_DATA_API void ScrollToBegin();
    NOOLITH_DATA_API void ScrollToEnd();
    NOOLITH_DATA_API void ScrollToWindow(Window* w);
    NOOLITH_DATA_API void ForceUpdate();
    NOOLITH_DATA_API int GetCurrentScrollPos() const;
    NOOLITH_DATA_API void SetCurrentScrollPos(int pos);
    NOOLITH_DATA_API bool Empty() const;
    NOOLITH_DATA_API std::size_t GetSize() const;
    NOOLITH_DATA_API Window* GetItem(std::size_t index) const;
    NOOLITH_DATA_API virtual void SetSelected(Window* w);
    NOOLITH_DATA_API Window* GetSelected() const;
    Window* Pad() const { return pad; }

    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;

    float leftIndent = 0.0f, rightIndent = 0.0f, upIndent = 0.0f, downIndent = 0.0f;
    float vertInterval = 0.0f;
    bool fixedScrollBar = true;  // always_show_scroll
    bool inverseDir = false;
    bool vertFlip = false;
    bool itemsSelectable = false; // can_select
    std::string scrollBarProfile = "default";

protected:
    NOOLITH_DATA_API void RecalcSize();
    NOOLITH_DATA_API void UpdateScroll();
    NOOLITH_DATA_API bool NeedShowScrollBar() const;
    void OnScrollV();

    Window* pad = nullptr;
    ScrollBar* scrollBar = nullptr;
    Window* selected = nullptr;
    bool needRecalc = true;
};

/** CUIFrameWindow: a 9-piece frame (_lt _t _rt _l _back _r _lb _b _rb) stretched to the window. */
class FrameWindow : public Window
{
public:
    NOOLITH_DATA_API explicit FrameWindow(const char* windowName = "CUIFrameWindow");
    NOOLITH_DATA_API void InitTexture(const std::string& baseName);
    void SetTextureColor(Color c) { color = c; }
    NOOLITH_DATA_API void Draw() override;

private:
    StaticItem pieces[9];
    bool hasPieces = false;
    Color color = kWhite;
};

/** CUIFrameLineWnd: a line of _b, tiled _back, _e pieces (horizontal or vertical), with a title. */
class FrameLine : public Window
{
public:
    NOOLITH_DATA_API explicit FrameLine(const char* windowName = "CUIFrameLineWnd");
    NOOLITH_DATA_API ~FrameLine() override;
    NOOLITH_DATA_API void InitTexture(const std::string& baseName);
    void SetVertical(bool v) { vertical = v; }
    void SetStretch(bool s) { stretch = s; }
    void SetTextureColor(Color c) { color = c; }
    NOOLITH_DATA_API Static* Title();
    NOOLITH_DATA_API void Draw() override;

private:
    StaticItem begin, back, end;
    bool hasTexture = false;
    bool vertical = false;
    bool stretch = true;
    Color color = kWhite;
    Static* title = nullptr;
};

/** CUIProgressBar: a bar filling with its position between min and max. */
class ProgressBar : public Window
{
public:
    enum class Mode
    {
        Horizontal,
        Vertical,
        Back,
        Down,
        FromCenter,
        VertFromCenter
    };

    NOOLITH_DATA_API explicit ProgressBar(const char* windowName = "CUIProgressBar");
    NOOLITH_DATA_API ~ProgressBar() override;
    NOOLITH_DATA_API void SetRange(float min, float max);
    NOOLITH_DATA_API void SetProgressPos(float pos);
    float GetProgressPos() const { return progressPos; }
    float GetRange_min() const { return minPos; }
    float GetRange_max() const { return maxPos; }
    Static* Progress() { return progress; }
    Static* Background() { return background; }
    Mode mode = Mode::Horizontal;
    float inertion = 0.0f;
    Color minColor = kWhite, middleColor = kWhite, maxColor = kWhite;
    bool useColor = false;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;

private:
    Static* progress = nullptr;
    Static* background = nullptr;
    float minPos = 0.0f, maxPos = 1.0f, progressPos = 0.0f, shownPos = 0.0f;
    Vec2 progressSize;
};

/** CUITabControl: a row of 3t buttons, one active (TAB_CHANGED). */
class TabControl : public Window
{
public:
    NOOLITH_DATA_API explicit TabControl(const char* windowName = "CUITabControl");
    NOOLITH_DATA_API ~TabControl() override;
    NOOLITH_DATA_API void AddItem(Button3t* button, const std::string& id);
    NOOLITH_DATA_API void SetActiveTab(const std::string& id);
    NOOLITH_DATA_API const std::string& GetActiveId() const;
    NOOLITH_DATA_API int GetActiveIndex() const;
    NOOLITH_DATA_API void SetActiveTabByIndex(int index);
    NOOLITH_DATA_API Button3t* GetButtonById(const std::string& id) const;
    NOOLITH_DATA_API int GetTabsCount() const;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    // A radio tab control on a token option: the tab ids are the token names.
    NOOLITH_DATA_API void SetCurrentOptValue() override;
    NOOLITH_DATA_API void SaveBackUpOptValue() override;
    NOOLITH_DATA_API void SaveOptValue() override;
    NOOLITH_DATA_API void UndoOptValue() override;
    NOOLITH_DATA_API bool IsChangedOptValue() const override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    bool radio = false;

private:
    struct Tab
    {
        Button3t* button;
        std::string id;
    };
    std::vector<Tab> tabs;
    int active = -1;
    std::string backupId;
};

/** CUIListBoxItem: a row of a list box with text fields. */
class ListBoxItem : public Button3t
{
public:
    NOOLITH_DATA_API explicit ListBoxItem(float height);
    NOOLITH_DATA_API ~ListBoxItem() override;
    NOOLITH_DATA_API Static* GetTextItem();
    NOOLITH_DATA_API Static* AddTextField(const std::string& text, float width);
    NOOLITH_DATA_API void SetSelected(bool selected);
    bool IsSelected() const { return selected; }
    NOOLITH_DATA_API void SetTextColor(Color c);
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    void* tag = nullptr; // the script side keeps its own object here

private:
    Static* textItem = nullptr;
    std::vector<Static*> fields;
    float fieldX = 0.0f;
    bool selected = false;
    Color textColor = kWhite;
};

/** CUIListBox: a scroll view of selectable items (LIST_ITEM_SELECT, LIST_ITEM_CLICKED). */
class ListBox : public ScrollView
{
public:
    NOOLITH_DATA_API explicit ListBox(const char* windowName = "CUIListBox");
    NOOLITH_DATA_API ListBoxItem* AddTextItem(const std::string& text);
    NOOLITH_DATA_API void AddExistingItem(ListBoxItem* item);
    NOOLITH_DATA_API void RemoveItem(ListBoxItem* item);
    NOOLITH_DATA_API void RemoveAll();
    NOOLITH_DATA_API ListBoxItem* GetSelectedItem() const;
    NOOLITH_DATA_API int GetSelectedIndex() const;
    NOOLITH_DATA_API void SetSelectedIndex(int index);
    NOOLITH_DATA_API ListBoxItem* GetItemByIndex(int index) const;
    NOOLITH_DATA_API std::string GetSelectedText() const;
    NOOLITH_DATA_API void ShowSelectedItem(bool show);
    NOOLITH_DATA_API void SetSelected(Window* w) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    float itemHeight = 20.0f;
    const Font* font = nullptr;
    Color textColor = kWhite;
    bool showSelected = true;
    std::string itemTexture = "ui_listline";
};

/** CUIEditBox: a line of typed text (EDIT_TEXT_COMMIT on Enter). */
class EditBox : public FrameLine
{
public:
    NOOLITH_DATA_API explicit EditBox(const char* windowName = "CUIEditBox");
    NOOLITH_DATA_API ~EditBox() override;
    NOOLITH_DATA_API void SetText(const std::string& utf8);
    NOOLITH_DATA_API std::string GetText() const;
    NOOLITH_DATA_API void SetFont(const Font* f);
    NOOLITH_DATA_API void SetTextColor(Color c);
    NOOLITH_DATA_API Static* TextStatic();
    NOOLITH_DATA_API bool OnMouseDown(int mouseButton) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API bool OnTextInput(const std::string& utf8) override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void CaptureFocus(bool capture);
    int maxSymbols = 0;
    bool numbersOnly = false;
    bool readOnly = false;
    bool fileNameMode = false;
    bool password = false;

private:
    Static* text = nullptr;
    bool focused = false;
    std::uint32_t cursorBlinkStart = 0;
};

/** CUIComboBox: a line showing the chosen item, a list dropping down (LIST_ITEM_SELECT). */
class ComboBox : public Window
{
public:
    NOOLITH_DATA_API explicit ComboBox(const char* windowName = "CUIComboBox");
    NOOLITH_DATA_API ~ComboBox() override;
    NOOLITH_DATA_API void InitComboBox(const Vec2& pos, float width);
    NOOLITH_DATA_API ListBoxItem* AddItem(const std::string& text, int tag = -1);
    NOOLITH_DATA_API void ClearList();
    NOOLITH_DATA_API void SetItemIDX(int index);
    NOOLITH_DATA_API void SetItemToken(int tag);
    NOOLITH_DATA_API int CurrentID() const;
    NOOLITH_DATA_API std::string GetText() const;
    NOOLITH_DATA_API void ShowList(bool show);
    NOOLITH_DATA_API void EnableId(int tag);
    NOOLITH_DATA_API void DisableId(int tag);
    NOOLITH_DATA_API void SetTextColor(Color enabled, Color disabled);
    NOOLITH_DATA_API bool OnMouseDown(int mouseButton) override;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void OnFocusLost() override;
    // The option: the console variable's tokens as the entries, the current one selected.
    NOOLITH_DATA_API void SetCurrentOptValue() override;
    NOOLITH_DATA_API void SaveBackUpOptValue() override;
    NOOLITH_DATA_API void SaveOptValue() override;
    NOOLITH_DATA_API void UndoOptValue() override;
    NOOLITH_DATA_API bool IsChangedOptValue() const override;
    int listLength = 4;
    const Font* listFont = nullptr;
    Color listFontColor = kWhite;

private:
    struct Entry
    {
        std::string text;
        int tag;
        bool enabled = true;
    };
    std::vector<Entry> entries;
    FrameLine* lineFrame = nullptr; // the box behind the text (ui_inGame2_combobox_linetext: _b, _back, _e)
    Static* line = nullptr;         // the current entry's text
    FrameWindow* frame = nullptr;
    ListBox* list = nullptr;
    int current = -1;
    int backupTag = -1;
    bool listShown = false;
    Color textEnabled = kWhite, textDisabled = 0xFFAAAAAA;
};

/** CUITrackBar: a slider for a value between min and max (BUTTON_CLICKED when it moves). */
class TrackBar : public FrameLine
{
public:
    NOOLITH_DATA_API explicit TrackBar(const char* windowName = "CUITrackBar");
    NOOLITH_DATA_API ~TrackBar() override;
    NOOLITH_DATA_API void InitTrackBar(const Vec2& pos, const Vec2& size);
    NOOLITH_DATA_API void SetOptFBounds(float min, float max);
    NOOLITH_DATA_API void SetOptIBounds(int min, int max);
    NOOLITH_DATA_API float GetFValue() const;
    NOOLITH_DATA_API int GetIValue() const;
    NOOLITH_DATA_API void SetFValue(float v);
    NOOLITH_DATA_API void SetIValue(int v);
    NOOLITH_DATA_API bool OnMouseAction(float x, float y, int mouseAction) override;
    NOOLITH_DATA_API void Draw() override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API void SetCurrentOptValue() override;
    NOOLITH_DATA_API void SaveBackUpOptValue() override;
    NOOLITH_DATA_API void SaveOptValue() override;
    NOOLITH_DATA_API void UndoOptValue() override;
    NOOLITH_DATA_API bool IsChangedOptValue() const override;
    bool isInteger = false;
    bool invert = false;
    float step = 0.1f;
    bool boundsSet = false; // the XML gave min/max: the console's range isn't used
    Static* outputWindow = nullptr; // the value shown beside, when the XML has one
    std::string outputFormat = "%.0f";

private:
    void UpdatePos();
    void ValueFromCursor(float localX);

    Static* slider = nullptr;
    float minValue = 0.0f, maxValue = 1.0f, value = 0.0f, backupValue = 0.0f;
    bool dragging = false;
    bool enabledTexture = true;
};
} // namespace noolith::ui
