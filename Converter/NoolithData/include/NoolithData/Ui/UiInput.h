#pragma once

// Keys as the games' scripts and configs name them: DirectInput key codes (DIK_ESCAPE = 1, ...),
// X-Ray's key names (kESCAPE) and the actions bound to them (kQUIT, kUI_ACCEPT, ...) from
// default_controls.ltx and the user's bindings.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiCore.h"

#include <map>
#include <string>
#include <vector>

namespace noolith::ui
{
/** The DIK code of a key name ("kESCAPE", "DIK_ESCAPE" or "ESCAPE"); 0 if unknown. */
NOOLITH_DATA_API int KeyCodeFromName(const std::string& name);
/** The "DIK_..." name of a code, or "" if unknown. */
NOOLITH_DATA_API std::string KeyNameFromCode(int dik);
/** Every known key: name ("DIK_ESCAPE") and code. */
NOOLITH_DATA_API const std::vector<std::pair<std::string, int>>& AllKeys();

/** The name a key shows in the Controls tab ("W", "Space", "Mouse 1"). */
NOOLITH_DATA_API std::string KeyDisplayName(int dik);

/**
 * Key bindings: action name ("kQUIT" or "quit") to its primary and secondary keys (bind, bind_sec),
 * from configs/default_controls.ltx and the player's user.ltx.
 */
class KeyBindings
{
public:
    NOOLITH_DATA_API void Load(const FileSystem& fs);
    /** Binds a key to an action's slot (0 primary, 1 secondary), taking it from any other action. */
    NOOLITH_DATA_API void Bind(const std::string& action, int dik, int slot = 0);
    NOOLITH_DATA_API void Unbind(const std::string& action, int slot);
    NOOLITH_DATA_API void UnbindAll();
    /** A console line: "bind <action> <key>", "bind_sec ...", "unbind <action>", "unbindall"; false if it's not one. */
    NOOLITH_DATA_API bool Execute(const std::string& command);
    /** The bindings as "bind" lines for user.ltx. */
    NOOLITH_DATA_API std::string SaveText() const;
    /** The key in an action's slot, or 0. */
    NOOLITH_DATA_API int Key(const std::string& action, int slot) const;
    NOOLITH_DATA_API bool IsBinded(const std::string& action, int dik) const;
    /** The action bound to a key ("kQUIT"), or "" if none. */
    /** The action a key is bound to by its bind name ("inventory"), or empty. */
    NOOLITH_DATA_API std::string BindOfKey(int dik) const;
    NOOLITH_DATA_API std::string ActionOfKey(int dik) const;
    /** The first key bound to an action, or 0. */
    NOOLITH_DATA_API int KeyOfAction(const std::string& action) const;
    /** The action's number as dik_to_bind returns it (the index in X-Ray's action table), or -1. */
    NOOLITH_DATA_API static int ActionId(const std::string& action);
    NOOLITH_DATA_API static std::string ActionName(int id);

    /** Every action's bind name ("left", "forward", ...) in X-Ray's table order. */
    NOOLITH_DATA_API static std::vector<std::string> ActionBindNames();

private:
    std::map<std::string, std::vector<int>> bindings; // bind name -> [primary, secondary] (0 = none)
};
} // namespace noolith::ui
