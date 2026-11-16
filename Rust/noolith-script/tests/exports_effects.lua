-- sound_object and particles_object: what the scripts set is kept and read back, with a host
-- that plays nothing (the harness's): nothing is playing, a sound has no length. Run by the C++
-- engine and the Rust engine; the reports must be the same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end
local function v3(v) return string.format("%.2f %.2f %.2f", v.x, v.y, v.z) end

say("types", type(sound_object), type(particles_object), sound_object.looped, sound_object.s2d, sound_object.s3d)

local s = sound_object("ambient\\wind")
say("new", s.volume, s.frequency, s.min_distance, s.max_distance, v3(s:get_position()), s:playing(), s:length())
s.volume = 0.5
s.frequency = 1.25
s.min_distance = 2
s.max_distance = 40
s:set_position(vector():set(1, 2, 3))
say("set", s.volume, s.frequency, s.min_distance, s.max_distance, v3(s:get_position()))
say("returns", count(s:play(nil)), count(s:play(nil, 1)), count(s:play(nil, 0, sound_object.looped)), count(s:stop()), count(s:stop_deffered()),
    count(s:attach_tail("ambient\\tail")), count(s:set_position(vector())), count(s:playing()), count(s:length()), count(s:get_position()))
s:play_at_pos(nil, vector():set(4, 5, 6))
say("played at", v3(s:get_position()), s:playing())
s:play_at_pos(nil, vector():set(7, 8, 9), 2, sound_object.s2d + sound_object.looped)
say("played at again", v3(s:get_position()), s:playing())
s:play_no_feedback(nil, sound_object.s3d, 0, vector():set(10, 11, 12), 0.7)
say("no feedback", v3(s:get_position()), s.volume, s:playing(), s:length())
s:attach_tail("")
s:attach_tail(nil)
local typed = sound_object("ambient\\wind", 4)
say("typed", typed.volume, typed:playing())

local p = particles_object("anomaly2\\teleport_out_00")
say("particles", p:playing(), p:looped())
say("particles returns", count(p:play()), count(p:play_at_pos(vector():set(1, 2, 3))), count(p:move_to(vector():set(4, 5, 6), vector())), count(p:stop()),
    count(p:stop_deffered()), count(p:load_path("some\\path")), count(p:start_path(true)), count(p:stop_path()), count(p:pause_path(false)), count(p:playing()), count(p:looped()))
say("particles after", p:playing(), p:looped())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
