-- game.CTime (X-Ray's xrTime): dates made and split, compared, added and subtracted, shown as the
-- PDA shows them. Run by the C++ engine and the Rust engine; the reports must be the same (see
-- luabind_classes.lua).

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
local CTime = game.CTime
local function parts(t) return table.concat({ t:get(0, 0, 0, 0, 0, 0, 0) }, " ") end

say("types", type(game), type(CTime), type(CTime()), type(game.time()), type(game.get_game_time()), type(game.time))
say("constants", CTime.DateToDay, CTime.DateToMonth, CTime.DateToYear, CTime.TimeToHours, CTime.TimeToMinutes, CTime.TimeToSeconds, CTime.TimeToMilisecs)

local t = CTime()
say("new", parts(t), t:dateToString(0), t:timeToString(3))
say("set returns", count(t:set(2012, 5, 1, 5, 30, 15, 250)), count(t:setHMS(1, 2, 3)), count(t:setHMSms(1, 2, 3, 4)))
t:set(2012, 5, 1, 5, 30, 15, 250)
say("set", parts(t))
say("date", t:dateToString(CTime.DateToDay), t:dateToString(CTime.DateToMonth), t:dateToString(CTime.DateToYear), t:dateToString(7))
say("time", t:timeToString(CTime.TimeToHours), t:timeToString(CTime.TimeToMinutes), t:timeToString(CTime.TimeToSeconds), t:timeToString(CTime.TimeToMilisecs), t:timeToString(9))
for _, date in ipairs({ { 2012, 2, 29, 23, 59, 59, 999 }, { 2011, 12, 31, 0, 0, 0, 1 }, { 2000, 3, 1, 12, 0, 0, 0 }, { 1900, 3, 1, 0, 0, 0, 0 }, { 2011, 2, 29, 0, 0, 0, 0 }, { 2012, 13, 1, 0, 0, 0, 0 },
    { 2012, 1, 32, 25, 61, 61, 1001 }, { 1, 1, 1, 0, 0, 0, 0 } }) do
    local d = CTime()
    d:set(unpack(date))
    say("date " .. table.concat(date, "."), parts(d))
end
local hms = CTime()
hms:setHMS(13, 7, 9)
say("setHMS", parts(hms), hms:timeToString(2))
hms:setHMSms(23, 59, 59, 999)
say("setHMSms", parts(hms), hms:timeToString(3))
hms:setHMS(30, 70, 80)
say("setHMS over", parts(hms))

-- Copies, comparisons, sums.
local a = CTime()
a:set(2012, 5, 1, 5, 30, 0, 0)
local b = CTime(a)
say("copy", parts(b), a == b, rawequal(a, b), a < b, a <= b, a > b, a >= b, a ~= b)
b:setHMS(1, 0, 0)
say("hour", parts(b), a == b, a < b, b < a, a <= b, b <= a, a > b, a >= b)
local sum = a + b
say("sum", parts(sum), parts(a), parts(b), type(sum))
local back = sum - b
say("difference", parts(back), back == a, parts(b - a), parts(a - a))
say("diffSec", a:diffSec(b), b:diffSec(a), sum:diffSec(a), a:diffSec(sum), a:diffSec(a))
local c = CTime(a)
say("add returns", count(c:add(b)), count(c:sub(b)))
c:add(b)
say("add", parts(c), c == sum)
c:sub(b)
c:sub(b)
say("sub", parts(c))
c:sub(sum)
say("sub below", parts(c))
local ms = CTime()
ms:setHMSms(0, 0, 1, 500)
say("ms", ms:diffSec(CTime()), CTime():diffSec(ms), parts(ms + ms))

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
