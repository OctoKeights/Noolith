-- The engine's own functions and the maths classes besides vector (vector2, Fbox, Frect, fcolor,
-- flags8, flags16, flags32). Run by the C++ engine and the Rust engine; the reports must be the
-- same (see luabind_classes.lua).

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

-- The engine's functions.
say("bits", bit_and(12, 10), bit_or(12, 10), bit_xor(12, 10), bit_not(0), bit_not(5), bit_and(-1, 255), bit_or(2.9, 1), bit_and("6", 3))
say("constants", editor(), user_name(), command_line() == "", app_ready(), IsGameTypeSingle(), type(time_global()))
say("nothing back", count(flush()), count(log("a line for the log")), count(log1("another")), count(prefetch("no_such_script_at_all")))
say("error_log", fails(error_log, "stop here"))

-- vector2
local v2 = vector2()
say("vector2 new", v2.x, v2.y, type(v2))
local r = v2:set(1.5, -2)
say("vector2 set", v2.x, v2.y, rawequal(r, v2))
local w2 = vector2():set(v2)
w2.x = 0.1
say("vector2 copy", w2.x == 0.1, string.format("%.9f", w2.x), w2.y, v2.x)
say("vector2 wrong", count(v2:set()), count(v2:set(1)), count(v2:set("a", "b")), count(v2:set(1, 2, 3)), v2.x, v2.y)

-- Frect
local rect = Frect()
say("Frect new", rect.x1, rect.y1, rect.x2, rect.y2)
local rr = rect:set(1, 2, 3, 4)
say("Frect set", rect.x1, rect.y1, rect.x2, rect.y2, rawequal(rr, rect))
rect.x2 = 10 rect.y1 = 7.5
say("Frect fields", rect.x1, rect.y1, rect.x2, rect.y2)
-- (A method with one form called with too few arguments is not in this report: X-Ray's luabind
-- calls it all the same and reads past the arguments, which here went on to damage the globals.)

-- Fbox
local box = Fbox()
say("Fbox new", box.min.x, box.max.z, type(box.min))
box.min = vector():set(1, 2, 3)
box.max = vector():set(4, 5, 6)
say("Fbox fields", box.min.x, box.min.y, box.min.z, box.max.x, box.max.y, box.max.z)

-- fcolor
local c = fcolor()
say("fcolor new", c.r, c.g, c.b, c.a)
local cr = c:set(0.25, 0.5, 0.75, 1)
say("fcolor set", c.r, c.g, c.b, c.a, rawequal(cr, c))
local d = fcolor():set(c)
d.a = 0
say("fcolor copy", d.r, d.g, d.b, d.a, c.a)
c:set(4286611584)
say("fcolor argb", string.format("%.6f %.6f %.6f %.6f", c.r, c.g, c.b, c.a))
c:set(255)
say("fcolor blue", c.r, c.g, c.b, c.a)
say("fcolor wrong", count(c:set()), count(c:set(1, 2)), count(c:set("x")), c.b)

-- The flags, in each width.
for _, name in ipairs({ "flags8", "flags16", "flags32" }) do
    local class = _G[name]
    local f = class()
    say(name .. " new", f:get(), type(f))
    say(name .. " one", f:one():get(), rawequal(f:one(), f), f:zero():get())
    f:assign(5)
    say(name .. " assign", f:get(), f:is(1), f:is(4), f:is(5), f:is(2), f:is(7), f:is_any(7), f:is_any(2), f:test(4), f:test(8))
    f:set(2, true)
    f:set(1, false)
    say(name .. " set", f:get(), f:set(8, 1):get(), f:set(8, nil):get())
    f:invert()
    say(name .. " invert", f:get())
    f:invert(3)
    say(name .. " invert mask", f:get())
    local g = class():assign(240)
    f:invert(g)
    say(name .. " invert other", f:get())
    f:assign(g)
    say(name .. " assign other", f:get(), f:equal(g), f:equal(class()), f:equal(class():assign(16), 16), f:equal(class():assign(16), 48))
    say(name .. " or", f:zero():get(), f["or"](f, 3):get(), f["or"](f, g, 1):get())
    say(name .. " and", f["and"](f, 16):get(), f["and"](f, g, 96):get())
    say(name .. " wide", f:assign(65535 * 65536 + 65535):get(), f:assign(256):get(), f:assign(65536):get(), f:assign(-1):get(), f:assign(3.9):get())
    say(name .. " wrong", count(f:assign()), count(f:assign("x")), count(f:invert("x")), count(f["or"](f)), count(f["or"](f, g)), count(f:equal()), count(f:equal(5)), f:get())
end

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
