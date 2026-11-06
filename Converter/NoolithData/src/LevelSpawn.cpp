#include "NoolithData/LevelSpawn.h"
#include "NoolithData/Mesh.h"

#include <cmath>
#include <cstring>

namespace noolith
{
namespace
{
constexpr std::uint16_t M_SPAWN = 1;
constexpr std::uint16_t M_SPAWN_VERSION = 1 << 5;

template <typename Fn>
void ForEachChunk(const Bytes& data, Fn fn)
{
    std::size_t p = 0;
    while (p + 8 <= data.size())
    {
        std::uint32_t id, size;
        std::memcpy(&id, data.data() + p, 4);
        std::memcpy(&size, data.data() + p + 4, 4);
        p += 8;
        if (size > data.size() - p)
            break;
        if (!(id & 0x80000000u))
            fn(id, ByteReader(data.data() + p, size));
        p += size;
    }
}

// Printable zero-terminated strings of at least 3 characters.
std::vector<std::string> Strings(const std::uint8_t* p, std::size_t n)
{
    std::vector<std::string> out;
    std::size_t start = 0;
    for (std::size_t i = 0; i < n; ++i)
    {
        const std::uint8_t c = p[i];
        if (c == 0)
        {
            if (i - start >= 3)
                out.emplace_back(reinterpret_cast<const char*>(p + start), i - start);
            start = i + 1;
        }
        else if (c < 0x20 || c > 0x7E)
            start = i + 1;
    }
    return out;
}
} // namespace

std::array<float, 12> XrayMatrixToUnreal(const float m[16])
{
    // X-Ray rows i (0-2), j (4-6), k (8-10), c (12-14); Unreal rows X = perm(k), Y = perm(i), Z = perm(j)
    auto perm = [&](int o, float s) { return std::array<float, 3>{m[o + 2] * s, m[o] * s, m[o + 1] * s}; };
    const auto X = perm(8, 1), Y = perm(0, 1), Z = perm(4, 1), T = perm(12, 100.0f);
    return {X[0], X[1], X[2], Y[0], Y[1], Y[2], Z[0], Z[1], Z[2], T[0], T[1], T[2]};
}

std::array<float, 12> XrayAnglesToUnreal(const float angles[3], const float position[3])
{
    // Fmatrix::setXYZ(x, y, z) = setHPB(y, x, z) (utils/xrMiscMath/matrix.cpp)
    const float h = angles[1], p = angles[0], b = angles[2];
    const float sh = std::sin(h), ch = std::cos(h), sp = std::sin(p), cp = std::cos(p), sb = std::sin(b), cb = std::cos(b);
    const float cc = ch * cb, cs = ch * sb, sc = sh * cb, ss = sh * sb;
    const float m[16] = {
        cc - sp * ss, -cp * sb, sp * cs + sc, 0,
        sp * sc + cs, cp * cb, ss - sp * cc, 0,
        -cp * sh, sp, cp * ch, 0,
        position[0], position[1], position[2], 1,
    };
    return XrayMatrixToUnreal(m);
}

std::vector<SpawnObject> ReadLevelSpawn(const Bytes& data)
{
    std::vector<SpawnObject> out;
    ForEachChunk(data, [&](std::uint32_t, ByteReader r) {
        try
        {
            if (r.U16() != M_SPAWN)
                return;
            SpawnObject o;
            o.section = r.StringZ();
            o.name = r.StringZ();
            r.U8(); // game id
            r.U8(); // RP
            float pos[3];
            r.Read(pos, 12);
            r.Read(o.angles, 12);
            r.U16(); // respawn time
            o.id = r.U16();
            o.parent = r.U16();
            r.U16(); // phantom id
            const std::uint16_t flags = r.U16();
            if (flags & M_SPAWN_VERSION)
                o.version = r.U16();
            if (o.version == 0)
                return;
            const Vec3 P = ToUnreal(pos[0], pos[1], pos[2]);
            o.position[0] = P.x;
            o.position[1] = P.y;
            o.position[2] = P.z;
            o.transform = XrayAnglesToUnreal(o.angles, pos);
            // The strings in the rest are enough to find the model.
            if (!o.name.empty())
                o.strings.push_back(o.name);
            const auto rest = Strings(r.Pointer(), r.Remaining());
            o.strings.insert(o.strings.end(), rest.begin(), rest.end());

            // CSE_Abstract::Spawn_Read: game type, script version, client data, spawn id, then the
            // entity's state with its size (which counts the size itself).
            try
            {
                if (o.version > 120)
                    r.U16();
                if (o.version > 69)
                    r.U16();
                if (o.version > 70)
                    r.Skip(o.version > 93 ? r.U16() : r.U8());
                if (o.version > 79)
                    r.U16();
                if (o.version < 112)
                {
                    if (o.version > 82)
                        r.Skip(4); // spawn probability
                    if (o.version > 83)
                    {
                        r.Skip(4);      // spawn flags
                        r.StringZ();    // spawn control
                        r.Skip(4 + 16); // max spawn count, min and max spawn interval
                    }
                }
                const std::uint16_t size = r.U16();
                if (size >= 2 && size - 2u <= r.Remaining())
                    o.state.assign(r.Pointer(), r.Pointer() + (size - 2u));
            }
            catch (const std::exception&)
            {
                o.state.clear(); // an older layout: the strings still place it
            }
            out.push_back(std::move(o));
        }
        catch (const std::exception&)
        {
            // truncated packet: skip it
        }
    });
    return out;
}

std::vector<StaticParticle> ReadStaticParticles(const Bytes& data)
{
    // Level_load.cpp: optional chunk 0 holding a u32 version; then per chunk
    // [u16 game types if version > 0] stringZ effect, Fmatrix (4x4 floats, row-major).
    std::vector<StaticParticle> out;
    std::uint32_t version = 0;
    ForEachChunk(data, [&](std::uint32_t id, ByteReader r) {
        try
        {
            if (id == 0 && r.Size() == 4)
            {
                version = r.U32();
                return;
            }
            if (version > 0)
                r.U16();
            StaticParticle p;
            p.effect = r.StringZ();
            float m[16];
            r.Read(m, sizeof m);
            m[13] += 0.01f; // as the game does
            p.transform = XrayMatrixToUnreal(m);
            out.push_back(std::move(p));
        }
        catch (const std::exception&)
        {
        }
    });
    return out;
}
} // namespace noolith
