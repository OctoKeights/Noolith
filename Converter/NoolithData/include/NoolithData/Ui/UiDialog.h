#pragma once

// Dialogs (OpenXRay xrGame/ui/UIDialogWnd, xrGame/UIDialogHolder): windows shown on the holder's
// stack, the top one taking the input; the message box (xrUICore/MessageBox, xrGame/ui/
// UIMessageBoxEx); and the script dialog base (xrGame/ui/UIScriptWnd: CUIScriptWnd) with its
// named callbacks.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiControls.h"

#include <functional>
#include <string>
#include <vector>

namespace noolith::ui
{
class DialogHolder;

/** CUIDialogWnd: a window that is shown through a holder (ShowDialog / HideDialog). */
class DialogWnd : public Window
{
public:
    NOOLITH_DATA_API explicit DialogWnd(const char* windowName = "CUIDialogWnd");
    NOOLITH_DATA_API ~DialogWnd() override;

    NOOLITH_DATA_API void ShowDialog(bool hideIndicators);
    NOOLITH_DATA_API void HideDialog();
    NOOLITH_DATA_API void Show(bool show) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    virtual bool StopAnyMove() const { return true; }
    virtual bool NeedCursor() const { return true; }
    virtual bool NeedCenterCursor() const { return true; }
    virtual bool WorkInPause() const { return workInPause; }
    virtual bool Dispatch(int cmd, int param)
    {
        (void)cmd;
        (void)param;
        return true;
    }
    void SetHolder(DialogHolder* h) { holder = h; }
    DialogHolder* GetHolder() const { return holder; }
    bool workInPause = false;

protected:
    DialogHolder* holder = nullptr;
};

/** CDialogHolder: the open dialogs; input goes to the top one, all shown ones are drawn. */
class DialogHolder
{
public:
    NOOLITH_DATA_API DialogHolder();
    NOOLITH_DATA_API virtual ~DialogHolder();

    NOOLITH_DATA_API void StartDialog(DialogWnd* dialog, bool hideIndicators);
    NOOLITH_DATA_API void StopDialog(DialogWnd* dialog);
    NOOLITH_DATA_API DialogWnd* TopInputReceiver() const;
    NOOLITH_DATA_API bool IsDialogOpen(const DialogWnd* dialog) const;
    NOOLITH_DATA_API std::size_t OpenCount() const { return receivers.size(); }

    /** Each frame: updates the dialogs, then draws them in order. */
    NOOLITH_DATA_API void OnFrame();
    NOOLITH_DATA_API void DoRenderDialogs();

    /** Input from the host, in UI units / DIK codes; true if a dialog took it. */
    NOOLITH_DATA_API bool OnMouseMove(float x, float y);
    NOOLITH_DATA_API bool OnMouseButton(int mouseButton, bool down);
    NOOLITH_DATA_API bool OnMouseWheel(float deltaY);
    NOOLITH_DATA_API bool OnKey(int dik, bool down);
    NOOLITH_DATA_API bool OnKeyHold(int dik);
    NOOLITH_DATA_API bool OnTextInput(const std::string& utf8);

    virtual bool IgnorePause() const { return false; }
    /** Whether the cursor should show: the top dialog wants one. */
    NOOLITH_DATA_API bool NeedCursor() const;

protected:
    struct RenderItem
    {
        DialogWnd* wnd;
        bool enabled;
    };
    std::vector<DialogWnd*> receivers;
    std::vector<RenderItem> toRender;
};

/** The current dialog holder (the main menu's, or the in-game one). */
NOOLITH_DATA_API DialogHolder* CurrentDialogHolder();
NOOLITH_DATA_API void SetCurrentDialogHolder(DialogHolder* holder);

/** CUIMessageBox: a template of ui/message_box.xml: text, picture and buttons by type. */
class MessageBox : public Static
{
public:
    enum Style
    {
        MESSAGEBOX_OK = 0,
        MESSAGEBOX_INFO,
        MESSAGEBOX_YES_NO,
        MESSAGEBOX_YES_NO_CANCEL,
        MESSAGEBOX_DIRECT_IP,
        MESSAGEBOX_PASSWORD,
        MESSAGEBOX_RA_LOGIN,
        MESSAGEBOX_QUIT_WINDOWS,
        MESSAGEBOX_QUIT_GAME,
        MESSAGEBOX_YES_NO_COPY
    };

    NOOLITH_DATA_API MessageBox();
    NOOLITH_DATA_API ~MessageBox() override;
    NOOLITH_DATA_API bool InitMessageBox(const std::string& templateName);
    NOOLITH_DATA_API void SetText(const std::string& utf8);
    NOOLITH_DATA_API std::string GetText() const;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    Style GetStyle() const { return style; }
    NOOLITH_DATA_API std::string GetHost() const;
    NOOLITH_DATA_API std::string GetPassword() const;
    NOOLITH_DATA_API void SetHost(const std::string& host);
    NOOLITH_DATA_API void SetPassword(const std::string& password);

private:
    void Clear();
    void OnYesOk();

    Style style = MESSAGEBOX_OK;
    Static* picture = nullptr;
    Static* messageText = nullptr;
    Button3t* buttonYesOk = nullptr;
    Button3t* buttonNo = nullptr;
    Button3t* buttonCancel = nullptr;
    Button3t* buttonCopy = nullptr;
    EditBox* editHost = nullptr;
    EditBox* editPassword = nullptr;
    EditBox* editUserPassword = nullptr;
    EditBox* editLogin = nullptr;
};

/** CUIMessageBoxEx: a message box as a dialog, forwarding its result to its message target. */
class MessageBoxEx : public DialogWnd
{
public:
    NOOLITH_DATA_API MessageBoxEx();
    NOOLITH_DATA_API ~MessageBoxEx() override;
    NOOLITH_DATA_API void InitMessageBox(const std::string& templateName);
    NOOLITH_DATA_API void SetText(const std::string& utf8);
    NOOLITH_DATA_API std::string GetText() const;
    NOOLITH_DATA_API std::string GetHost() const;
    NOOLITH_DATA_API std::string GetPassword() const;
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    bool NeedCenterCursor() const override { return false; }
    std::function<void()> onOk;
    std::function<void()> onNo;
    MessageBox* Box() const { return box; }

private:
    MessageBox* box = nullptr;
};

/**
 * CUIDialogWndEx, the scripts' CUIScriptWnd: a dialog with Register(control, name) and
 * AddCallback(name, event, function). A callback that matches an event takes it; others go on
 * to the children. The script side derives from it (OnKeyboard, Update, Dispatch hooks).
 */
class ScriptWnd : public DialogWnd
{
public:
    using Callback = std::function<void()>;

    NOOLITH_DATA_API ScriptWnd();
    NOOLITH_DATA_API ~ScriptWnd() override;

    NOOLITH_DATA_API void Register(Window* control);
    NOOLITH_DATA_API void Register(Window* control, const std::string& name);
    NOOLITH_DATA_API void AddCallback(const std::string& controlName, int msg, Callback f);
    NOOLITH_DATA_API void SendMessage(Window* sender, int msg, void* data = nullptr) override;
    NOOLITH_DATA_API bool Load(const std::string& xmlFile);
    /** The sender of the callback being run (the scripts don't get it, but the engine side may). */
    Window* LastSender() const { return lastSender; }

    /** Hooks the script side overrides: a key (true if handled), the frame, Dispatch. */
    std::function<bool(int dik, int action)> onKeyboard;
    std::function<void()> onUpdate;
    std::function<bool(int cmd, int param)> onDispatch;

    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void Update() override;
    NOOLITH_DATA_API bool Dispatch(int cmd, int param) override;
    /** The base behaviour, for a script override that calls CUIScriptWnd.OnKeyboard(self, ...). */
    bool OnKeyboardBase(int dik, int keyboardAction) { return DialogWnd::OnKeyboardAction(dik, keyboardAction); }
    void UpdateBase() { DialogWnd::Update(); }
    bool DispatchBase(int cmd, int param) { return DialogWnd::Dispatch(cmd, param); }

private:
    struct Entry
    {
        std::string controlName;
        int msg;
        Callback function;
    };
    std::vector<Entry> callbacks;
    Window* lastSender = nullptr;
};
} // namespace noolith::ui
