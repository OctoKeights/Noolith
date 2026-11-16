-- The AI graphs as the scripts see them: the game graph's levels and vertices, the gg_* functions,
-- and the level graph's vertices through level.*. Run by the C++ engine and the Rust engine on
-- the same game and level; the reports must be the same (see game_clsid.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function show(v) return string.format("(%.4f, %.4f, %.4f)", v.x, v.y, v.z) end

local gg = game_graph()
say("types", type(gg), type(CGameGraph), type(gg.levels), type(gg:levels()), gg_levels_count())
local n = 0
for entry in gg:levels() do
    n = n + 1
    local level = entry.level
    say("level " .. n, entry.id, level:id(), level:name(), level:section(), show(level:offset()))
end
local count = 0
while gg:valid_vertex_id(count) do count = count + 1 end
say("vertices", count, gg:valid_vertex_id(count), gg:valid_vertex_id(-1), gg:accessible(0), select("#", gg:accessible(0, true)))
for _, id in ipairs({ 0, 1, 2, math.floor(count / 2), count - 1, count, 4000000000 }) do
    local v = gg:vertex(id)
    say("vertex " .. id, show(v:level_point()), show(v:game_point()), v:level_id(), v:level_vertex_id(), gg:vertex_id(v), gg_vertex_level_id(id))
end
say("distance", string.format("%.4f", gg_distance(0, 1)), string.format("%.4f", gg_distance(0, count - 1)), gg_distance(0, count), gg_distance(count, 0), gg_distance(3, 3))

-- The level's own graph.
local vertices = level.vertex_count()
say("level graph", vertices, level.valid_vertex_id(0), level.valid_vertex_id(vertices - 1), level.valid_vertex_id(vertices), level.valid_vertex_id(-1))
for _, id in ipairs({ 0, 1, 1000, math.floor(vertices / 2), vertices - 1, vertices }) do
    local p = level.vertex_position(id)
    say("level vertex " .. id, show(p), level.vertex_id(p), level.vertex_id(vector():set(p.x + 0.2, p.y + 0.5, p.z - 0.2)), level.vertex_id(vector():set(p.x, p.y + 50, p.z)))
end
say("far", level.vertex_id(vector():set(100000, 0, 100000)), show(level.vertex_position(4000000000)))
local from = math.floor(vertices / 3)
for _, d in ipairs({ { 1, 0, 0, 5 }, { 0, 0, 1, 12.5 }, { -1, 0, -1, 30 }, { 0.3, 5, -0.7, 8 }, { 0, 0, 0, 5 }, { 1, 0, 0, 0 }, { 0, 1, 0, 3 } }) do
    say("direction " .. table.concat(d, " "), level.vertex_in_direction(from, vector():set(d[1], d[2], d[3]), d[4]), level.vertex_in_direction(vertices, vector():set(d[1], d[2], d[3]), d[4]))
end

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
