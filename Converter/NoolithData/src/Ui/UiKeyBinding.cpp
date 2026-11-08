#include "NoolithData/Ui/UiKeyBinding.h"

#include "NoolithData/Ui/UiXmlInit.h"

namespace noolith::ui
{
// --- EditKeyBind -------------------------------------------------------------------------------

EditKeyBind::EditKeyBind(bool isPrimary) : Static("CUIEditKeyBind"), primary(isPrimary)
{
    SetTextComplexMode(false);
}

void EditKeyBind::InitKeyBind(const Vec2& pos, const Vec2& size)
{
    SetWndPos(pos);
    SetWndSize(size);
    // The line's texture: Call of Pripyat's, then Shadow of Chernobyl's, then Clear Sky's.
    if (HasUI())
    {
        for (const char* name : {"ui_listline2", "ui_options_string", "ui_options_string_back"})
        {
            if (UI().textures.Find(name))
            {
                InitTexture(name);
                break;
            }
        }
        if (const Font* font = UI().fonts.Get("letterica16"))
            SetFont(font);
    }
    SetStretchTexture(true);
    SetVTextAlignment(VTextAlign::Center);
    normalColor = GetTextColor();
    SetEditMode(false);
}

void EditKeyBind::AssignProps(const std::string& inAction, const std::string& group)
{
    action = inAction;
    AssignOptionProps(inAction, group);
}

void EditKeyBind::SetEditMode(bool edit)
{
    editMode = edit;
    if (edit)
    {
        TextureOn();
        if (Window* p = GetParent())
            p->SetKeyboardCapture(this, true);
    }
    else
    {
        TextureOff();
        if (Window* p = GetParent())
            p->SetKeyboardCapture(this, false);
    }
}

void EditKeyBind::SetValue()
{
    SetText(key != 0 ? KeyDisplayName(key) : std::string("---"));
}

void EditKeyBind::Take(int dik)
{
    key = dik;
    SetValue();
    OnFocusLost();
    // Tell the other controls of the group: whichever shows this key for a clashing action drops it.
    if (HasUI() && !optionGroup.empty())
        UI().options.SendMessage2Group(optionGroup, action + "=" + KeyNameFromCode(dik));
}

bool EditKeyBind::OnMouseDown(int mouseButton)
{
    if (editMode)
    {
        Take(0x100 + mouseButton); // MOUSE1..3
        return true;
    }
    if (mouseButton == MOUSE_1)
        SetEditMode(CursorOverWindow());
    return Static::OnMouseDown(mouseButton);
}

bool EditKeyBind::OnKeyboardAction(int dik, int keyboardAction)
{
    if (dik >= 0x100 && dik <= 0x102)
        return false;
    if (Static::OnKeyboardAction(dik, keyboardAction))
        return true;
    if (editMode && keyboardAction == WINDOW_KEY_PRESSED)
    {
        Take(dik);
        return true;
    }
    return false;
}

void EditKeyBind::OnFocusLost()
{
    Static::OnFocusLost();
    SetEditMode(false);
    SetTextColor(normalColor);
}

void EditKeyBind::Update()
{
    Static::Update();
    if (editMode && HasUI())
    {
        // Blinking text while a key is awaited (X-Ray's ui_map_area_anim on the text's alpha).
        const unsigned phase = (UI().timeMs / 250u) % 2u;
        SetTextColor((normalColor & 0x00FFFFFF) | (phase ? 0xFF000000u : 0x60000000u));
    }
}

void EditKeyBind::SetCurrentOptValue()
{
    key = bindings ? bindings->Key(action, primary ? 0 : 1) : 0;
    SetValue();
}

void EditKeyBind::SaveBackUpOptValue() { backupKey = key; }

void EditKeyBind::SaveOptValue()
{
    // "bind <action> <key>" / "bind_sec ...", as CUIEditKeyBind::BindAction2Key runs them.
    if (!bindings)
        return;
    if (key != 0)
        bindings->Bind(action, key, primary ? 0 : 1);
    else
        bindings->Unbind(action, primary ? 0 : 1);
}

void EditKeyBind::UndoOptValue()
{
    key = backupKey;
    SetValue();
}

bool EditKeyBind::IsChangedOptValue() const { return key != backupKey; }

void EditKeyBind::OnOptionsMessage(const std::string& message)
{
    // "<action>=<key>": another control took this key.
    const auto eq = message.find('=');
    if (eq == std::string::npos || key == 0)
        return;
    const std::string other = message.substr(0, eq);
    if (other == action || KeyNameFromCode(key) != message.substr(eq + 1))
        return;
    // X-Ray keeps a key shared between actions of different groups (e.g. a weapon slot and a
    // menu action); Noolith's actions are all one group, so the key moves.
    key = 0;
    SetValue();
}

// --- KeyBinding --------------------------------------------------------------------------------

KeyBinding::KeyBinding() : Window("CUIKeyBinding")
{
    const char* names[3] = {"Game actions header", "Primary bindings header", "Secondary bindings header"};
    for (int i = 0; i < 3; ++i)
    {
        headers[i] = new FrameLine(names[i]);
        headers[i]->SetAutoDelete(true);
        AttachChild(headers[i]);
    }
    frame = new FrameWindow("Frame");
    frame->SetAutoDelete(true);
    AttachChild(frame);
}

KeyBinding::~KeyBinding() = default;

void KeyBinding::InitFromXml(const XmlReader& xml, const std::string& path, KeyBindings* bindings)
{
    XmlInit::InitWindow(xml, path, 0, this);
    scroll = new ScrollView();
    scroll->SetAutoDelete(true);
    AttachChild(scroll);
    XmlInit::InitScrollView(xml, path + ":scroll_view", 0, scroll);
    XmlInit::InitFrameWindow(xml, path + ":frame", 0, frame);
    XmlInit::InitFrameLine(xml, path + ":header_1", 0, headers[0]);
    XmlInit::InitFrameLine(xml, path + ":header_2", 0, headers[1]);
    XmlInit::InitFrameLine(xml, path + ":header_3", 0, headers[2]);
    FillUpList(xml, path, bindings);
}

void KeyBinding::FillUpList(const XmlReader& xmlUi, const std::string& pathUi, KeyBindings* bindings)
{
    XmlReader xml;
    if (!HasUI() || !UI().LoadXml(xml, "ui_keybinding.xml"))
    {
        if (HasUI())
            UI().Warn("ui_keybinding.xml not found");
        return;
    }
    const XmlNode* root = xml.Root();
    const int groups = root ? root->ChildCount("group") : 0;
    for (int g = 0; g < groups; ++g)
    {
        const XmlNode* group = root->Child("group", g);
        const std::string groupName = xml.ReadAttrib(group, "name");
        Static* title = new Static(groupName.c_str());
        XmlInit::InitStatic(xmlUi, pathUi + ":scroll_view:item_group", 0, title);
        title->SetTextST(groupName);
        scroll->AddWindow(title, true);

        const int commands = group->ChildCount("command");
        for (int c = 0; c < commands; ++c)
        {
            const XmlNode* command = group->Child("command", c);
            const std::string id = xml.ReadAttrib(command, "id");
            const std::string exe = xml.ReadAttrib(command, "exe");
            Static* item = new Static(id.c_str());
            XmlInit::InitStatic(xmlUi, pathUi + ":scroll_view:item_key", 0, item);
            item->SetTextST(id);
            scroll->AddWindow(item, true);

            for (int slot = 0; slot < 2; ++slot)
            {
                const FrameLine* header = headers[slot + 1];
                EditKeyBind* edit = new EditKeyBind(slot == 0);
                edit->SetAutoDelete(true);
                edit->bindings = bindings;
                edit->InitKeyBind(Vec2(header->GetWndPos().x, 0.0f), Vec2(header->GetWidth() - 3.0f, item->GetWndSize().y));
                edit->AssignProps(exe, "key_binding");
                item->AttachChild(edit);
                edits.push_back(edit);
            }
        }
    }
}

void KeyBinding::OnKeyMapChanged()
{
    for (EditKeyBind* edit : edits)
        edit->SetCurrentOptValue();
}
} // namespace noolith::ui
