#pragma once

// The Controls tab's list of actions and their keys (OpenXRay xrGame/ui/UIKeyBinding,
// UIEditKeyBind): every action of ui_keybinding.xml in its group, with its primary and secondary
// key; clicking a key and pressing another rebinds it (a key taken from another action's slot
// where the two would clash). Apply writes the bindings with "bind" / "bind_sec" console lines.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiControls.h"
#include "NoolithData/Ui/UiInput.h"

#include <string>
#include <vector>

namespace noolith::ui
{
/** CUIEditKeyBind: one key of one action, showing its name; click, then press a key to change it. */
class EditKeyBind : public Static
{
public:
    NOOLITH_DATA_API explicit EditKeyBind(bool primary);
    NOOLITH_DATA_API void InitKeyBind(const Vec2& pos, const Vec2& size);
    NOOLITH_DATA_API void AssignProps(const std::string& action, const std::string& group);
    /** The bindings the control reads and edits (the engine's). */
    KeyBindings* bindings = nullptr;

    NOOLITH_DATA_API bool OnMouseDown(int mouseButton) override;
    NOOLITH_DATA_API bool OnKeyboardAction(int dik, int keyboardAction) override;
    NOOLITH_DATA_API void OnFocusLost() override;
    NOOLITH_DATA_API void Update() override;

    NOOLITH_DATA_API void SetCurrentOptValue() override;
    NOOLITH_DATA_API void SaveBackUpOptValue() override;
    NOOLITH_DATA_API void SaveOptValue() override;
    NOOLITH_DATA_API void UndoOptValue() override;
    NOOLITH_DATA_API bool IsChangedOptValue() const override;
    NOOLITH_DATA_API void OnOptionsMessage(const std::string& message) override;

    const std::string& Action() const { return action; }
    int Key() const { return key; }
    bool IsEditMode() const { return editMode; }

private:
    void SetEditMode(bool edit);
    void SetValue();
    void Take(int dik);

    std::string action; // the bind name ("forward")
    bool primary = true;
    bool editMode = false;
    int key = 0;
    int backupKey = 0;
    Color normalColor = kWhite;
};

/** CUIKeyBinding: the headers, the frame and the scrolling list of groups and actions. */
class KeyBinding : public Window
{
public:
    NOOLITH_DATA_API KeyBinding();
    NOOLITH_DATA_API ~KeyBinding() override;

    /** From the dialog's XML (ui_mm_opt.xml's key_binding node) and ui_keybinding.xml. */
    NOOLITH_DATA_API void InitFromXml(const XmlReader& xml, const std::string& path, KeyBindings* bindings);
    /** Every control's text from the bindings again (after a reset to defaults). */
    NOOLITH_DATA_API void OnKeyMapChanged();
    const std::vector<EditKeyBind*>& Edits() const { return edits; }

private:
    void FillUpList(const XmlReader& xml, const std::string& path, KeyBindings* bindings);

    ScrollView* scroll = nullptr;
    FrameWindow* frame = nullptr;
    FrameLine* headers[3] = {nullptr, nullptr, nullptr};
    std::vector<EditKeyBind*> edits;
};
} // namespace noolith::ui
