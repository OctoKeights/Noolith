-- The game's exports that need a game folder: the console, the file system over the converted
-- data, saved games, the actor's statistics, Clear Sky's sound functions. Run by the C++ engine
-- and the Rust engine on the same game; the reports must be the same (see game_clsid.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end

-- The console.
local con = get_console()
say("console", type(con), type(CConsole), type(get_console))
for _, name in ipairs({ "g_game_difficulty", "snd_volume_eff", "g_important_save", "g_dynamic_music", "rs_fullscreen", "mouse_sens", "no_such_variable" }) do
    say("variable " .. name, con:get_float(name), con:get_integer(name), con:get_bool(name), con:get_string(name), con:get_token(name))
end
say("execute", count(con:execute("snd_volume_eff 0.25")), con:get_float("snd_volume_eff"), count(con:execute_deferred("snd_volume_eff 0.5  ")), con:get_float("snd_volume_eff"))
con:execute("g_game_difficulty gd_master")
say("difficulty", con:get_token("g_game_difficulty"), con:get_integer("g_game_difficulty"), con:get_string("g_game_difficulty"))
con:execute("g_dynamic_music off")
con:execute("g_important_save 0")
say("options", IsDynamicMusic(), IsImportantSave())
con:execute("g_dynamic_music on")
con:execute("g_important_save 1")
say("options on", IsDynamicMusic(), IsImportantSave(), count(con:show()), count(con:hide()), count(con:execute("")), count(con:execute("no_such_command 1")))

-- The file system.
local fs = getFS()
say("fs", type(fs), type(FS), FS.FS_ListFiles, FS.FS_ListFolders, FS.FS_ClampExt, FS.FS_RootOnly, FS.FS_sort_by_name_up, FS.FS_sort_by_modif_down)
local function there(...) local f = fs:exist(...) return f and (f.name .. " " .. f.size_real .. " " .. f.modif) or "nil" end
say("exist", there("$game_scripts$", "_g.script"), there("$game_scripts$", "no_such.script"), there("$game_config$", "system.ltx"), there("$game_config$", "misc\\no_such.ltx"),
    there("$no_such_alias$", "system.ltx"), there("$game_textures$", "act\\no_such.dds"), there("$game_spawn$", "all.spawn"))
local function tail(path) return (path:gsub("^.*/converted/[^/]*/", "<game>/")) end
say("update_path", tail(fs:update_path("$game_textures$", "act\\act_body.dds")), tail(fs:update_path("$game_meshes$", "actors\\stalker.OGF")), tail(fs:update_path("$game_anims$", "a.b\\camera")),
    tail(fs:update_path("$game_sounds$", "music\\theme.ogg")), tail(fs:update_path("$game_meshes$", "x.omf")), tail(fs:update_path("$game_data$", "")), fs:update_path("$nothing$", "a.txt"))
say("paths", there(fs:update_path("$game_scripts$", "_g.script")), there(fs:update_path("$game_scripts$", "_g.script")))
local list = fs:file_list_open_ex("$game_saves$", FS.FS_ListFiles, "*.sav")
say("saves", type(list), list:Size(), type(list:GetAt(0)), list:GetAt(0):NameFull(), list:GetAt(0):Size(), count(list:Sort(FS.FS_sort_by_modif_down)))
local scripts = fs:file_list_open("$game_scripts$", FS.FS_ListFiles)
local clamped = fs:file_list_open("$game_scripts$", FS.FS_ListFiles + FS.FS_ClampExt)
local none = fs:file_list_open("$game_scripts$", FS.FS_ListFolders)
say("lists", scripts:Size() > 100, scripts:Size() == clamped:Size(), none:Size(), scripts:GetAt(999999), fs:file_list_open("$nothing$", 1):Size(), fs:file_list_open("$game_config$", "misc", 1):Size() > 0)
local found = {}
for i = 0, scripts:Size() - 1 do
    local name = scripts:GetAt(i)
    if name == "_g.script" or name == "xr_logic.script" then found[#found + 1] = name end
end
table.sort(found)
say("scripts", table.concat(found, " "), count(scripts:Free()), scripts:Size(), count(fs:file_delete("$game_scripts$", "_g.script")), there("$game_scripts$", "_g.script"))
say("saved games", valid_saved_game("no such save"), valid_saved_game(""), type(CSavedGameWrapper))
local save = CSavedGameWrapper("no such save")
say("no save", save:level_name(), save:level_id(), save:actor_health(), save:game_time():timeToString(3), save:game_time():dateToString(0))

-- The actor's statistics.
say("stats", count(actor_stats.add_points("kills", "stalker", 2, 10)), actor_stats.get_points("kills"), actor_stats.get_points("totals"), actor_stats.get_points("nothing"))
actor_stats.add_points("kills", "bandit", 1, 5)
actor_stats.add_points("quests", "find", 3, 100)
actor_stats.add_points("kills", "stalker", 1, 1)
say("stats more", actor_stats.get_points("kills"), actor_stats.get_points("quests"), actor_stats.get_points("totals"), count(actor_stats.add_to_ranking(7)), count(actor_stats.remove_from_ranking(7)))

-- Clear Sky Enhanced Edition's sound functions.
local snd = xr_sound_impl
say("sound", type(snd), snd.update_impl(nil, 12), snd.set_sound_play_impl(nil, 12, nil, "state", "stalker", nil), snd.update_impl(nil, 12), snd.update_impl(nil, 12), snd.sound_exists(12))
snd.set_sound_play_impl(nil, 13, nil, "nil", "stalker", nil)
snd.set_sound_play_impl(nil, 14, nil, "talk", "stalker", nil)
snd.set_sound_play_impl(nil, 15, nil, "talk", "stalker", nil)
snd.destroy_npc_sound_impl(14)
say("sound more", snd.update_impl(nil, 13), snd.update_impl(nil, 14), count(snd.start_game_callback_impl()), snd.update_impl(nil, 15), snd.theme_exists("no_such_theme"), snd.theme_exists(nil),
    count(snd.reset_sound(1)), count(snd.load_npc_impl()))

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
