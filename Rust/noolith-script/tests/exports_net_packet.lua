-- net_packet (X-Ray's NET_Packet): everything written and read back, what a read past the end
-- gives, the chunks, seeking. Run by the C++ engine and the Rust engine; the reports must be the
-- same (see luabind_classes.lua).

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end
local function v3(v) return string.format("%.4f %.4f %.4f", v.x, v.y, v.z) end

say("types", type(net_packet), type(net_packet()))
local p = net_packet()
say("empty", p:w_tell(), p:r_tell(), p:r_elapsed(), p:r_eof())
say("returns", count(p:w_u8(1)), count(p:w_stringZ("a")), count(p:w_begin(7)), count(p:r_seek(0)), count(p:r_advance(1)))

p = net_packet()
p:w_begin(0x1234)
p:w_u8(200) p:w_u16(60000) p:w_s16(-1234) p:w_u32(4000000000) p:w_s32(-2000000000)
p:w_u64(1234567890123) p:w_s64(-9876543210) p:w_float(1.5) p:w_bool(true) p:w_bool(false)
p:w_vec3(vector():set(1.25, -2.5, 3.75))
p:w_stringZ("stalker") p:w_stringZ("") p:w_stringZ("два слова")
say("written", p:w_tell(), p:r_tell(), p:r_elapsed(), p:r_eof())
say("begin", p:r_u16())
say("ints", p:r_u8(), p:r_u16(), p:r_s16(), p:r_u32(), p:r_s32())
say("wide", p:r_u64(), p:r_s64(), p:r_float(), p:r_bool(), p:r_bool())
say("vector", v3(p:r_vec3()), p:r_tell())
say("strings", p:r_stringZ(), "[" .. p:r_stringZ() .. "]", p:r_stringZ() == "два слова", p:r_eof(), p:r_elapsed())
say("past the end", p:r_u8(), p:r_u32(), p:r_float(), p:r_bool(), "[" .. p:r_stringZ() .. "]", v3(p:r_vec3()), p:r_tell(), p:r_eof())

-- numbers cut to what they are written as
p = net_packet()
p:w_u8(258) p:w_u8(-1) p:w_u16(65537) p:w_s16(40000) p:w_u8(3.9) p:w_s32(2.5) p:w_u8("7") p:w_u8("x") p:w_u8(nil) p:w_bool(nil) p:w_bool(0) p:w_stringZ(12)
say("cut", p:r_u8(), p:r_u8(), p:r_u16(), p:r_s16(), p:r_u8(), p:r_s32(), p:r_u8(), p:r_u8(), p:r_u8(), p:r_bool(), p:r_bool(), p:r_stringZ(), p:r_eof())
p = net_packet()
p:w_u8(200)
say("signed", p:r_s8())

-- packed floats, angles, directions
p = net_packet()
p:w_float_q16(0.5, 0, 1) p:w_float_q16(-3, -10, 10) p:w_float_q16(20, -10, 10) p:w_float_q8(0.25, 0, 1) p:w_float_q8(5, 0, 1)
p:w_angle16(1) p:w_angle16(-1) p:w_angle16(7) p:w_angle8(3) p:w_angle8(-0.5)
say("packed size", p:w_tell())
say("q16", string.format("%.5f %.5f %.5f", p:r_float_q16(0, 1), p:r_float_q16(-10, 10), p:r_float_q16(-10, 10)))
say("q8", string.format("%.5f %.5f", p:r_float_q8(0, 1), p:r_float_q8(0, 1)))
say("angles", string.format("%.5f %.5f %.5f %.5f %.5f", p:r_angle16(), p:r_angle16(), p:r_angle16(), p:r_angle8(), p:r_angle8()))
p = net_packet()
p:w_dir(vector():set(1, 0, 0)) p:w_sdir(vector():set(3, 0, 4))
say("dir size", p:w_tell())
say("dir", v3(p:r_dir()), v3(p:r_sdir()), p:r_eof())

-- chunks
p = net_packet()
p:w_u8(9)
local at8 = p:w_chunk_open8(0)
p:w_u16(1) p:w_u16(2) p:w_u8(3)
p:w_chunk_close8(at8)
local at16 = p:w_chunk_open16(0)
p:w_stringZ("inside") p:w_u32(5)
p:w_chunk_close16(at16)
say("chunks", at8, at16, p:w_tell())
say("chunk sizes", p:r_u8(), p:r_u8(), p:r_u16(), p:r_u16(), p:r_u8(), p:r_u16(), p:r_stringZ(), p:r_u32(), p:r_eof())
p:w_chunk_close8(100) p:w_chunk_close16(100) p:w_chunk_close16(p:w_tell() - 1)
say("closing nothing", p:w_tell())

-- seeking
p:r_seek(1)
say("seek", p:r_tell(), p:r_u8(), p:r_elapsed())
p:r_seek(1000)
say("seek past", p:r_tell(), p:r_eof(), p:r_elapsed())
p:r_seek(0) p:r_advance(6)
say("advance", p:r_tell(), p:r_u16())
p:r_advance(1000)
say("advance past", p:r_tell(), p:r_eof())
p:r_seek(2)
say("after the end", p:r_u16(), p:r_tell())

-- a packet begun again is empty
p:w_begin(3)
say("begun again", p:w_tell(), p:r_tell(), p:r_u16(), p:r_eof())

-- a string stops at its zero
p = net_packet()
p:w_stringZ("ab\0cd")
say("zero inside", p:w_tell(), p:r_stringZ(), p:r_eof())

-- two packets are two packets
local a, b = net_packet(), net_packet()
a:w_u32(1) b:w_u8(2)
say("apart", a:w_tell(), b:w_tell(), a:r_u32(), b:r_u8())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
