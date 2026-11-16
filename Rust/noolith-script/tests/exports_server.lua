-- The server classes (X-Ray's CSE_* as the scripts see them): what every class answers by
-- default, its flags, its own functions, its state written and read, and a script class built
-- on one. The sections named here are in no game, so no config is read. Run by the C++ engine
-- and the Rust engine; the reports must be the same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function fails(f, ...)
    local ok, e = pcall(f, ...)
    if ok then return "no error" end
    return (tostring(e):gsub("^[^\n]-:%d+: ", ""))
end
local function count(...) return select("#", ...) end
local function v3(v) return string.format("%.3f %.3f %.3f", v.x, v.y, v.z) end

local classes = {
    "cse_abstract", "cse_alife_object", "cse_alife_dynamic_object", "cse_alife_dynamic_object_visual", "cse_alife_creature_abstract",
    "cse_alife_monster_abstract", "cse_alife_human_abstract", "cse_alife_human_stalker", "cse_alife_monster_base", "cse_alife_trader",
    "cse_alife_creature_actor", "cse_alife_creature_crow", "cse_alife_space_restrictor", "cse_alife_smart_zone", "cse_alife_level_changer",
    "cse_custom_zone", "cse_anomalous_zone", "cse_zone_visual", "cse_torrid_zone", "cse_alife_online_offline_group", "cse_smart_cover",
    "cse_alife_object_physic", "cse_alife_object_hanging_lamp", "cse_alife_helicopter", "cse_alife_car", "cse_alife_inventory_box",
    "cse_alife_object_breakable", "cse_alife_object_climable", "cse_alife_item", "cse_alife_item_torch", "cse_alife_item_detector",
    "cse_alife_item_artefact", "cse_alife_item_pda", "cse_alife_item_document", "cse_alife_item_grenade", "cse_alife_item_explosive",
    "cse_alife_item_bolt", "cse_alife_item_custom_outfit", "cse_alife_item_helmet", "cse_alife_item_ammo", "cse_alife_item_weapon",
    "cse_alife_item_weapon_magazined", "cse_alife_item_weapon_magazined_w_gl", "cse_alife_item_weapon_shotgun",
    "cse_alife_item_weapon_auto_shotgun",
}
local asked = { "can_switch_online", "can_switch_offline", "interactive", "used_ai_locations", "can_save", "keep_saved_data_anyway", "g_team", "g_squad",
    "g_group", "bfUseful", "detect_probability", "get_current_task" }
local members = { "STATE_Read", "STATE_Write", "init", "on_spawn", "on_before_register", "on_register", "on_unregister", "switch_online",
    "switch_offline", "update", "on_death", "smart_touch", "enabled", "suitable", "register_npc", "unregister_npc", "task", "UPDATE_Read",
    "UPDATE_Write", "spawn_ini", "name", "move_offline", "health", "brain", "rank", "community", "squad_members", "description", "has_upgrade",
    "clone_addons" }

say("other classes", type(cse_alife_trader_abstract), type(CALifeMonsterBrain), type(CALifeHumanBrain), type(CALifeSmartTerrainTask))
for _, name in ipairs(classes) do
    local class = _G[name]
    local o = class("no_such_section")
    local answers = {}
    for _, f in ipairs(asked) do
        answers[#answers + 1] = o[f] and tostring(o[f](o)) or "-"
    end
    local has, static = {}, {}
    for _, f in ipairs(members) do
        has[#has + 1] = o[f] and "x" or "."
        static[#static + 1] = pcall(function() return class[f] end) and class[f] and "x" or "."
    end
    say(name, type(class), table.concat(answers, " "), table.concat(has), table.concat(static))
end

-- cse_abstract
local o = cse_alife_dynamic_object("no_such_section")
say("abstract", o.id, o.parent_id, o.script_version, "[" .. o:name() .. "]", o:section_name(), o:clsid(), v3(o.position), v3(o.angle))
say("alife", o.online, o.m_level_vertex_id, o.m_game_vertex_id, o.m_story_id, o:move_offline(), o:visible_for_map())
say("init", rawequal(o:init(), o), count(o:on_spawn()), count(o:on_register()), count(o:switch_online()), count(o:STATE_Write(net_packet())))
say("read only", fails(function() o.id = 5 end), fails(function() o.online = true end), fails(function() o.m_story_id = 1 end))
o.position.x = 5
local held = o.position
held.y = 7
held:add(vector():set(1, 1, 1))
say("position is the object's", v3(o.position), v3(held))
o.position = vector():set(9, 8, 7)
o.angle = vector():set(0.5, 1.5, 2.5)
say("position set", v3(o.position), v3(held), v3(o.angle))
local copy = vector():set(o.position)
copy.x = 100
say("a copy is a copy", v3(o.position), v3(copy))
o.m_level_vertex_id = 1234
o.m_game_vertex_id = 56
say("vertices", o.m_level_vertex_id, o.m_game_vertex_id)

-- the flags
say("flags", o:can_switch_online(), o:can_switch_offline(), o:interactive(), o:used_ai_locations(), o:can_save(), o:move_offline(), o:visible_for_map())
o:can_switch_online(false) o:can_switch_offline(false) o:use_ai_locations(false) o:move_offline(false) o:visible_for_map(false)
say("flags cleared", o:can_switch_online(), o:can_switch_offline(), o:interactive(), o:used_ai_locations(), o:can_save(), o:move_offline(), o:visible_for_map())
o:can_switch_online(true) o:move_offline(true)
say("flags set", o:can_switch_online(), o:can_switch_offline(), o:move_offline(), count(o:can_switch_online(true)), count(o:move_offline(true)))
local zone = cse_anomalous_zone("no_such_section")
say("a zone's flags", zone:can_switch_online(), zone:can_switch_offline(), zone:used_ai_locations(), cse_alife_dynamic_object.can_switch_offline(zone),
    cse_alife_dynamic_object.used_ai_locations(zone), cse_alife_space_restrictor.used_ai_locations(zone))
zone:can_switch_offline(true)
say("a zone stays", zone:can_switch_offline(), cse_alife_dynamic_object.can_switch_offline(zone))
local actor = cse_alife_creature_actor("no_such_section")
say("the actor", actor:can_switch_online(), actor:can_switch_offline(), cse_alife_creature_abstract.can_switch_offline(actor))
actor:can_switch_online(false)
say("the actor stays online", actor:can_switch_online(), cse_alife_creature_abstract.can_switch_online(actor))

-- creatures
local stalker = cse_alife_human_stalker("no_such_section")
say("creature", stalker:health(), stalker:alive(), stalker.team, stalker.squad, stalker.group, v3(stalker.o_torso), stalker:g_team(), stalker:g_squad(), stalker:g_group())
stalker.team = 3 stalker.squad = 258 stalker.group = 7.9
stalker.o_torso.x = 1.5
say("creature set", stalker.team, stalker.squad, stalker.group, v3(stalker.o_torso), stalker:g_team(), stalker:g_squad(), stalker:g_group(), cse_alife_dynamic_object_visual.can_switch_offline(stalker))
say("monster", stalker.m_smart_terrain_id, stalker:smart_terrain_id(), stalker.group_id, stalker:has_detector(), stalker:travel_speed(), stalker:current_level_travel_speed(),
    cse_alife_monster_base("no_such_section"):rank())
stalker.m_smart_terrain_id = 12
stalker:travel_speed(2.5) stalker:current_level_travel_speed(0.5)
say("monster set", stalker:smart_terrain_id(), stalker:travel_speed(), stalker:current_level_travel_speed(), count(stalker:travel_speed(1)), count(stalker:smart_terrain_task_activate()),
    count(stalker:smart_terrain_task_deactivate()), count(stalker:force_set_goodwill(100, 0)))
stalker:clear_smart_terrain()
say("smart terrain cleared", stalker.m_smart_terrain_id, fails(function() stalker.group_id = 4 end))
say("trader", stalker:community(), "[" .. stalker:profile_name() .. "]", "[" .. stalker:character_name() .. "]", stalker:rank(), stalker:reputation(), "[" .. stalker:character_icon() .. "]")
stalker:set_profile_name("some_profile") stalker:set_character_name("Somebody") stalker:set_rank(450)
say("trader set", stalker:profile_name(), stalker:character_name(), stalker:rank())
local brain, monster_brain = stalker:brain(), cse_alife_monster_base("no_such_section"):brain()
say("brains", type(brain), type(monster_brain), count(brain:can_choose_alife_tasks(false)), count(brain:update()), count(monster_brain:can_choose_alife_tasks(true)))
stalker:kill()
say("killed", stalker:health(), stalker:alive(), stalker:can_switch_offline(), cse_alife_dynamic_object.can_switch_offline(stalker))
local dying = cse_alife_monster_base("no_such_section")
dying:on_death(stalker)
say("died", dying:health(), dying:alive())
local trader = cse_alife_trader("no_such_section")
say("a trader", trader:community(), trader:profile_name(), trader:rank(), trader:can_switch_offline(), type(trader.health), type(trader.brain))
say("the actor's", actor:profile_name(), actor:rank(), actor:health(), type(actor.update), type(actor.brain))

-- squads
local squad = cse_alife_online_offline_group("no_such_section")
say("squad", squad:npc_count(), squad:commander_id(), squad:get_current_task())
squad:register_member(0) squad:register_member(0) squad:register_member(0)
say("squad members", squad:npc_count(), squad:commander_id())
local ids = {}
for member in squad:squad_members() do ids[#ids + 1] = member.id end
say("squad walked", table.concat(ids, " "))
squad:unregister_member(0) squad:unregister_member(5)
say("squad emptied", squad:npc_count(), squad:commander_id())
squad:force_change_position(vector():set(1, 2, 3))
squad:force_change_game_vertex_id(44)
say("squad moved", v3(squad.position), squad.m_game_vertex_id, count(squad:add_location_type("1,2,3,4")), count(squad:clear_location_types()))

-- covers and items
local cover = cse_smart_cover("no_such_section")
say("cover", "[" .. cover:description() .. "]", count(cover:set_available_loopholes({ a = true, b = false, [1] = true })), count(cover:set_available_loopholes(nil)),
    cover:enabled(stalker), cover:suitable(stalker), cover:task(stalker), cover:detect_probability())
local item = cse_alife_item_weapon_magazined_w_gl("no_such_section")
say("item", item:has_upgrade("up_a"), count(item:add_upgrade("up_a")), item:has_upgrade("up_a"), item:has_upgrade("up_b"), item:bfUseful())
say("weapon", item:get_ammo_elapsed(), item:get_ammo_magsize(), count(item:set_ammo_elapsed(17)), item:get_ammo_elapsed(), count(item:clone_addons(item)))
say("bolt", cse_alife_item_bolt("no_such_section"):can_save(), cse_alife_item.can_save(cse_alife_item_bolt("no_such_section")))

-- the tasks
local task = CALifeSmartTerrainTask(3, 77)
say("task", task:game_vertex_id(), task:level_vertex_id())
local patrol_task = CALifeSmartTerrainTask("no_such_patrol", 2)
say("patrol task", patrol_task:game_vertex_id(), patrol_task:level_vertex_id(), v3(patrol_task:position()), v3(CALifeSmartTerrainTask("no_such_patrol"):position()))

-- the spawn ini
local ini = o:spawn_ini()
say("spawn ini", type(ini), rawequal(ini, o:spawn_ini()), ini:section_exist("spawn"), rawequal(ini, stalker:spawn_ini()))

-- the state written, and read by every class from the same bytes (a packet's version here is 0:
-- the oldest spawns')
local written = net_packet()
o:STATE_Write(written)
say("written", written:w_tell(), written:r_u16(), written:r_float(), written:r_u32(), written:r_u32(), written:r_u32(), "[" .. written:r_stringZ() .. "]", written:r_u32(), written:r_u32(), written:r_eof())
local plain = net_packet()
cse_abstract("no_such_section"):STATE_Write(plain)
say("an abstract writes", plain:w_tell())
local function pattern()
    local p = net_packet()
    for i = 1, 40 do
        p:w_u8(i) p:w_u8(2) p:w_u8(0) p:w_stringZ("s" .. i) p:w_float(i * 0.25) p:w_u16(i)
    end
    return p
end
for _, name in ipairs(classes) do
    local read = _G[name]("no_such_section")
    local p = pattern()
    local size = p:w_tell()
    read:STATE_Read(p, size)
    local seen = { p:r_tell() }
    if read.health then seen[#seen + 1] = string.format("health %.4f team %d %d %d torso %s", read:health(), read.team, read.squad, read.group, v3(read.o_torso)) end
    if read.npc_count then seen[#seen + 1] = "members " .. read:npc_count() .. " " .. read:commander_id() end
    if read.description then seen[#seen + 1] = "cover " .. read:description() end
    if read.get_ammo_elapsed then seen[#seen + 1] = "ammo " .. read:get_ammo_elapsed() end
    if read.smart_terrain_id then seen[#seen + 1] = "smart " .. read:smart_terrain_id() end
    say("read " .. name, unpack(seen))
end
-- each class's own reading, asked of the class
local p = pattern()
cse_alife_dynamic_object_visual.STATE_Read(stalker, p, 0)
local q = pattern()
cse_alife_creature_abstract.STATE_Read(stalker, q, 0)
say("read as", p:r_tell(), q:r_tell())
-- an update
local update = net_packet()
update:w_float(0.75) update:w_u32(1) update:w_u8(2) update:w_vec3(vector():set(10, 20, 30)) update:w_float(1) update:w_float(2) update:w_float(3) update:w_float(4)
update:w_u8(5) update:w_u8(6) update:w_u8(7) update:w_u16(100) update:w_u16(200) update:w_float(1.5) update:w_float(2.5) update:w_u32(1) update:w_u32(2) update:w_u32(3)
update:w_stringZ("hello_dialog") update:w_u8(99)
local updated = cse_alife_human_stalker("no_such_section")
updated:UPDATE_Read(update)
say("update read", update:r_tell(), updated:health(), v3(updated.position), v3(updated.o_torso), updated.team, updated.squad, updated.group, count(updated:UPDATE_Write(net_packet())))
update:r_seek(0)
local item_updated = cse_alife_item("no_such_section")
item_updated:UPDATE_Read(update)
say("an item's update", update:r_tell())

-- a script class built on a server class: its overrides, and the engine's own through the class
class "se_test" (cse_alife_human_stalker)
function se_test:__init(section) super(section)
    self.log = {}
end
function se_test:can_switch_offline()
    self.log[#self.log + 1] = "asked"
    return cse_alife_human_stalker.can_switch_offline(self) and self.allowed == true
end
function se_test:STATE_Write(packet)
    cse_alife_human_stalker.STATE_Write(self, packet)
    packet:w_stringZ("mine")
end
function se_test:STATE_Read(packet, size)
    cse_alife_human_stalker.STATE_Read(self, packet, size)
    self.read = packet:r_stringZ()
end
local mine = se_test("no_such_section")
say("script class", type(mine), mine:section_name(), mine:can_switch_offline(), #mine.log, mine:can_switch_online(), mine:health(), mine:profile_name(), mine.id)
mine.allowed = true
say("script class allowed", mine:can_switch_offline(), cse_alife_human_stalker.can_switch_offline(mine), #mine.log)
local mine_written = net_packet()
mine:STATE_Write(mine_written)
say("script class wrote", mine_written:w_tell())
local mine_read = pattern()
mine:STATE_Read(mine_read, 0)
say("script class read", mine_read:r_tell(), mine.read, mine.team)
mine.position.z = 4
say("script class moved", v3(mine.position), rawequal(mine:init(), mine))

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
