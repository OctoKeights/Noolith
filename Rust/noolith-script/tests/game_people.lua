-- The people and monsters on the level a second into a new game, as game_object shows them:
-- what the engine knows of each (its place, condition, community, rank, voice, restrictions,
-- relations), and what the scripts ask of one, read back. Run on each game by the C++ harness
-- and the Rust one; the reports must be the same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function v3(v) return string.format("%.2f %.2f %.2f", v.x, v.y, v.z) end

local actor = level.object_by_id(0)
say("actor", actor:id(), actor:name(), actor:section(), actor:clsid(), actor:alive(), v3(actor:position()), v3(actor:direction()), actor:story_id(), v3(actor:center()),
    actor:character_community(), actor:character_rank(), actor:money(), actor:get_visual_name(), string.format("%.3f %.3f %.3f", actor.health, actor.power, actor.radiation))
local people = {}
for id = 1, 65534 do
    local o = level.object_by_id(id)
    if o then
        people[#people + 1] = o
        say(id .. " " .. o:name(), o:section(), o:clsid(), o:alive(), v3(o:position()), v3(o:center()), o:level_vertex_id(), o:game_vertex_id(), string.format("%.3f", o.health),
            o:team() .. " " .. o:squad() .. " " .. o:group(), "[" .. o:character_community() .. "] " .. o:character_rank() .. " " .. o:money(), o:get_visual_name(), "[" .. o:sound_prefix() .. "]",
            "[" .. o:base_out_restrictions() .. "] [" .. o:base_in_restrictions() .. "]", o:relation(actor) .. " " .. actor:relation(o) .. " " .. o:general_goodwill(actor) .. " " .. o:goodwill(actor),
            type(o:spawn_ini()), o:spawn_ini():section_exist("logic"))
    end
end
say("on the level", #people)
if #people > 1 then
    local a, b = people[1], people[2]
    say("between two", a:relation(b), b:relation(a), a:relation(a), a:general_goodwill(b), a:relation(nil))
    a:set_goodwill(-2000, b)
    a:change_goodwill(100, b)
    say("goodwill set", a:goodwill(b), b:goodwill(a), a:general_goodwill(b), a:relation(b))
    a:reset_goodwill()
    say("goodwill reset", a:goodwill(b))
    a:set_community_goodwill("stalker", 250)
    a:change_community_goodwill("stalker", -50)
    say("community goodwill", a:community_goodwill("stalker"), a:community_goodwill("no_such_community"), relation_registry.community_goodwill("stalker", a:id()))
end
if #people > 0 then
    -- what the scripts ask of a person, read back (on an object of its own, away from the game's)
    local o = people[#people]
    local health, team = o.health, o:team()
    o.health = -0.25
    o.psy_health = -0.5 o.power = -0.125 o.radiation = 0.375 o.bleeding = 0.5 o.morale = -0.75
    say("conditions", string.format("%.3f %.3f %.3f %.3f %.3f %.3f %.3f", o.health - health, o.psy_health, o.power, o.radiation, o.bleeding, o.morale, 0))
    o.health = 1
    o:change_team(9, 8, 7)
    say("team", o:team(), o:squad(), o:group())
    o:change_team(team, 0, 0)
    o:remove_all_restrictions()
    o:add_restrictions("r_a, r_b,r_a", "r_c")
    o:add_restrictions("r_d", "")
    o:remove_restrictions("r_b", "r_x")
    say("restrictions", o:out_restrictions(), o:in_restrictions())
    o:remove_all_restrictions()
    say("restrictions cleared", o:out_restrictions() == o:base_out_restrictions(), o:in_restrictions() == o:base_in_restrictions())
    o:set_body_state(0) o:set_movement_type(1) o:set_mental_state(2) o:set_path_type(2) o:set_detail_path_type(3) o:set_dest_level_vertex_id(1234) o:set_dest_game_vertex_id(5)
    o:set_patrol_path("some_walk", 2, 1, true)
    say("movement", o:body_state(), o:target_body_state(), o:movement_type(), o:target_movement_type(), o:mental_state(), o:target_mental_state(), o:path_type(), o:detail_path_type(),
        o:level_vertex_id_dest(), o:patrol(), o:path_completed(), o:movement_enabled(), o:is_body_turning())
    o:movement_enabled(false)
    say("movement off", o:movement_enabled())
    o:movement_enabled(true)
    o:set_sight(3, vector():set(1, 2, 3), 0)
    local sight = o:sight_params()
    say("sight", sight.m_sight_type, v3(sight.m_vector), sight.m_object)
    o:set_sight(actor, true, true)
    sight = o:sight_params()
    say("sight at", sight.m_sight_type, sight.m_object:id(), type(CSightParams()))
    o:set_sight(5, false, false)
    say("sight type", o:sight_params().m_sight_type, o:sight_params().m_object)
    o:clear_animations()
    o:add_animation("idle_0", true, false) o:add_animation("wave", false, true)
    say("animations", o:animation_count())
    o:clear_animations()
    say("animations cleared", o:animation_count())
    say("flags", o:invulnerable(), o:take_items_enabled(), o:can_select_weapon(), o:sniper_update_rate(), o:death_sound_enabled(), o:is_trade_enabled())
    o:invulnerable(true) o:take_items_enabled(false) o:can_select_weapon(false) o:sniper_update_rate(true) o:death_sound_enabled(false) o:disable_trade() o:enable_talk()
    say("flags set", o:invulnerable(), o:take_items_enabled(), o:can_select_weapon(), o:sniper_update_rate(), o:death_sound_enabled(), o:is_trade_enabled(), o:is_talk_enabled())
    o:invulnerable(false) o:take_items_enabled(true) o:can_select_weapon(true) o:sniper_update_rate(false) o:death_sound_enabled(true) o:enable_trade() o:disable_talk()
    say("nothing going on", o:see(actor), o:critically_wounded(), o:best_enemy(), o:best_danger(), o:best_weapon(), o:weapon_strapped(), o:weapon_unstrapped(), o:in_smart_cover(),
        o:is_there_items_to_pickup(), o:use_smart_covers_only(), o:special_danger_move())
    local seen = 0
    for _ in o:memory_visible_objects() do seen = seen + 1 end
    for _ in o:memory_sound_objects() do seen = seen + 1 end
    local hit = o:get_monster_hit_info()
    say("memory", seen, hit.who, hit.time, v3(hit.direction))
    local here = o:position()
    local vertex, place = o:accessible_nearest(here, vector())
    say("accessible", o:accessible(here), o:accessible(vertex), o:accessible(4000000000), vertex == o:level_vertex_id(), v3(place))
    local money = o:money()
    o:give_money(150)
    say("money", o:money() - money)
    o:give_money(-150)
    local rank = o:character_rank()
    o:set_character_rank(777)
    say("rank", o:character_rank(), o:rank())
    o:set_character_rank(rank)
    say("sounds", o:active_sound_count(), o:active_sound_count(true), o:add_sound("no_such_sound_", 3, 0, 1, 1, 4000), o:add_sound("no_such_sound_", 3, 0, 1, 1, 4000))
    o:remove_sound(4000)
end

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return #out
