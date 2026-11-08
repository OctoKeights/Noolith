#include "NoolithData/Ui/UiDialog.h"

#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiXmlInit.h"

#include <algorithm>

namespace noolith::ui
{
namespace
{
DialogHolder* gCurrentHolder = nullptr;
constexpr int DIK_RETURN = 0x1C, DIK_NUMPADENTER = 0x9C, DIK_ESCAPE = 0x01;
} // namespace

DialogHolder* CurrentDialogHolder() { return gCurrentHolder; }
void SetCurrentDialogHolder(DialogHolder* holder) { gCurrentHolder = holder; }

// --- DialogWnd ---------------------------------------------------------------------------------

DialogWnd::DialogWnd(const char* name) : Window(name) { showMe = false; }

DialogWnd::~DialogWnd()
{
    if (holder)
        holder->StopDialog(this);
}

void DialogWnd::Show(bool show)
{
    Window::Show(show);
    if (show)
        ResetAll();
}

bool DialogWnd::OnKeyboardAction(int dik, int keyboardAction)
{
    if (!IsEnabled())
        return false;
    return Window::OnKeyboardAction(dik, keyboardAction);
}

void DialogWnd::ShowDialog(bool hideIndicators)
{
    if (IsShown())
        return;
    DialogHolder* h = holder ? holder : CurrentDialogHolder();
    if (h)
        h->StartDialog(this, hideIndicators);
    else
        Show(true);
}

void DialogWnd::HideDialog()
{
    if (!IsShown())
        return;
    if (holder)
        holder->StopDialog(this);
    else
        Show(false);
}

// --- DialogHolder ------------------------------------------------------------------------------

DialogHolder::DialogHolder()
{
    if (!gCurrentHolder)
        gCurrentHolder = this;
}

DialogHolder::~DialogHolder()
{
    for (RenderItem& item : toRender)
        if (item.wnd)
            item.wnd->SetHolder(nullptr);
    if (gCurrentHolder == this)
        gCurrentHolder = nullptr;
}

void DialogHolder::StartDialog(DialogWnd* dialog, bool hideIndicators)
{
    (void)hideIndicators;
    if (!dialog || dialog->IsShown())
        return;
    if (dialog->NeedCenterCursor() && HasUI())
        UI().cursor.set(kBaseWidth / 2.0f, kBaseHeight / 2.0f);
    // AddDialogToRender + SetMainInputReceiver
    bool found = false;
    for (RenderItem& item : toRender)
        if (item.wnd == dialog)
        {
            item.enabled = true;
            found = true;
        }
    if (!found)
        toRender.push_back({dialog, true});
    dialog->Show(true);
    receivers.push_back(dialog);
    dialog->SetHolder(this);
    if (dialog->NeedCursor() && HasUI())
        UI().cursorVisible = true;
}

void DialogHolder::StopDialog(DialogWnd* dialog)
{
    if (!dialog)
        return;
    auto it = std::find(receivers.begin(), receivers.end(), dialog);
    if (it != receivers.end())
        receivers.erase(it);
    for (auto r = toRender.begin(); r != toRender.end();)
    {
        if (r->wnd == dialog)
            r = toRender.erase(r);
        else
            ++r;
    }
    dialog->Show(false);
    dialog->Enable(false);
    dialog->SetHolder(nullptr);
    if (HasUI())
        UI().cursorVisible = NeedCursor();
}

DialogWnd* DialogHolder::TopInputReceiver() const { return receivers.empty() ? nullptr : receivers.back(); }

bool DialogHolder::IsDialogOpen(const DialogWnd* dialog) const
{
    return std::find(receivers.begin(), receivers.end(), dialog) != receivers.end();
}

bool DialogHolder::NeedCursor() const
{
    const DialogWnd* top = TopInputReceiver();
    return top && top->NeedCursor();
}

void DialogHolder::OnFrame()
{
    if (DialogWnd* top = TopInputReceiver())
        top->Update();
    // Every shown dialog is updated (the top one twice, as CDialogHolder::OnFrame does).
    const std::vector<RenderItem> items = toRender;
    for (const RenderItem& item : items)
        if (item.enabled && item.wnd && item.wnd->IsShown())
            item.wnd->Update();
}

void DialogHolder::DoRenderDialogs()
{
    for (const RenderItem& item : toRender)
        if (item.enabled && item.wnd && item.wnd->IsShown())
            item.wnd->Draw();
}

bool DialogHolder::OnMouseMove(float x, float y)
{
    if (HasUI())
        UI().cursor.set(x, y);
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    return top->OnMouseAction(x, y, WINDOW_MOUSE_MOVE) || top->StopAnyMove();
}

bool DialogHolder::OnMouseButton(int mouseButton, bool down)
{
    if (HasUI() && mouseButton >= 0 && mouseButton < 3)
        UI().mouseDown[mouseButton] = down;
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    const Vec2 cp = HasUI() ? UI().cursor : Vec2();
    int action;
    if (down)
        action = mouseButton == MOUSE_1 ? WINDOW_LBUTTON_DOWN : mouseButton == MOUSE_2 ? WINDOW_RBUTTON_DOWN : WINDOW_CBUTTON_DOWN;
    else
        action = mouseButton == MOUSE_1 ? WINDOW_LBUTTON_UP : mouseButton == MOUSE_2 ? WINDOW_RBUTTON_UP : WINDOW_CBUTTON_UP;
    if (top->OnMouseAction(cp.x, cp.y, action))
        return true;
    // A mouse button is a key too (MOUSE1 = 0x100).
    const int dik = 0x100 + mouseButton;
    if (top->OnKeyboardAction(dik, down ? WINDOW_KEY_PRESSED : WINDOW_KEY_RELEASED))
        return true;
    return top->StopAnyMove();
}

bool DialogHolder::OnMouseWheel(float deltaY)
{
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    const Vec2 cp = HasUI() ? UI().cursor : Vec2();
    return top->OnMouseAction(cp.x, cp.y, deltaY > 0.0f ? WINDOW_MOUSE_WHEEL_UP : WINDOW_MOUSE_WHEEL_DOWN) || top->StopAnyMove();
}

bool DialogHolder::OnKey(int dik, bool down)
{
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    if (top->OnKeyboardAction(dik, down ? WINDOW_KEY_PRESSED : WINDOW_KEY_RELEASED))
        return true;
    return top->StopAnyMove();
}

bool DialogHolder::OnKeyHold(int dik)
{
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    return top->OnKeyboardAction(dik, WINDOW_KEY_HOLD) || top->StopAnyMove();
}

bool DialogHolder::OnTextInput(const std::string& utf8)
{
    DialogWnd* top = TopInputReceiver();
    if (!top || !top->IsEnabled())
        return false;
    return top->OnTextInput(utf8);
}

// --- MessageBox --------------------------------------------------------------------------------

MessageBox::MessageBox() : Static("CUIMessageBox") {}
MessageBox::~MessageBox() = default;

void MessageBox::Clear()
{
    DetachAll();
    picture = messageText = nullptr;
    buttonYesOk = buttonNo = buttonCancel = buttonCopy = nullptr;
    editHost = editPassword = editUserPassword = editLogin = nullptr;
}

bool MessageBox::InitMessageBox(const std::string& templateName)
{
    Clear();
    if (!HasUI())
        return false;
    XmlReader xml;
    if (!UI().LoadXml(xml, "message_box.xml"))
    {
        UI().Warn("message_box.xml not found");
        return false;
    }
    if (!xml.NodeExist(templateName))
    {
        UI().Warn("message_box.xml has no template " + templateName);
        return false;
    }
    if (xml.NodeExist(templateName + ":picture"))
    {
        picture = new Static("picture");
        picture->SetAutoDelete(true);
        AttachChild(picture);
        XmlInit::InitStatic(xml, templateName + ":picture", 0, picture);
    }
    if (xml.NodeExist(templateName + ":message_text"))
    {
        messageText = new Static("message_text");
        messageText->SetAutoDelete(true);
        AttachChild(messageText);
        XmlInit::InitStatic(xml, templateName + ":message_text", 0, messageText);
    }
    XmlInit::InitStatic(xml, templateName, 0, this);
    const std::string type = xml.ReadAttrib(templateName, 0, "type");
    if (type == "ok")
        style = MESSAGEBOX_OK;
    else if (type == "info")
        style = MESSAGEBOX_INFO;
    else if (type == "yes_no")
        style = MESSAGEBOX_YES_NO;
    else if (type == "yes_no_cancel")
        style = MESSAGEBOX_YES_NO_CANCEL;
    else if (type == "yes_no_copy")
        style = MESSAGEBOX_YES_NO_COPY;
    else if (type == "direct_ip")
        style = MESSAGEBOX_DIRECT_IP;
    else if (type == "ra_login")
        style = MESSAGEBOX_RA_LOGIN;
    else if (type == "password")
        style = MESSAGEBOX_PASSWORD;
    else if (type == "quit_windows")
        style = MESSAGEBOX_QUIT_WINDOWS;
    else if (type == "quit_game")
        style = MESSAGEBOX_QUIT_GAME;
    else
        UI().Warn("message_box.xml template " + templateName + " has an unknown type " + type);

    auto makeButton = [&](const char* node) -> Button3t* {
        if (!xml.NodeExist(templateName + ":" + node))
            return nullptr;
        Button3t* b = new Button3t(node);
        b->SetAutoDelete(true);
        AttachChild(b);
        XmlInit::Init3tButton(xml, templateName + ":" + node, 0, b);
        b->SetWindowName(node);
        return b;
    };
    auto makeEdit = [&](const char* node, const char* caption) -> EditBox* {
        if (xml.NodeExist(templateName + ":" + caption))
        {
            Static* cap = new Static(caption);
            cap->SetAutoDelete(true);
            AttachChild(cap);
            XmlInit::InitStatic(xml, templateName + ":" + caption, 0, cap);
        }
        if (!xml.NodeExist(templateName + ":" + node))
            return nullptr;
        EditBox* e = new EditBox(node);
        e->SetAutoDelete(true);
        AttachChild(e);
        XmlInit::InitEditBox(xml, templateName + ":" + node, 0, e);
        return e;
    };
    switch (style)
    {
    case MESSAGEBOX_OK:
    case MESSAGEBOX_INFO:
        buttonYesOk = makeButton("button_ok");
        break;
    case MESSAGEBOX_YES_NO:
    case MESSAGEBOX_QUIT_WINDOWS:
    case MESSAGEBOX_QUIT_GAME:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        break;
    case MESSAGEBOX_YES_NO_CANCEL:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        buttonCancel = makeButton("button_cancel");
        break;
    case MESSAGEBOX_YES_NO_COPY:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        buttonCopy = makeButton("button_copy");
        break;
    case MESSAGEBOX_DIRECT_IP:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        editHost = makeEdit("edit_host", "cap_host");
        editPassword = makeEdit("edit_password", "cap_password");
        break;
    case MESSAGEBOX_RA_LOGIN:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        editUserPassword = makeEdit("edit_user_password", "cap_user_password");
        editLogin = makeEdit("edit_login", "cap_login");
        break;
    case MESSAGEBOX_PASSWORD:
        buttonYesOk = makeButton("button_yes");
        buttonNo = makeButton("button_no");
        editPassword = makeEdit("edit_password", "cap_password");
        break;
    }
    // Keys: Enter for yes/ok, Escape for no/cancel (or ok alone).
    if (buttonYesOk)
    {
        buttonYesOk->AddAccelerator(DIK_RETURN);
        buttonYesOk->AddAccelerator(DIK_NUMPADENTER);
        if (!buttonNo && !buttonCancel)
            buttonYesOk->AddAccelerator(DIK_ESCAPE);
    }
    if (buttonCancel)
        buttonCancel->AddAccelerator(DIK_ESCAPE);
    else if (buttonNo)
        buttonNo->AddAccelerator(DIK_ESCAPE);
    return true;
}

void MessageBox::SetText(const std::string& utf8)
{
    if (messageText)
        messageText->SetTextST(utf8);
}

std::string MessageBox::GetText() const { return messageText ? messageText->GetText() : std::string(); }

std::string MessageBox::GetHost() const
{
    if (!editHost)
        return {};
    // "ip:port" becomes "ip/port=port", as CUIMessageBox::GetHost does.
    std::string host = editHost->GetText();
    const auto colon = host.find(':');
    if (colon != std::string::npos)
        host = host.substr(0, colon) + "/port=" + host.substr(colon + 1);
    return host;
}

std::string MessageBox::GetPassword() const
{
    if (editUserPassword)
        return editUserPassword->GetText();
    return editPassword ? editPassword->GetText() : std::string();
}

void MessageBox::SetHost(const std::string& host)
{
    if (editHost)
        editHost->SetText(host);
}

void MessageBox::SetPassword(const std::string& password)
{
    if (editPassword)
        editPassword->SetText(password);
    if (editUserPassword)
        editUserPassword->SetText(password);
}

void MessageBox::OnYesOk()
{
    Window* target = GetMessageTarget();
    if (!target)
        return;
    int msg = MESSAGE_BOX_OK_CLICKED;
    switch (style)
    {
    case MESSAGEBOX_OK:
    case MESSAGEBOX_INFO: msg = MESSAGE_BOX_OK_CLICKED; break;
    case MESSAGEBOX_QUIT_WINDOWS: msg = MESSAGE_BOX_QUIT_WIN_CLICKED; break;
    case MESSAGEBOX_QUIT_GAME: msg = MESSAGE_BOX_QUIT_GAME_CLICKED; break;
    default: msg = MESSAGE_BOX_YES_CLICKED; break;
    }
    target->SendMessage(buttonYesOk, msg);
    target->SendMessage(this, msg);
}

void MessageBox::SendMessage(Window* sender, int msg, void* data)
{
    if (msg == BUTTON_CLICKED)
    {
        Window* target = GetMessageTarget();
        if (sender == buttonYesOk)
        {
            OnYesOk();
            return;
        }
        if (sender == buttonNo && target)
        {
            target->SendMessage(sender, MESSAGE_BOX_NO_CLICKED);
            target->SendMessage(this, MESSAGE_BOX_NO_CLICKED);
            return;
        }
        if (sender == buttonCancel && target)
        {
            target->SendMessage(sender, MESSAGE_BOX_CANCEL_CLICKED);
            target->SendMessage(this, MESSAGE_BOX_CANCEL_CLICKED);
            return;
        }
        if (sender == buttonCopy && target)
        {
            target->SendMessage(sender, MESSAGE_BOX_COPY_CLICKED);
            target->SendMessage(this, MESSAGE_BOX_COPY_CLICKED);
            return;
        }
    }
    Static::SendMessage(sender, msg, data);
}

bool MessageBox::OnKeyboardAction(int dik, int keyboardAction)
{
    return Static::OnKeyboardAction(dik, keyboardAction);
}

// --- MessageBoxEx ------------------------------------------------------------------------------

MessageBoxEx::MessageBoxEx() : DialogWnd("CUIMessageBoxEx")
{
    box = new MessageBox();
    box->SetAutoDelete(true);
    AttachChild(box);
    box->SetWindowName("msg_box");
    box->SetMessageTarget(this);
}

MessageBoxEx::~MessageBoxEx() = default;

void MessageBoxEx::InitMessageBox(const std::string& templateName)
{
    box->InitMessageBox(templateName);
    // The dialog takes the box's place and size; the box sits at its origin.
    SetWndPos(box->GetWndPos());
    SetWndSize(box->GetWndSize());
    SetAlignment(box->GetAlignment());
    box->SetWndPos(Vec2(0.0f, 0.0f));
    box->SetAlignment(Alignment::None);
}

void MessageBoxEx::SetText(const std::string& utf8) { box->SetText(utf8); }
std::string MessageBoxEx::GetText() const { return box->GetText(); }
std::string MessageBoxEx::GetHost() const { return box->GetHost(); }
std::string MessageBoxEx::GetPassword() const { return box->GetPassword(); }

void MessageBoxEx::SendMessage(Window* sender, int msg, void* data)
{
    if (sender == box)
    {
        switch (msg)
        {
        case MESSAGE_BOX_OK_CLICKED:
        case MESSAGE_BOX_YES_CLICKED:
        case MESSAGE_BOX_QUIT_WIN_CLICKED:
        case MESSAGE_BOX_QUIT_GAME_CLICKED:
            if (onOk)
                onOk();
            HideDialog();
            if (Window* target = GetMessageTarget())
                target->SendMessage(this, msg);
            return;
        case MESSAGE_BOX_NO_CLICKED:
        case MESSAGE_BOX_CANCEL_CLICKED:
        case MESSAGE_BOX_COPY_CLICKED:
            if (msg == MESSAGE_BOX_NO_CLICKED && onNo)
                onNo();
            HideDialog();
            if (Window* target = GetMessageTarget())
                target->SendMessage(this, msg);
            return;
        default: break;
        }
    }
    DialogWnd::SendMessage(sender, msg, data);
}

// --- ScriptWnd ---------------------------------------------------------------------------------

ScriptWnd::ScriptWnd() : DialogWnd("CUIScriptWnd") {}
ScriptWnd::~ScriptWnd() = default;

void ScriptWnd::Register(Window* control)
{
    if (control)
        control->SetMessageTarget(this);
}

void ScriptWnd::Register(Window* control, const std::string& name)
{
    if (!control)
        return;
    control->SetWindowName(name);
    control->SetMessageTarget(this);
}

void ScriptWnd::AddCallback(const std::string& controlName, int msg, Callback f)
{
    callbacks.push_back({controlName, msg, std::move(f)});
}

void ScriptWnd::SendMessage(Window* sender, int msg, void* data)
{
    // CUIDialogWndEx::SendMessage: the first callback for (sender's name, msg) takes it.
    if (sender)
    {
        for (const Entry& e : callbacks)
        {
            if (e.msg == msg && e.controlName == sender->WindowName())
            {
                lastSender = sender;
                if (e.function)
                    e.function();
                return;
            }
        }
    }
    DialogWnd::SendMessage(sender, msg, data);
}

bool ScriptWnd::Load(const std::string& xmlFile)
{
    (void)xmlFile;
    return true;
}

bool ScriptWnd::OnKeyboardAction(int dik, int keyboardAction)
{
    if (onKeyboard)
        return onKeyboard(dik, keyboardAction);
    return DialogWnd::OnKeyboardAction(dik, keyboardAction);
}

void ScriptWnd::Update()
{
    if (onUpdate)
        onUpdate();
    else
        DialogWnd::Update();
}

bool ScriptWnd::Dispatch(int cmd, int param)
{
    if (onDispatch)
        return onDispatch(cmd, param);
    return DialogWnd::Dispatch(cmd, param);
}
} // namespace noolith::ui
