-- ini_file as the scripts see it, on an ini made from text (create_ini_file): what each reader
-- gives, what a missing section or line does, lines read by number, lines written and removed.
-- Run by the C++ engine and the Rust engine; the reports must be the same (see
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

local ini = create_ini_file([[
[base]
kind = thing
weight = 1.5
[item]:base
name = "a quoted name"
half = "only one end
count = 42
negative = -7
big = 4000000000
ratio = 0.25
text_number = 12abc
on = true
yes = on
one = 1
off = false
odd = maybe
empty =
bare
spaced   =   a value with spaces   ; and a comment
[other]
list = a, b, c
]])
say("type", type(ini), type(ini_file), type(create_ini_file))
say("sections", ini:section_count(), ini:section_exist("item"), ini:section_exist("ITEM"), ini:section_exist("none"), ini:section_exist(nil))
say("lines", ini:line_count("item"), ini:line_count("base"), ini:line_count("none"), ini:line_exist("item", "count"), ini:line_exist("item", "kind"), ini:line_exist("item", "nothing"),
    ini:line_exist("none", "count"), ini:line_exist(nil, "count"), ini:line_exist("item", nil))
say("r_string", ini:r_string("item", "name"), ini:r_string("item", "kind"), ini:r_string("item", "count"), ini:r_string("item", "empty"), ini:r_string("item", "bare"), ini:r_string("item", "spaced"),
    ini:r_string("other", "list"))
say("r_string_wq", ini:r_string_wq("item", "name"), ini:r_string_wq("item", "half"), ini:r_string_wq("item", "kind"), ini:r_string_wq("item", "empty"), ini:r_string_wb("item", "name"))
say("r_bool", ini:r_bool("item", "on"), ini:r_bool("item", "yes"), ini:r_bool("item", "one"), ini:r_bool("item", "off"), ini:r_bool("item", "odd"), ini:r_bool("item", "empty"), ini:r_bool("item", "count"))
say("r_u32", ini:r_u32("item", "count"), ini:r_u32("item", "negative"), ini:r_u32("item", "ratio"), ini:r_u32("item", "text_number"), ini:r_u32("item", "kind"), ini:r_u32("item", "empty"))
say("r_s32", ini:r_s32("item", "count"), ini:r_s32("item", "negative"), ini:r_s32("item", "ratio"), ini:r_s32("item", "text_number"), ini:r_s32("item", "kind"))
say("r_float", ini:r_float("item", "ratio"), ini:r_float("item", "weight"), ini:r_float("item", "count"), ini:r_float("item", "text_number"), ini:r_float("item", "kind"),
    string.format("%.9f", ini:r_float("item", "negative") / 10))
-- (A whole number past 2^31 is not in this report: atoi's answer for one is the C library's, and
-- Windows', which the Rust keeps to, is not the one this report is recorded under.)
say("no section", fails(ini.r_string, ini, "none", "count"), fails(ini.r_bool, ini, "none", "count"), fails(ini.r_float, ini, nil, "count"))
say("no line", fails(ini.r_string, ini, "item", "nothing"), fails(ini.r_u32, ini, "item", nil), fails(ini.r_string_wq, ini, "other", "name"))

-- Lines by their number.
for i = 0, ini:line_count("other") do
    say("r_line other " .. i, ini:r_line("other", i, "", ""))
end
local names = {}
for i = 0, ini:line_count("item") - 1 do
    local ok, name, value = ini:r_line("item", i, "", "")
    names[#names + 1] = name .. "=" .. tostring(value)
end
say("r_line item", table.concat(names, ";"))
say("r_line past", ini:r_line("item", 99, "", ""))
say("r_line negative", ini:r_line("item", -1, "", ""))
say("r_line no section", fails(ini.r_line, ini, "none", 0, "", ""))

-- Writing and removing.
say("w_string", count(ini:w_string("other", "added", "new")), ini:r_string("other", "added"), ini:line_count("other"))
ini:w_string("other", "list", "changed")
ini:w_string("made", "first", "1")
say("written", ini:r_string("other", "list"), ini:section_exist("made"), ini:r_s32("made", "first"), ini:section_count())
say("remove_line", count(ini:remove_line("other", "added")), ini:line_exist("other", "added"), ini:line_count("other"), count(ini:remove_line("other", "never")), count(ini:remove_line("none", "x")))

-- Another ini is another ini.
local second = create_ini_file("[item]\ncount = 1\n")
say("second", second:r_s32("item", "count"), ini:r_s32("item", "count"), second:section_count())
local blank = create_ini_file("")
say("blank", blank:section_count(), blank:section_exist("item"), blank:line_count("item"))

local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = assert(io.open(path, "wb"))
    file:write(table.concat(out, "\n"), "\n")
    file:close()
end
return table.concat(out, "\n") .. "\n"
