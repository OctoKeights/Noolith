-- The task classes (task, CGameTask, SGameTaskObjective): what the scripts set on a task and
-- its objectives is kept and read back. Run by the C++ engine and the Rust engine; the reports
-- must be the same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end

say("constants", task.fail, task.in_progress, task.completed, task.task_dummy, task.storyline, task.additional, task.insignificant)
say("types", type(CGameTask), type(SGameTaskObjective), type(task))

local t = CGameTask()
say("new task", "[" .. t:get_id() .. "]", t:get_priority(), "[" .. t:get_title() .. "]", "[" .. t:get_description() .. "]", "[" .. t:get_icon_name() .. "]",
    t:get_state(), t:get_type(), t:get_idx(), "[" .. t:get_map_location() .. "]", t:get_map_object_id(), t.def_ml_enabled, t:get_objectives_cnt(), t:get_objectives_cnt(true),
    t:get_objectives_cnt(false))
say("returns", count(t:set_id("a")), count(t:set_priority(1)), count(t:set_title("b")), count(t:set_description("c")), count(t:set_icon_name("d")), count(t:set_type(1)),
    count(t:set_map_location("e")), count(t:set_map_object_id(5)), count(t:set_map_hint("f")), count(t:set_article_id("g")), count(t:set_article_key("h")),
    count(t:add_complete_info("i")), count(t:add_complete_func("j")), count(t:add_on_complete_info("k")), count(t:add_on_complete_func("l")), count(t:add_fail_info("m")),
    count(t:add_fail_func("n")), count(t:add_on_fail_info("o")), count(t:add_on_fail_func("p")), count(t:set_object_id(6)))
t.def_ml_enabled = true
say("set", t:get_id(), t:get_priority(), t:get_title(), t:get_description(), t:get_icon_name(), t:get_type(), t:get_map_location(), t:get_map_object_id(), t.def_ml_enabled, t:get_state())
t:set_priority(-1)
t:set_type(task.insignificant)
t:set_map_object_id(70000)
say("numbers", t:get_priority(), t:get_type(), t:get_map_object_id())

local o = SGameTaskObjective(t, 3)
say("new objective", o:get_idx(), "[" .. o:get_title() .. "]", "[" .. o:get_description() .. "]", o:get_state(), o:get_type(), "[" .. o:get_map_location() .. "]", o:get_map_object_id(), o.def_ml_enabled)
o:set_title("part")
o:set_description("part text")
o:set_map_location("spot")
o:set_object_id(9)
say("add", count(t:add_objective(o)), t:get_objectives_cnt(), t:get_objectives_cnt(true))
o:set_description("changed after it was added")
local got = t:get_objective(1)
say("got", got:get_idx(), got:get_title(), got:get_description(), got:get_map_location(), got:get_map_object_id(), got:get_state())
got:set_title("renamed")
say("the task's own", t:get_objective(1):get_title(), o:get_title(), t:get_objective(0):get_title(), t:get_objective(0):get_idx())
t:add_objective(SGameTaskObjective(t, 2))
say("two", t:get_objectives_cnt(), t:get_objective(2):get_idx(), t:get_objective(1):get_idx())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
