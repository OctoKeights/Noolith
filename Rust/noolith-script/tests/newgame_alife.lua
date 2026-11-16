-- A new game's simulator: every object all.spawn and the scripts made, as the scripts see it
-- (its place, its class's answers, what its STATE_Write writes), the story objects, the levels,
-- the relations, the patrol paths the smart terrains use. Run by the C++ engine right after its
-- new game (--new-game-lua) and by the Rust engine after its own; the reports must be the same.

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function v3(v) return string.format("%.3f %.3f %.3f", v.x, v.y, v.z) end
local function try(f, ...)
    local ok, value = pcall(f, ...)
    if ok then return tostring(value) end
    return "error"
end
local function flag(o, name)
    if not o[name] then return "-" end
    local ok, value = pcall(o[name], o)
    if not ok then return "!" end
    return value == true and "y" or value == false and "n" or tostring(value)
end

local sim = alife()
say("simulator", type(sim), type(alife_simulator), sim:switch_distance(), sim:valid_object_id(0), sim:valid_object_id(65535))
local actor = sim:actor()
say("actor", actor.id, actor:name(), actor:section_name(), rawequal(actor, sim:object(0)), rawequal(actor, sim:object(actor:name())), rawequal(actor, sim:object(0, true)),
    sim:object(65000), sim:object("no_such_object"))

local count, squads = 0, 0
local names = {}
for id = 0, 65534 do
    local o = sim:object(id)
    if o then
        count = count + 1
        names[#names + 1] = o:name()
        local line = { o:section_name(), o:clsid(), v3(o.position), v3(o.angle), o.m_level_vertex_id, o.m_game_vertex_id, o.m_story_id, o.parent_id, o.script_version, tostring(o.online),
            flag(o, "can_switch_online") .. flag(o, "can_switch_offline") .. flag(o, "interactive") .. flag(o, "used_ai_locations") .. flag(o, "can_save") .. flag(o, "keep_saved_data_anyway")
            .. flag(o, "move_offline") .. flag(o, "visible_for_map") }
        if o.health then
            line[#line + 1] = string.format("h %.3f %d %d %d t %s", o:health(), o.team, o.squad, o.group, v3(o.o_torso))
        end
        if o.community then
            line[#line + 1] = "c " .. o:community() .. " " .. o:profile_name() .. " " .. o:rank() .. " " .. o:reputation() .. " [" .. o:character_name() .. "] " .. o:character_icon()
        end
        if o.smart_terrain_id then
            line[#line + 1] = string.format("m %d %d %s %.3f %.3f", o:smart_terrain_id(), o.group_id, o.community and "-" or tostring(o:rank()), o:travel_speed(), o:current_level_travel_speed())
        end
        if o.npc_count and o.squad_members then
            squads = squads + 1
            local ids = {}
            for member in o:squad_members() do ids[#ids + 1] = member.id .. (rawequal(member.object, sim:object(member.id)) and "" or "?") end
            line[#line + 1] = "g " .. o:npc_count() .. " " .. o:commander_id() .. " [" .. table.concat(ids, " ") .. "]"
        end
        if o.get_ammo_elapsed then line[#line + 1] = "w " .. o:get_ammo_elapsed() .. " " .. o:get_ammo_magsize() end
        if o.description then line[#line + 1] = "cover " .. o:description() end
        -- what it writes: the engine's state and, for a script class, its own after it
        local p = net_packet()
        local wrote = pcall(o.STATE_Write, o, p)
        local sum = 0
        while not p:r_eof() do sum = (sum * 31 + p:r_u8()) % 1000000007 end
        line[#line + 1] = "s " .. (wrote and "" or "!") .. p:w_tell() .. " " .. sum
        say(id .. " " .. o:name(), unpack(line))
    end
end
say("objects", count, squads)

-- the story objects and the spawn story ids
local stories, spawns = {}, {}
for id = 0, 2000 do
    local o = sim:story_object(id)
    if o then stories[#stories + 1] = id .. "=" .. o:name() end
    local spawn = sim:spawn_id(id)
    if spawn ~= 65535 then spawns[#spawns + 1] = id .. "=" .. spawn end
end
say("stories", #stories, table.concat(stories, " "))
say("spawn stories", #spawns, table.concat(spawns, " "))

-- the levels
local levels = {}
for id = 0, 40 do
    local name = sim:level_name(id)
    if name ~= "" then levels[#levels + 1] = id .. "=" .. name .. "=" .. sim:level_id(name) end
end
say("levels", table.concat(levels, " "), sim:level_id("no_such_level"), "[" .. sim:level_name(200) .. "]", "[" .. sim:level_name(-1) .. "]", level.name(), level.present())

-- infos, relations
say("infos", sim:has_info(0, "no_such_info"), sim:dont_has_info(0, "no_such_info"))
local communities = { "actor", "stalker", "bandit", "dolg", "freedom", "killer", "army", "ecolog", "monolith", "zombied", "monster", "csky", "renegade", "trader", "no_such_community" }
for _, from in ipairs(communities) do
    local row = {}
    for _, to in ipairs(communities) do row[#row + 1] = relation_registry.community_relation(from, to) end
    say("relation " .. from, table.concat(row, " "), relation_registry.community_goodwill(from, 0))
end
local goodwill = {}
for id = 1, 400 do
    if sim:object(id) and sim:object(id).community then
        goodwill[#goodwill + 1] = id .. ":" .. relation_registry.get_general_goodwill_between(id, 0) .. ":" .. relation_registry.get_general_goodwill_between(0, id)
    end
    if #goodwill >= 40 then break end
end
say("goodwill", table.concat(goodwill, " "))

-- the patrol paths the objects' names lead to
local shown = 0
local endings = { "", "_traveller_actor", "_traveller_squad", "_spawn_point", "_walk", "_look", "_walker_1_walk", "_guard_1_walk", "_sleep_1", "_camper_1_walk", "_kamp_1", "_patrol_1_walk" }
for _, name in ipairs(names) do
    for _, ending in ipairs(endings) do
        local path = name .. ending
        if level.patrol_path_exists(path) then
            shown = shown + 1
            if shown <= 150 then
                local p = patrol(path)
                local points = {}
                for i = 0, math.min(p:count(), 6) - 1 do
                    points[#points + 1] = p:name(i) .. " " .. v3(p:point(i)) .. " " .. p:level_vertex_id(i) .. " " .. p:game_vertex_id(i) .. " " .. tostring(p:terminal(i)) .. " " .. p:index(p:name(i))
                        .. " " .. tostring(p:flag(i, 0)) .. tostring(p:flags(i):get()) 
                end
                say("patrol " .. path, p:count(), p:get_nearest(vector():set(0, 0, 0)), table.concat(points, "; "), p:level_vertex_id(99), p:game_vertex_id(99), v3(p:point(99)), "[" .. p:name(99) .. "]",
                    p:index("no_such_point"), tostring(p:terminal(99)))
                local task = CALifeSmartTerrainTask(path, 0)
                say("task " .. path, task:game_vertex_id(), task:level_vertex_id(), v3(task:position()))
            end
        end
    end
end
say("patrols", shown, level.patrol_path_exists("no_such_path"), patrol.start, patrol.stop, patrol.nearest, patrol.custom, patrol.next, patrol.continue, patrol.dummy)

-- the map's spots the scripts put on
local spots = {}
for id = 0, 65534 do
    for _, kind in ipairs({ "treasure", "primary_task_location", "secondary_task_location", "alife_presentation_smart_base_stalker", "level_changer_up", "ui_pda2_trader_location",
        "ui_pda2_mechanic_location", "ui_pda2_scout_location", "ui_pda2_medic_location", "ui_pda2_quartermaster_location" }) do
        local n = level.map_has_object_spot(id, kind)
        if n ~= 0 then spots[#spots + 1] = id .. ":" .. kind .. ":" .. n end
    end
end
say("map spots", #spots, table.concat(spots, " "))

-- What iterate_objects makes of its function's answer: anything but false and nil stops it (no
-- cast fails), and the function's error reaches the caller as the call's last argument, the
-- function itself, not as its message.
do
    local seen = 0
    local ok, what = pcall(function() alife():iterate_objects(function(o) seen = seen + 1 return 5 end) end)
    say("iterate, a number", ok, type(what), seen)
    seen = 0
    ok, what = pcall(function() alife():iterate_objects(function(o) seen = seen + 1 return nil end) end)
    say("iterate, nil", ok, type(what), seen > 5)
    seen = 0
    local failing = function(o) seen = seen + 1 error("stop it") end
    ok, what = pcall(function() alife():iterate_objects(failing) end)
    say("iterate, an error", ok, type(what), what == failing, seen)
end

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return #out
