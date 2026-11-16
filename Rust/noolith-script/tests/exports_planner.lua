-- The action planner's classes (world_property, world_state, property_storage,
-- property_evaluator, property_evaluator_const, action_base, action_planner, planner_action,
-- cast_planner): the values, a planner of script classes making and following its plans, what a
-- script's class overrides and what it reaches of the engine's, a planner inside an action.
-- Run by the C++ engine and the Rust engine; the reports must be the same (see
-- luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end

say("types", type(world_property), type(world_state), type(property_storage), type(property_evaluator), type(property_evaluator_const),
    type(action_base), type(action_planner), type(planner_action), type(cast_planner))

-- world_property
local a, b, c = world_property(3, true), world_property(3, false), world_property(4, false)
say("property", a:condition(), a:value(), b:condition(), b:value())
say("property order", a < b, b < a, a < c, c < a, a == b, a == world_property(3, true), a ~= c)

-- world_state
local s = world_state()
say("state returns", count(s:add_property(a)), count(s:remove_property(9)), count(s:clear()))
s:add_property(world_property(5, true))
s:add_property(world_property(2, false))
s:add_property(world_property(9, true))
say("state", s:property(5):value(), s:property(2):value(), s:property(2):condition(), s:property(7))
local t = world_state(s)
say("copy", t == s, t < s, s < t)
t:remove_property(2)
say("less", t == s, t < s, s < t, s:includes(t), t:includes(s))
t:add_property(world_property(2, true))
say("other value", t == s, t < s, s < t, s:includes(t), t:includes(s))
t:clear()
say("cleared", t:property(5), s:includes(t), t:includes(s), t == world_state())
s:add_property(world_property(5, false)) -- a property once in keeps its value? (as the engine has it)
say("again", s:property(5):value())

-- property_storage
local st = property_storage()
say("storage", st:property(1), count(st:set_property(1, true)), st:property(1), st:property(2))
st:set_property(1, false)
say("storage reset", st:property(1))

-- evaluators
local world = { [1] = false, [2] = false, [3] = false }
local asked = {}
class "flag" (property_evaluator)
function flag:__init(id, name) super(nil, name) self.id = id end
function flag:evaluate()
    asked[#asked + 1] = self.id
    return world[self.id]
end
local plain = property_evaluator()
say("evaluator", plain:evaluate(), plain.object, plain.storage, count(plain:setup(nil, st)), plain.storage ~= nil, plain.storage:property(1))
local constant = property_evaluator_const(true)
say("constant", constant:evaluate(), property_evaluator_const(false):evaluate(), constant.object, constant.storage)
local f = flag(1, "one")
say("script evaluator", f:evaluate(), property_evaluator.evaluate(f), f.object, f.storage)

-- actions
local trace = {}
class "step" (action_base)
function step:__init(name) super(nil, name) self.name = name end
function step:initialize() action_base.initialize(self) trace[#trace + 1] = self.name .. ".initialize" end
function step:execute() action_base.execute(self) trace[#trace + 1] = self.name .. ".execute" if self.does then self.does() end end
function step:finalize() action_base.finalize(self) trace[#trace + 1] = self.name .. ".finalize" end
local function took() local text = table.concat(trace, " ") trace = {} return text end

local lone = action_base()
say("action", lone.object, lone.storage, count(lone:initialize()), count(lone:execute()), count(lone:finalize()), lone:weight(world_state(), world_state()))
lone:set_weight(7)
say("weight", lone:weight(world_state(), world_state()), count(lone:set_weight(3)), count(lone:add_precondition(a)), count(lone:add_effect(b)),
    count(lone:remove_precondition(3)), count(lone:remove_effect(3)))

-- a planner: 1 and 2 are to be made true, then 3
local planner = action_planner()
say("planner", planner.object, planner.storage ~= nil, planner:initialized(), planner:current_action_id(), planner:current_action(), planner:action(1), planner:evaluator(1))
say("planner returns", count(planner:setup(nil)), count(planner:update()), count(planner:clear()), count(planner:show("")), count(planner:remove_action(5)),
    count(planner:remove_evaluator(5)), count(planner:set_goal_world_state(world_state())))
planner:setup(nil)
local evaluators = {}
for id = 1, 3 do
    evaluators[id] = flag(id, "flag" .. id)
    say("add evaluator", id, count(planner:add_evaluator(id, evaluators[id])), evaluators[id].storage ~= nil, planner:evaluator(id) == evaluators[id])
end
local make1, make2, make3 = step("make1"), step("make2"), step("make3")
make1:add_precondition(world_property(1, false)) make1:add_effect(world_property(1, true))
make2:add_precondition(world_property(1, true)) make2:add_precondition(world_property(2, false)) make2:add_effect(world_property(2, true))
make3:add_precondition(world_property(1, true)) make3:add_precondition(world_property(2, true)) make3:add_effect(world_property(3, true))
planner:add_action(10, make1) planner:add_action(20, make2) planner:add_action(30, make3)
say("added", planner:action(10) == make1, planner:action(20) == make2, planner:action(40), make1.storage ~= nil, planner:current_action_id(), planner:initialized())
local goal = world_state()
goal:add_property(world_property(3, true))
planner:set_goal_world_state(goal)
say("before", planner:actual())
asked = {}
planner:update()
say("update 1", took(), planner:current_action_id(), planner:current_action() == make1, planner:initialized(), planner:actual(), table.concat(asked, ","))
asked = {}
planner:update()
say("update 2", took(), planner:current_action_id(), table.concat(asked, ","))
world[1] = true
asked = {}
say("changed", planner:actual(), table.concat(asked, ","))
asked = {}
planner:update()
say("update 3", took(), planner:current_action_id(), planner:current_action() == make2, table.concat(asked, ","))
world[2] = true
planner:update()
say("update 4", took(), planner:current_action_id())
world[3] = true
planner:update()
say("update 5 (the goal met)", took(), planner:current_action_id(), planner:initialized(), planner:actual())
planner:update()
say("update 6", took(), planner:current_action_id())
world[3] = false
world[2] = false
planner:update()
say("update 7 (back)", took(), planner:current_action_id())

-- an action that changes the world as it runs, and one that asks its planner
make2.does = function() world[2] = true say("inside", planner:current_action_id(), planner:current_action() == make2, planner:initialized()) end
planner:update()
say("update 8", took(), planner:current_action_id())
planner:update()
say("update 9", took(), planner:current_action_id())
make2.does = nil

-- no way to the goal
world[1], world[2], world[3] = false, false, false
planner:remove_action(10)
say("removed", planner:action(10), planner:actual())
planner:update()
say("update 10 (no plan)", took(), planner:current_action_id(), planner:initialized())
local again = step("make1b")
again:add_precondition(world_property(1, false)) again:add_effect(world_property(1, true))
planner:add_action(10, again)
planner:update()
say("update 11", took(), planner:current_action_id())

-- weights: the cheaper way is taken
local short = step("short")
short:add_precondition(world_property(1, false)) short:add_effect(world_property(3, true))
short:set_weight(5)
planner:add_action(40, short)
planner:update()
say("update 12 (three steps of 1 or one of 5)", took(), planner:current_action_id())
planner:remove_action(40) -- (the action is gone with it: not one to add again)
short = step("short2")
short:add_precondition(world_property(1, false)) short:add_effect(world_property(3, true))
short:set_weight(2)
planner:add_action(40, short)
planner:update()
say("update 13 (one of 2)", took(), planner:current_action_id())
class "heavy" (step)
function heavy:__init(name) super(name) end
function heavy:weight(to, from) return 9 end
local dear = heavy("dear")
dear:add_precondition(world_property(1, false)) dear:add_effect(world_property(3, true))
say("script weight", dear:weight(world_state(), world_state()), action_base.weight(dear, world_state(), world_state()))
planner:remove_action(40) planner:add_action(40, dear)
planner:update()
say("update 14 (one of 9)", took(), planner:current_action_id())

-- a property no evaluator gives counts as false
local needs = step("needs")
needs:add_precondition(world_property(77, false)) needs:add_effect(world_property(3, true))
planner:add_action(50, needs)
planner:update()
say("update 15", took(), planner:current_action_id())
planner:remove_action(50)

-- an id that is taken stays what it was
planner:add_action(40, step("other"))
planner:add_evaluator(1, flag(1, "other"))
say("taken", planner:action(40) == dear, planner:evaluator(1) == evaluators[1])

-- an evaluator's error comes out of the update
local good = flag.evaluate
flag.evaluate = function(self) error("no answer") end
local ok, message = pcall(planner.update, planner)
say("error", ok, type(message), message == planner) -- (luabind has let go of the message: the error is the call's last argument)
flag.evaluate = good
planner:update()
say("after the error", took(), planner:current_action_id())
flag.evaluate = function(self) return 5 end
ok, message = pcall(planner.update, planner)
say("not a boolean", ok, message, took(), planner:current_action_id()) -- (taken as true)
flag.evaluate = good

-- cleared
planner:clear()
say("cleared", planner:action(10), planner:evaluator(1), planner:current_action_id(), planner:initialized())
planner:update()
say("update on nothing", took(), planner:current_action_id())

-- a planner inside an action
local outer = action_planner()
outer:setup(nil)
local inner = planner_action(nil, "inner")
say("planner_action", inner.object, inner:initialized(), inner:current_action_id(), cast_planner(inner) == inner, cast_planner(lone), cast_planner(step("fresh")), type(inner.storage),
    inner:weight(world_state(), world_state()))
inner:add_precondition(world_property(1, false))
inner:add_effect(world_property(2, true))
outer:add_evaluator(1, flag(1, "outer1"))
outer:add_evaluator(2, flag(2, "outer2"))
outer:add_action(1, inner)
say("adopted", outer:action(1) == inner, cast_planner(outer:action(1)) == inner)
local og = world_state()
og:add_property(world_property(2, true))
outer:set_goal_world_state(og)
local sub = step("sub")
sub:add_precondition(world_property(2, false)) sub:add_effect(world_property(2, true))
inner:add_evaluator(2, flag(2, "inner2"))
inner:add_action(7, sub)
world[1], world[2] = false, false
outer:update()
say("outer 1", took(), outer:current_action_id(), inner:current_action_id(), inner:initialized())
outer:update()
say("outer 2", took(), outer:current_action_id(), inner:current_action_id())
world[1] = true
outer:update()
say("outer 3 (its condition gone)", took(), outer:current_action_id(), outer:initialized(), inner:current_action_id(), inner:initialized())

class "wrapper" (planner_action)
function wrapper:__init(name) super(nil, name) end
function wrapper:initialize() planner_action.initialize(self) trace[#trace + 1] = "wrapper.initialize" end
function wrapper:execute() trace[#trace + 1] = "wrapper.execute(" planner_action.execute(self) trace[#trace + 1] = ")" end
function wrapper:finalize() planner_action.finalize(self) trace[#trace + 1] = "wrapper.finalize" end
local w = wrapper("w")
w:add_precondition(world_property(1, true))
w:add_effect(world_property(2, true))
outer:add_action(2, w)
local wsub = step("wsub")
wsub:add_precondition(world_property(2, false)) wsub:add_effect(world_property(2, true))
w:add_evaluator(2, flag(2, "w2"))
w:add_action(3, wsub)
outer:update()
say("outer 4", took(), outer:current_action_id(), w:current_action_id())
outer:update()
say("outer 5", took(), outer:current_action_id(), w:current_action_id())
world[2] = true
outer:update()
say("outer 6", took(), outer:current_action_id(), w:current_action_id(), w:initialized())
world[1], world[2] = false, false
outer:update()
say("outer 7", took(), outer:current_action_id(), w:current_action_id(), w:initialized(), inner:initialized())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
