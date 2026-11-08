#include "NoolithData/Ui/UiInput.h"

#include "NoolithData/Ini.h"

#include <algorithm>
#include <cctype>

namespace noolith::ui
{
namespace
{
struct Key
{
    const char* name; // without the "DIK_" / "k" prefix
    int code;
};

// DirectInput key codes (dinput.h), as the games' DIK_keys table and key names use them.
const Key kKeys[] = {
    {"ESCAPE", 0x01}, {"1", 0x02}, {"2", 0x03}, {"3", 0x04}, {"4", 0x05}, {"5", 0x06}, {"6", 0x07}, {"7", 0x08}, {"8", 0x09}, {"9", 0x0A},
    {"0", 0x0B}, {"MINUS", 0x0C}, {"EQUALS", 0x0D}, {"BACK", 0x0E}, {"TAB", 0x0F}, {"Q", 0x10}, {"W", 0x11}, {"E", 0x12}, {"R", 0x13},
    {"T", 0x14}, {"Y", 0x15}, {"U", 0x16}, {"I", 0x17}, {"O", 0x18}, {"P", 0x19}, {"LBRACKET", 0x1A}, {"RBRACKET", 0x1B}, {"RETURN", 0x1C},
    {"LCONTROL", 0x1D}, {"A", 0x1E}, {"S", 0x1F}, {"D", 0x20}, {"F", 0x21}, {"G", 0x22}, {"H", 0x23}, {"J", 0x24}, {"K", 0x25}, {"L", 0x26},
    {"SEMICOLON", 0x27}, {"APOSTROPHE", 0x28}, {"GRAVE", 0x29}, {"LSHIFT", 0x2A}, {"BACKSLASH", 0x2B}, {"Z", 0x2C}, {"X", 0x2D}, {"C", 0x2E},
    {"V", 0x2F}, {"B", 0x30}, {"N", 0x31}, {"M", 0x32}, {"COMMA", 0x33}, {"PERIOD", 0x34}, {"SLASH", 0x35}, {"RSHIFT", 0x36}, {"MULTIPLY", 0x37},
    {"LMENU", 0x38}, {"SPACE", 0x39}, {"CAPITAL", 0x3A}, {"F1", 0x3B}, {"F2", 0x3C}, {"F3", 0x3D}, {"F4", 0x3E}, {"F5", 0x3F}, {"F6", 0x40},
    {"F7", 0x41}, {"F8", 0x42}, {"F9", 0x43}, {"F10", 0x44}, {"NUMLOCK", 0x45}, {"SCROLL", 0x46}, {"NUMPAD7", 0x47}, {"NUMPAD8", 0x48},
    {"NUMPAD9", 0x49}, {"SUBTRACT", 0x4A}, {"NUMPAD4", 0x4B}, {"NUMPAD5", 0x4C}, {"NUMPAD6", 0x4D}, {"ADD", 0x4E}, {"NUMPAD1", 0x4F},
    {"NUMPAD2", 0x50}, {"NUMPAD3", 0x51}, {"NUMPAD0", 0x52}, {"DECIMAL", 0x53}, {"F11", 0x57}, {"F12", 0x58}, {"F13", 0x64}, {"F14", 0x65},
    {"F15", 0x66}, {"KANA", 0x70}, {"CONVERT", 0x79}, {"NOCONVERT", 0x7B}, {"YEN", 0x7D}, {"NUMPADEQUALS", 0x8D}, {"CIRCUMFLEX", 0x90},
    {"AT", 0x91}, {"COLON", 0x92}, {"UNDERLINE", 0x93}, {"KANJI", 0x94}, {"STOP", 0x95}, {"AX", 0x96}, {"UNLABELED", 0x97},
    {"NUMPADENTER", 0x9C}, {"RCONTROL", 0x9D}, {"NUMPADCOMMA", 0xB3}, {"DIVIDE", 0xB5}, {"SYSRQ", 0xB7}, {"RMENU", 0xB8}, {"PAUSE", 0xC5},
    {"HOME", 0xC7}, {"UP", 0xC8}, {"PRIOR", 0xC9}, {"LEFT", 0xCB}, {"RIGHT", 0xCD}, {"END", 0xCF}, {"DOWN", 0xD0}, {"NEXT", 0xD1},
    {"INSERT", 0xD2}, {"DELETE", 0xD3}, {"LWIN", 0xDB}, {"RWIN", 0xDC}, {"APPS", 0xDD},
    // Mouse buttons as X-Ray's bindings name them.
    {"MOUSE1", 0x100}, {"MOUSE2", 0x101}, {"MOUSE3", 0x102}, {"MOUSE4", 0x103}, {"MOUSE5", 0x104},
};

// The actions in X-Ray's table order (xr_level_controller.cpp): the bind name of
// default_controls.ltx and the EGameActions name the scripts use.
struct Action
{
    const char* bind;
    const char* name;
};
const Action kActions[] = {
    {"look_around", "kLOOK_AROUND"},
    {"left", "kLEFT"},
    {"right", "kRIGHT"},
    {"up", "kUP"},
    {"down", "kDOWN"},
    {"move_around", "kMOVE_AROUND"},
    {"forward", "kFWD"},
    {"back", "kBACK"},
    {"lstrafe", "kL_STRAFE"},
    {"rstrafe", "kR_STRAFE"},
    {"llookout", "kL_LOOKOUT"},
    {"rlookout", "kR_LOOKOUT"},
    {"jump", "kJUMP"},
    {"crouch", "kCROUCH"},
    {"crouch_toggle", "kCROUCH_TOGGLE"},
    {"accel", "kACCEL"},
    {"sprint_toggle", "kSPRINT_TOGGLE"},
    {"turn_engine", "kENGINE"},
    {"cam_1", "kCAM_1"},
    {"cam_2", "kCAM_2"},
    {"cam_3", "kCAM_3"},
    {"cam_4", "kCAM_4"},
    {"cam_zoom_in", "kCAM_ZOOM_IN"},
    {"cam_zoom_out", "kCAM_ZOOM_OUT"},
    {"cam_autoaim", "kCAM_AUTOAIM"},
    {"torch", "kTORCH"},
    {"night_vision", "kNIGHT_VISION"},
    {"show_detector", "kDETECTOR"},
    {"wpn_1", "kWPN_1"},
    {"wpn_2", "kWPN_2"},
    {"wpn_3", "kWPN_3"},
    {"wpn_4", "kWPN_4"},
    {"wpn_5", "kWPN_5"},
    {"wpn_6", "kWPN_6"},
    {"artefact", "kARTEFACT"},
    {"wpn_next", "kWPN_NEXT"},
    {"wpn_fire", "kWPN_FIRE"},
    {"wpn_zoom", "kWPN_ZOOM"},
    {"wpn_zoom_inc", "kWPN_ZOOM_INC"},
    {"wpn_zoom_dec", "kWPN_ZOOM_DEC"},
    {"wpn_reload", "kWPN_RELOAD"},
    {"wpn_func", "kWPN_FUNC"},
    {"wpn_firemode_prev", "kWPN_FIREMODE_PREV"},
    {"wpn_firemode_next", "kWPN_FIREMODE_NEXT"},
    {"pause", "kPAUSE"},
    {"drop", "kDROP"},
    {"use", "kUSE"},
    {"scores", "kSCORES"},
    {"chat", "kCHAT"},
    {"chat_team", "kCHAT_TEAM"},
    {"screenshot", "kSCREENSHOT"},
    {"enter", "kENTER"},
    {"quit", "kQUIT"},
    {"console", "kCONSOLE"},
    {"inventory", "kINVENTORY"},
    {"buy_menu", "kBUY"},
    {"skin_menu", "kSKIN"},
    {"team_menu", "kTEAM"},
    {"active_jobs", "kACTIVE_JOBS"},
    {"map", "kMAP"},
    {"contacts", "kCONTACTS"},
    {"ext_1", "kEXT_1"},
    {"vote_begin", "kVOTE_BEGIN"},
    {"show_admin_menu", "kSHOW_ADMIN_MENU"},
    {"vote", "kVOTE"},
    {"vote_yes", "kVOTEYES"},
    {"vote_no", "kVOTENO"},
    {"next_slot", "kNEXT_SLOT"},
    {"prev_slot", "kPREV_SLOT"},
    {"speech_menu_0", "kSPEECH_MENU_0"},
    {"speech_menu_1", "kSPEECH_MENU_1"},
    {"speech_menu_2", "kSPEECH_MENU_2"},
    {"speech_menu_3", "kSPEECH_MENU_3"},
    {"speech_menu_4", "kSPEECH_MENU_4"},
    {"speech_menu_5", "kSPEECH_MENU_5"},
    {"speech_menu_6", "kSPEECH_MENU_6"},
    {"speech_menu_7", "kSPEECH_MENU_7"},
    {"speech_menu_8", "kSPEECH_MENU_8"},
    {"speech_menu_9", "kSPEECH_MENU_9"},
    {"use_bandage", "kUSE_BANDAGE"},
    {"use_medkit", "kUSE_MEDKIT"},
    {"quick_use_1", "kQUICK_USE_1"},
    {"quick_use_2", "kQUICK_USE_2"},
    {"quick_use_3", "kQUICK_USE_3"},
    {"quick_use_4", "kQUICK_USE_4"},
    {"quick_save", "kQUICK_SAVE"},
    {"quick_load", "kQUICK_LOAD"},
    {"alife_command", "kALIFE_CMD"},
    {"custom1", "kCUSTOM1"},
    {"custom2", "kCUSTOM2"},
    {"custom3", "kCUSTOM3"},
    {"custom4", "kCUSTOM4"},
    {"custom5", "kCUSTOM5"},
    {"custom6", "kCUSTOM6"},
    {"custom7", "kCUSTOM7"},
    {"custom8", "kCUSTOM8"},
    {"custom9", "kCUSTOM9"},
    {"custom10", "kCUSTOM10"},
    {"custom11", "kCUSTOM11"},
    {"custom12", "kCUSTOM12"},
    {"custom13", "kCUSTOM13"},
    {"custom14", "kCUSTOM14"},
    {"custom15", "kCUSTOM15"},
    {"pda_tab1", "kPDA_TAB1"},
    {"pda_tab2", "kPDA_TAB2"},
    {"pda_tab3", "kPDA_TAB3"},
    {"pda_tab4", "kPDA_TAB4"},
    {"pda_tab5", "kPDA_TAB5"},
    {"pda_tab6", "kPDA_TAB6"},
    {"kick", "kKICK"},
    {"editor", "kEDITOR"},
    {"ui_move", "kUI_MOVE"},
    {"ui_move_left", "kUI_MOVE_LEFT"},
    {"ui_move_right", "kUI_MOVE_RIGHT"},
    {"ui_move_up", "kUI_MOVE_UP"},
    {"ui_move_down", "kUI_MOVE_DOWN"},
    {"ui_accept", "kUI_ACCEPT"},
    {"ui_back", "kUI_BACK"},
    {"ui_action_1", "kUI_ACTION_1"},
    {"ui_action_2", "kUI_ACTION_2"},
};

std::string Upper(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::toupper(c)); });
    return s;
}

// "kQUIT" / "quit" to the bind name "quit".
std::string ActionBindName(const std::string& action)
{
    for (const Action& a : kActions)
        if (action == a.name || action == a.bind)
            return a.bind;
    std::string lower = action;
    if (lower.size() > 1 && lower[0] == 'k' && std::isupper(static_cast<unsigned char>(lower[1])))
        lower = lower.substr(1);
    std::transform(lower.begin(), lower.end(), lower.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return lower;
}

// "quit" to "kQUIT".
std::string ActionEnumName(const std::string& bind)
{
    for (const Action& a : kActions)
        if (bind == a.bind)
            return a.name;
    return "k" + Upper(bind);
}
} // namespace

int KeyCodeFromName(const std::string& name)
{
    std::string n = Upper(name);
    if (n.rfind("DIK_", 0) == 0)
        n = n.substr(4);
    else if (n.size() > 1 && n[0] == 'K')
        n = n.substr(1);
    for (const Key& k : kKeys)
        if (n == k.name)
            return k.code;
    return 0;
}

std::string KeyNameFromCode(int dik)
{
    for (const Key& k : kKeys)
        if (k.code == dik)
            return std::string("DIK_") + k.name;
    return {};
}

const std::vector<std::pair<std::string, int>>& AllKeys()
{
    static const std::vector<std::pair<std::string, int>> keys = [] {
        std::vector<std::pair<std::string, int>> v;
        for (const Key& k : kKeys)
            v.emplace_back(std::string("DIK_") + k.name, k.code);
        return v;
    }();
    return keys;
}

void KeyBindings::Load(const FileSystem& fs)
{
    bindings.clear();
    std::string text;
    if (!fs.read("configs/default_controls.ltx", text))
        return;
    std::size_t start = 0;
    while (start < text.size())
    {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos)
            end = text.size();
        std::string line = text.substr(start, end - start);
        start = end + 1;
        const auto comment = line.find(';');
        if (comment != std::string::npos)
            line.erase(comment);
        // "bind <action> <key>"
        std::vector<std::string> words;
        std::size_t p = 0;
        while (p < line.size())
        {
            while (p < line.size() && std::isspace(static_cast<unsigned char>(line[p])))
                ++p;
            const std::size_t w = p;
            while (p < line.size() && !std::isspace(static_cast<unsigned char>(line[p])))
                ++p;
            if (p > w)
                words.push_back(line.substr(w, p - w));
        }
        if (words.size() >= 3 && (words[0] == "bind" || words[0] == "bind_sec"))
            Bind(words[1], KeyCodeFromName(words[2]), words[0] == "bind" ? 0 : 1);
    }
}

void KeyBindings::Bind(const std::string& action, int dik, int slot)
{
    if (dik == 0 || slot < 0 || slot > 1)
        return;
    // A key serves one action (the conflict groups aren't ported: all actions conflict).
    for (auto& [name, keys] : bindings)
        for (int& k : keys)
            if (k == dik)
                k = 0;
    std::vector<int>& keys = bindings[ActionBindName(action)];
    keys.resize(2, 0);
    keys[slot] = dik;
}

void KeyBindings::Unbind(const std::string& action, int slot)
{
    auto it = bindings.find(ActionBindName(action));
    if (it == bindings.end())
        return;
    it->second.resize(2, 0);
    if (slot < 0)
        it->second[0] = it->second[1] = 0;
    else if (slot < 2)
        it->second[slot] = 0;
}

void KeyBindings::UnbindAll() { bindings.clear(); }

bool KeyBindings::Execute(const std::string& command)
{
    std::vector<std::string> words;
    std::size_t p = 0;
    while (p < command.size())
    {
        while (p < command.size() && std::isspace(static_cast<unsigned char>(command[p])))
            ++p;
        const std::size_t w = p;
        while (p < command.size() && !std::isspace(static_cast<unsigned char>(command[p])))
            ++p;
        if (p > w)
            words.push_back(command.substr(w, p - w));
    }
    if (words.empty())
        return false;
    if (words[0] == "unbindall")
    {
        UnbindAll();
        return true;
    }
    if (words[0] == "unbind" || words[0] == "unbind_sec")
    {
        if (words.size() >= 2)
            Unbind(words[1], words[0] == "unbind" ? 0 : 1);
        return true;
    }
    if (words[0] == "bind" || words[0] == "bind_sec")
    {
        if (words.size() >= 3)
            Bind(words[1], KeyCodeFromName(words[2]), words[0] == "bind" ? 0 : 1);
        return true;
    }
    return false;
}

std::string KeyBindings::SaveText() const
{
    std::string out;
    for (const auto& [name, keys] : bindings)
        for (std::size_t slot = 0; slot < keys.size() && slot < 2; ++slot)
            if (keys[slot] != 0)
            {
                std::string key = KeyNameFromCode(keys[slot]);
                if (key.rfind("DIK_", 0) == 0)
                    key = "k" + key.substr(4);
                out += std::string(slot == 0 ? "bind " : "bind_sec ") + name + " " + key + "\n";
            }
    return out;
}

int KeyBindings::Key(const std::string& action, int slot) const
{
    auto it = bindings.find(ActionBindName(action));
    if (it == bindings.end() || slot < 0 || slot >= static_cast<int>(it->second.size()))
        return 0;
    return it->second[slot];
}

std::vector<std::string> KeyBindings::ActionBindNames()
{
    std::vector<std::string> names;
    for (const Action& a : kActions)
        names.push_back(a.bind);
    return names;
}

bool KeyBindings::IsBinded(const std::string& action, int dik) const
{
    auto it = bindings.find(ActionBindName(action));
    return dik != 0 && it != bindings.end() && std::find(it->second.begin(), it->second.end(), dik) != it->second.end();
}

std::string KeyBindings::BindOfKey(int dik) const
{
    if (dik == 0)
        return {};
    for (const auto& [action, keys] : bindings)
        if (std::find(keys.begin(), keys.end(), dik) != keys.end())
            return action;
    return {};
}

std::string KeyBindings::ActionOfKey(int dik) const
{
    if (dik == 0)
        return {};
    for (const auto& [action, keys] : bindings)
        if (std::find(keys.begin(), keys.end(), dik) != keys.end())
            return ActionEnumName(action);
    return {};
}

int KeyBindings::KeyOfAction(const std::string& action) const
{
    auto it = bindings.find(ActionBindName(action));
    if (it == bindings.end())
        return 0;
    for (const int k : it->second)
        if (k != 0)
            return k;
    return 0;
}

std::string KeyDisplayName(int dik)
{
    std::string name = KeyNameFromCode(dik);
    if (name.rfind("DIK_", 0) == 0)
        name = name.substr(4);
    if (name.rfind("MOUSE", 0) == 0 && name.size() == 6)
        return "Mouse " + name.substr(5);
    static const std::pair<const char*, const char*> pretty[] = {{"RETURN", "Enter"}, {"SPACE", "Space"}, {"ESCAPE", "Esc"}, {"BACK", "Backspace"},
        {"LSHIFT", "Left Shift"}, {"RSHIFT", "Right Shift"}, {"LCONTROL", "Left Ctrl"}, {"RCONTROL", "Right Ctrl"}, {"LMENU", "Left Alt"},
        {"RMENU", "Right Alt"}, {"PRIOR", "Page Up"}, {"NEXT", "Page Down"}, {"CAPITAL", "Caps Lock"}, {"GRAVE", "`"}, {"MINUS", "-"},
        {"EQUALS", "="}, {"LBRACKET", "["}, {"RBRACKET", "]"}, {"SEMICOLON", ";"}, {"APOSTROPHE", "'"}, {"COMMA", ","}, {"PERIOD", "."},
        {"SLASH", "/"}, {"BACKSLASH", "\\"}, {"TAB", "Tab"}, {"DELETE", "Delete"}, {"INSERT", "Insert"}, {"HOME", "Home"}, {"END", "End"},
        {"UP", "Up"}, {"DOWN", "Down"}, {"LEFT", "Left"}, {"RIGHT", "Right"}, {"NUMPADENTER", "Numpad Enter"}, {"DIVIDE", "Numpad /"},
        {"MULTIPLY", "Numpad *"}, {"SUBTRACT", "Numpad -"}, {"ADD", "Numpad +"}, {"DECIMAL", "Numpad ."}};
    for (const auto& [from, to] : pretty)
        if (name == from)
            return to;
    if (name.rfind("NUMPAD", 0) == 0 && name.size() == 7)
        return "Numpad " + name.substr(6);
    return name;
}

int KeyBindings::ActionId(const std::string& action)
{
    const std::string name = ActionBindName(action);
    for (std::size_t i = 0; i < sizeof(kActions) / sizeof(kActions[0]); ++i)
        if (name == kActions[i].bind)
            return static_cast<int>(i);
    return -1;
}

std::string KeyBindings::ActionName(int id)
{
    if (id < 0 || id >= static_cast<int>(sizeof(kActions) / sizeof(kActions[0])))
        return {};
    return kActions[id].name;
}
} // namespace noolith::ui
