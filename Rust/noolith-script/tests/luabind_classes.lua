-- What the games' scripts rely on from luabind's classes, written out as a report. The same
-- file is run by the C++ engine (real luabind) and by the Rust engine, and the two reports
-- must be the same: luabind_classes.expected is the C++ one. See Rust/parity-lua.sh.
--
-- The report is returned, and written to the file named by NOOLITH_LUA_REPORT if there is one.

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
-- An error's text without where it was raised (the chunk names differ between the engines).
local function fails(f, ...)
    local ok, e = pcall(f, ...)
    if ok then return "no error" end
    return (tostring(e):gsub("^[^\n]-:%d+: ", ""))
end

-- 1. A class, its constructor, methods and fields.
class "pc_animal"
function pc_animal:__init(name, legs)
    self.name = name
    self.legs = legs or 4
end
function pc_animal:describe() return self.name .. " has " .. self.legs .. " legs" end
function pc_animal:sound() return "..." end
local a = pc_animal("boar")
say("basic", a:describe(), a.name, a.legs, a.missing, type(a), type(pc_animal))
say("class is global", pc_animal ~= nil, _G.pc_animal == pc_animal)

-- 2. Deriving, super, three levels deep.
class "pc_dog" (pc_animal)
function pc_dog:__init(name) super(name, 4) self.kind = "dog" end
function pc_dog:sound() return "woof" end
class "pc_pseudodog" (pc_dog)
function pc_pseudodog:__init(name, psi)
    say("super inside a constructor", type(super))
    super(name)
    say("super after calling it", type(super))
    self.psi = psi
end
function pc_pseudodog:sound() return "psi " .. pc_dog.sound(self) end
local d = pc_dog("rex")
local p = pc_pseudodog("ghost", true)
say("derived", d:describe(), d:sound(), d.kind, p:describe(), p:sound(), p.kind, p.psi)
say("super after construction", type(super))

-- 3. Deriving copies the base's members then; later ones aren't seen by the derived class.
function pc_animal:late() return "late" end
say("member added to the base afterwards", type(a.late), type(d.late), type(pc_animal("x").late), type(pc_dog("y").late))

-- 4. __init and __finalize aren't inherited: a derived class without its own __init can't be made.
class "pc_cat" (pc_animal)
say("derived class without __init", fails(function() return pc_cat("tom") end))

-- 5. Class members read through the class.
pc_animal.count = 3
say("statics", pc_animal.count, type(pc_animal.describe), fails(function() return pc_dog.count end), type(pc_dog.describe))
say("missing static", fails(function() return pc_animal.nothing_here end))

-- 6. An object's fields are its own; the class's members are shared.
local b1, b2 = pc_animal("b1"), pc_animal("b2")
b1.legs = 6
b1.describe = function() return "changed" end
say("objects apart", b1.legs, b2.legs, b1:describe(), b2:describe(), pc_animal.describe ~= b1.describe)
pc_animal.shared = "s1"
say("class member seen by objects", b1.shared, b2.shared, a.shared)
b2.shared = "own"
pc_animal.shared = "s2"
say("class member changed", b1.shared, b2.shared)

-- 7. Operators go to members of that name.
class "pc_vec"
function pc_vec:__init(x, y) self.x = x self.y = y end
function pc_vec:__add(o) return pc_vec(self.x + o.x, self.y + o.y) end
function pc_vec:__sub(o) return pc_vec(self.x - o.x, self.y - o.y) end
function pc_vec:__mul(k) return pc_vec(self.x * k, self.y * k) end
function pc_vec:__eq(o) return self.x == o.x and self.y == o.y end
function pc_vec:__lt(o) return self.x < o.x end
function pc_vec:__le(o) return self.x <= o.x end
function pc_vec:__unm() return pc_vec(-self.x, -self.y) end
function pc_vec:__len() return 2 end
function pc_vec:__call(k) return self.x * k end
function pc_vec:__tostring() return "(" .. self.x .. "," .. self.y .. ")" end
function pc_vec:__concat(o) return tostring(self) .. "&" .. tostring(o) end
local v, w = pc_vec(1, 2), pc_vec(3, 5)
say("operators", tostring(v + w), tostring(w - v), tostring(v * 3), tostring(-v), #v, v(10), v == pc_vec(1, 2), v == w, v ~= w, v < w, v <= w, w < v)
say("concat", v .. w, v .. "text")
say("no such operator", fails(function() return tostring(a) end), fails(function() return a + a end), fails(function() return a == b1 end),
    fails(function() return a() end), fails(function() return #a end))
say("same object equals itself", a == a, rawequal(a, a))

-- 8. Properties.
class "pc_prop"
function pc_prop:__init() self.stored = 1 end
pc_prop.double = property(function(self) return self.stored * 2 end, function(self, value) self.stored = value / 2 end)
pc_prop.readonly = property(function(self) return "fixed" end)
local o = pc_prop()
local first = o.double
o.double = 10
say("property", first, o.double, o.stored, o.readonly, fails(function() o.readonly = 1 end))
say("property made wrongly", fails(property), fails(property, 1, 2, 3))

-- 9. What "class" refuses.
say("bad class name", fails(class), fails(class, 5), fails(class, "a", "b"), fails(class, {}))
say("bad base", fails(function() class "pc_bad" (5) end), fails(function() class "pc_bad2" ({}) end), fails(function() class "pc_bad3" ("pc_animal") end))

-- 10. A script's "this": the class goes into the namespace, not the globals.
local function in_namespace()
    local this = {}
    class "pc_in_namespace"
    return this
end
local ns = in_namespace()
say("namespace", type(ns.pc_in_namespace), type(rawget(_G, "pc_in_namespace")))
local function this_is_not_a_table()
    local this = 5
    class "pc_this_number"
    return this
end
this_is_not_a_table()
say("this that isn't a table", type(rawget(_G, "pc_this_number")))

-- 11. A class without __init.
class "pc_empty"
say("no constructor", fails(function() return pc_empty() end))

-- 12. __finalize when an object is collected.
local finalized = {}
class "pc_final"
function pc_final:__init(n) self.n = n end
function pc_final:__finalize() finalized[#finalized + 1] = self.n end
do
    local f1, f2 = pc_final(1), pc_final(2)
end
collectgarbage("collect")
collectgarbage("collect")
table.sort(finalized)
say("finalize", #finalized, finalized[1], finalized[2])

-- 13. Redefining a class of the same name makes a new one.
class "pc_twice"
function pc_twice:__init() self.v = 1 end
local old = pc_twice
class "pc_twice"
function pc_twice:__init() self.v = 2 end
say("class defined twice", old ~= pc_twice, old().v, pc_twice().v)

-- 14. A constructor that fails.
class "pc_fail"
function pc_fail:__init() error("constructor failed") end
say("failing constructor", fails(function() return pc_fail() end))

-- 15. Methods called with the wrong self, and objects as table keys.
say("method through the class", pc_animal.describe(a), fails(function() return pc_animal.describe({}) end))
local keyed = {}
keyed[a] = "a"
keyed[b1] = "b1"
say("objects as keys", keyed[a], keyed[b1], keyed[b2])

-- 16. Four levels and a base's own super chain.
class "pc_l1"
function pc_l1:__init(log) self.log = { "l1" } end
class "pc_l2" (pc_l1)
function pc_l2:__init() super() self.log[#self.log + 1] = "l2" end
class "pc_l3" (pc_l2)
function pc_l3:__init() super() self.log[#self.log + 1] = "l3" end
class "pc_l4" (pc_l3)
function pc_l4:__init() super() self.log[#self.log + 1] = "l4" end
say("constructor chain", table.concat(pc_l4().log, ","), table.concat(pc_l2().log, ","))

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
