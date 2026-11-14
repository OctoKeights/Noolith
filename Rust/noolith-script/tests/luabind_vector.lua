-- The scripts' vector class: an engine class used from Lua and extended from Lua. Run by the
-- C++ engine and the Rust engine; the reports must be the same (see luabind_classes.lua).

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
local function errors(f, ...) return not pcall(f, ...) end
local function show(v) return string.format("(%.6g, %.6g, %.6g)", v.x, v.y, v.z) end

-- Making one, its fields.
local v = vector()
say("new", show(v), type(v), type(vector), type(vector.__init), fails(function() return vector.set end))
v.x = 1 v.y = 2.5 v.z = -3
say("fields", v.x, v.y, v.z, show(v))
v.x = 0.1
say("single precision", v.x == 0.1, string.format("%.12f", v.x))
say("unknown field", v.nothing)
v.note = "mine"
say("a field of its own", v.note, vector().note)

-- Methods return the vector they changed.
local r = v:set(1, 2, 3)
say("set", show(v), rawequal(r, v))
local w = vector():set(4, 5, 6)
say("set from a vector", show(vector():set(w)), show(w))
say("chained", show(vector():set(1, 1, 1):add(1):mul(3):sub(vector():set(1, 2, 3))))

-- The arithmetic's four forms.
say("add", show(vector():set(v):add(10)), show(vector():set(v):add(w)), show(vector():add(v, w)), show(vector():add(v, 0.5)))
say("sub", show(vector():set(v):sub(10)), show(vector():set(v):sub(w)), show(vector():sub(v, w)), show(vector():sub(v, 0.5)))
say("mul", show(vector():set(v):mul(10)), show(vector():set(v):mul(w)), show(vector():mul(v, w)), show(vector():mul(v, 0.5)))
say("div", show(vector():set(v):div(4)), show(vector():set(v):div(w)), show(vector():div(v, w)), show(vector():div(v, 0.5)))
say("the same vector as both", show(vector():set(v):add(v)), show(v:add(v)), show(v:sub(v, v)), show(v:set(1, 2, 3):mul(v, v)))
v:set(1, 2, 3)

-- The rest.
say("invert", show(vector():set(v):invert()), show(vector():invert(w)))
say("min max", show(vector():set(v):min(vector():set(0, 5, 2))), show(vector():min(v, w)), show(vector():set(v):max(vector():set(0, 5, 2))), show(vector():max(v, w)))
say("abs", show(vector():abs(vector():set(-1, 2, -3))))
say("similar", v:similar(vector():set(1.0005, 2, 3), 0.001), v:similar(w, 0.001))
say("lengths", v:square_magnitude(), string.format("%.6f", v:magnitude()), string.format("%.6f", vector():set(3, 0, 4):magnitude()))
say("set_length", show(vector():set(3, 0, 4):set_length(10)), show(vector():set_length(10)))
say("normalize", show(vector():set(3, 0, 4):normalize()), show(vector():normalize(w)), show(vector():normalize()), show(vector():set(0, 2, 0):normalize_safe()), show(vector():normalize_safe(w)))
local n = vector():set(0, 0, 5)
say("normalize_magnitude", n:normalize_magnitude(), show(n), vector():normalize_magnitude())
say("align", show(vector():set(0.2, -5, 1):align()), show(vector():set(3, 1, 2):align()), show(vector():set(0, 0, -1):align()))
say("clamp", show(vector():set(5, -5, 0.5):clamp(vector():set(1, 2, 3))), show(vector():set(5, -5, 0.5):clamp(vector():set(-1, -1, -1), vector():set(1, 1, 1))))
say("inertion", show(vector():set(v):inertion(w, 0.25)))
say("average", show(vector():set(v):average(w)), show(vector():average(v, w)))
say("lerp", show(vector():lerp(v, w, 0.25)))
say("mad", show(vector():set(v):mad(w, 2)), show(vector():mad(v, w, 2)), show(vector():set(v):mad(w, w)), show(vector():mad(v, w, w)))
say("dot cross", v:dotproduct(w), show(vector():crossproduct(v, w)), show(vector():crossproduct(vector():set(1, 0, 0), vector():set(0, 1, 0))))
say("distances", string.format("%.6f", v:distance_to(w)), v:distance_to_sqr(w), string.format("%.6f", v:distance_to_xz(w)))
say("heading pitch", string.format("%.6f", vector():set(1, 1, 1):getH()), string.format("%.6f", vector():set(1, 1, 1):getP()), vector():set(0, 0, 1):getH(),
    string.format("%.6f", vector():set(0, 1, 0):getP()), string.format("%.6f", vector():set(0, -1, 0):getP()), vector():getH())
say("setHP", show(vector():setHP(0.5, 0.25)), show(vector():setHP(0, 0)))
say("reflect slide", show(vector():reflect(vector():set(1, -1, 0), vector():set(0, 1, 0))), show(vector():slide(vector():set(1, -1, 0), vector():set(0, 1, 0))))

-- Wrong calls. X-Ray's luabind doesn't refuse them: a method with several forms that matches
-- none does nothing and returns nothing; one with a single form takes whatever it gets (a
-- number that isn't one is 0). An object that isn't one crashed the game, and a single-form
-- method given too few arguments could hang or corrupt it (vector():setHP() does): neither is
-- tried here, and the Rust engine does nothing in those cases.
local u = vector():set(1, 2, 3)
say("constructor with arguments", show(vector(1, 2, 3)))
say("no matching form", u:set("a"), u:add(), u:set(1, 2), u:mul(1, 2, 3, 4), select("#", u:set("a")), show(u))
say("not a vector as self", u.set({}, 1, 2, 3), u.add(5, 1))
u.x = "wide"
say("a field given text", u.x, show(u))
u.y = "7"
say("a field given a numeric string", u.y)
say("a number that isn't one", show(vector():set(3, 0, 4):set_length("long")), u:similar(u), show(vector():lerp(u, vector(), nil)))
say("no operators", fails(function() return tostring(v) end), fails(function() return v + w end), fails(function() return v == w end), v == v)

-- A script class built on it.
class "pv_point" (vector)
function pv_point:__init(x, y, z, name)
    super()
    self:set(x, y, z)
    self.name = name
end
function pv_point:describe() return self.name .. " at " .. show(self) end
function pv_point:magnitude() return -1 end
local p = pv_point(1, 2, 3, "camp")
say("script class on vector", p:describe(), p.x, show(p:add(1)), p:magnitude(), v.magnitude(p), type(p), type(pv_point.describe),
    fails(function() return pv_point.set end))
say("passed as a vector", show(vector():set(p)), show(vector():add(p, w)), v:distance_to_sqr(p))
class "pv_marked" (pv_point)
function pv_marked:__init(name) super(7, 8, 9, name) self.marked = true end
local m = pv_marked("stash")
say("two levels up", m:describe(), m.marked, show(vector():set(m)))

-- A script class that never makes its engine object.
class "pv_broken" (vector)
function pv_broken:__init() self.oops = true end
say("made without its base", fails(function() return pv_broken() end))

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
