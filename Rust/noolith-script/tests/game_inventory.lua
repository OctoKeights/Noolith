-- The actor's inventory a second into a new game: the player's items as the actor's item
-- objects, the slots, what the scripts give and take, eating, the money. Run by both harnesses
-- on a game (see parity-lua.sh); the reports must be the same. Ids are kept out: the two engines'
-- levels still differ in what else they hold.

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function section(item) return item and item:section() end

local actor = level.object_by_id(0)
local sim = alife()
local function carried()
    local list = {}
    actor:iterate_inventory(function(_, item) list[#list + 1] = item:section() .. string.format(" %.2f", item:condition()) end, nil)
    return table.concat(list, ", ")
end

say("carried", actor:object_count(), carried())
local each = 0
actor:inventory_for_each(function(item) each = each + 1 end)
say("for each", each, section(actor:object(0)), section(actor:object(actor:object_count() - 1)), actor:object(actor:object_count()), actor:object("no_such_thing"))
for slot = 0, 13 do
    local item = actor:item_in_slot(slot)
    if item then say("slot " .. slot, item:section(), item:parent():id(), sim:object(item:id()).parent_id) end
end
say("in the hands", actor:active_slot(), section(actor:active_item()))
for slot = 1, 5 do
    actor:activate_slot(slot)
    say("activate " .. slot, actor:active_slot(), section(actor:active_item()))
end
actor:activate_slot(100)
say("activate 100", actor:active_slot(), section(actor:active_item()))

-- What the scripts give the actor, and take away.
local first = actor:object(0)
local kind = first:section()
local before = actor:object_count()
local se_actor = sim:actor()
local made = sim:create(kind, se_actor.position, se_actor.m_level_vertex_id, se_actor.m_game_vertex_id, 0)
say("given", actor:object_count() - before, section(actor:object(before)), actor:object(before):id() == made.id, made.parent_id)
local given = actor:object(before)
given:set_condition(0.5)
say("condition", string.format("%.2f %.2f", given:condition(), first:condition()))
actor:mark_item_dropped(given)
say("marked", actor:marked_dropped(given), actor:marked_dropped(first), given:attachable_item_enabled())
actor:drop_item(given)
say("dropped", actor:object_count() - before, sim:object(made.id).parent_id, given:parent())
sim:release(sim:object(first:id()), true)
say("released", actor:object_count() - before, section(actor:object(0)) == kind)

-- Eating is the player's.
local food
actor:iterate_inventory(function(_, item) if not food and (item:section() == "bread" or item:section() == "conserva" or item:section() == "kolbasa") then food = item end end, nil)
if food then
    local name, count = food:section(), actor:object_count()
    actor:eat(food)
    say("eaten", name, actor:object_count() - count)
else
    say("eaten", "nothing to eat")
end

-- The money.
local money = actor:money()
say("money", money)
actor:transfer_money(100, nil)
actor:transfer_money(money + 1, actor)
actor:transfer_money(10, actor)
say("money after", actor:money() - money)
say("carried at the end", actor:object_count(), carried())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
