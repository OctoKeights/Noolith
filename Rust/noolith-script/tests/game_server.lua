-- The server classes on a game's own sections: what their constructors read from the configs
-- (rank, speeds, the character profile, a magazine's size, the custom data file), and a task's
-- place on the graphs. Run on each game by the C++ engine and the Rust engine; the reports must
-- be the same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function v3(v) return string.format("%.3f %.3f %.3f", v.x, v.y, v.z) end
local ini = system_ini()

local function custom_data(o)
    local p = net_packet()
    o:STATE_Write(p)
    p:r_seek(18)
    local text = p:r_stringZ()
    return #text .. " [" .. text:sub(1, 60):gsub("%c", " ") .. "]"
end

local people = { "stalker", "stalker_trader", "zat_b38_stalker_corpse_3", "zat_b44_stalker_barge", "sar_monolith_respawn", "arena_second_battle_stalker_1", "esc_wolf",
    "stalker_sakharov", "m_trader", "trader" }
for _, section in ipairs(people) do
    if ini:section_exist(section) then
        local o = cse_alife_human_stalker(section)
        say("person " .. section, cse_alife_monster_base(section):rank(), o:travel_speed(), o:current_level_travel_speed(), o:profile_name(), o:community(), o:rank(), o:clsid(), custom_data(o),
            o:spawn_ini():section_exist("dont_spawn_loot"), o:spawn_ini():section_exist("logic"), o:spawn_ini():section_exist("smart_terrains"))
        local t = cse_alife_trader(section)
        say("as a trader " .. section, t:profile_name(), custom_data(t))
    end
end
local monsters = { "bloodsucker_weak", "m_bloodsucker_e", "snork_weak", "gen_snork_anim_left_0", "dog_weak", "m_dog_e", "flesh_weak", "boar_weak", "m_crow", "pseudodog_weak",
    "m_controller_e", "burer_normal" }
for _, section in ipairs(monsters) do
    if ini:section_exist(section) then
        local o = cse_alife_monster_base(section)
        say("monster " .. section, o:rank(), o:travel_speed(), o:current_level_travel_speed(), o:health(), custom_data(o), o:can_switch_offline(), o:used_ai_locations())
    end
end
local weapons = { "wpn_ak74", "wpn_pm", "wpn_bm16", "wpn_rpg7", "wpn_knife", "wpn_binoc", "wpn_svd", "wpn_groza", "wpn_spas12", "wpn_toz34" }
for _, section in ipairs(weapons) do
    if ini:section_exist(section) then
        local o = cse_alife_item_weapon_magazined(section)
        say("weapon " .. section, o:get_ammo_magsize(), o:get_ammo_elapsed(), custom_data(o))
    end
end
for _, section in ipairs({ "actor", "mp_actor", "ammo_9x18_fmj", "device_torch", "smart_terrain", "physic_object", "inventory_box", "zone_mine_field", "level_changer", "space_restrictor" }) do
    if ini:section_exist(section) then
        local o = cse_alife_dynamic_object_visual(section)
        local a = cse_alife_creature_actor(section)
        say("object " .. section, custom_data(o), o:section_name(), a:profile_name(), a:can_switch_offline(), o:name() == "", o.id)
    end
end
say("no section", custom_data(cse_alife_human_stalker("no_such_section")), cse_alife_human_stalker("no_such_section"):profile_name())

-- a task's place: on the level the objects are on its level vertex's, else its game vertex's
local graph = game_graph()
local function task_at(game_vertex, level_vertex)
    local task = CALifeSmartTerrainTask(game_vertex, level_vertex)
    return task:game_vertex_id() .. " " .. task:level_vertex_id() .. " " .. v3(task:position())
end
-- (The level the reports are run on: each game's first.)
local first = { zaton = true, marsh = true, l01_escape = true }
local here
for entry in graph:levels() do
    if first[entry.level:name()] then here = entry.id end
end
local shown, other = 0, nil
for i = 0, 3000 do
    if not graph:valid_vertex_id(i) then break end
    local v = graph:vertex(i)
    if v:level_id() ~= here and not other then other = i end
    if v:level_id() == here and shown < 3 then
        shown = shown + 1
        say("task on the level", task_at(i, v:level_vertex_id()), task_at(i, 5), task_at(i, 4000000000))
    end
end
if other then say("task elsewhere", task_at(other, 5), task_at(other, graph:vertex(other):level_vertex_id())) end
say("task nowhere", task_at(65535, 0), task_at(60000, 1))

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
