#include "NoolithData/Animation.h"

#include "NoolithData/Chunks.h"
#include "NoolithData/Mesh.h"
#include "NoolithData/Ogf.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <map>
#include <stdexcept>

namespace noolith
{
namespace
{
constexpr std::uint32_t OGF_S_MOTIONS = 14;
constexpr std::uint32_t OGF_S_SMPARAMS = 15;

constexpr std::uint8_t flTKeyPresent = 1u << 0;
constexpr std::uint8_t flRKeyAbsent = 1u << 1;
constexpr std::uint8_t flTKey16IsBit = 1u << 2;

constexpr float kKeyQuantI = 1.0f / 32767.0f;

std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

void PutBytes(Bytes& out, const void* p, std::size_t n)
{
    const auto* b = static_cast<const std::uint8_t*>(p);
    out.insert(out.end(), b, b + n);
}
template <typename T>
void Put(Bytes& out, const T& v)
{
    PutBytes(out, &v, sizeof v);
}
void PutString(Bytes& out, const std::string& s)
{
    const std::uint16_t n = static_cast<std::uint16_t>(std::min<std::size_t>(s.size(), 65535));
    Put(out, n);
    PutBytes(out, s.data(), n);
}
} // namespace

std::array<float, 4> XrayQuatToUnreal(const float q[4])
{
    // Fmatrix::rotation(Fquaternion), then the shared X-Ray -> Unreal rotation conversion.
    const float x = q[0], y = q[1], z = q[2], w = q[3];
    const float len = std::sqrt(x * x + y * y + z * z + w * w);
    const float s = len > 1e-12f ? 1.0f / len : 1.0f;
    const float X = x * s, Y = y * s, Z = z * s, W = w * s;
    const float xx = X * X, yy = Y * Y, zz = Z * Z, xy = X * Y, xz = X * Z, yz = Y * Z, wx = W * X, wy = W * Y, wz = W * Z;
    const float rows[3][3] = {
        {1 - 2 * (yy + zz), 2 * (xy - wz), 2 * (xz + wy)},
        {2 * (xy + wz), 1 - 2 * (xx + zz), 2 * (yz - wx)},
        {2 * (xz - wy), 2 * (yz + wx), 1 - 2 * (xx + yy)},
    };
    return XrayRotationToUnrealQuat(rows);
}

AnimationSet ReadMotions(const Bytes& file)
{
    AnimationSet set;
    const ByteReader root(file);
    auto params = root.Chunk(OGF_S_SMPARAMS);
    auto motions = root.Chunk(OGF_S_MOTIONS);
    if (!params || !motions)
        return set;

    // Partitions: bone names with their track index in the motion data.
    const std::uint16_t version = params->U16();
    if (version > 4)
        throw std::runtime_error("unsupported motion parameter version " + std::to_string(version));
    const std::uint16_t partCount = params->U16();
    std::map<std::uint32_t, std::string> trackNames;
    for (std::uint16_t p = 0; p < partCount; ++p)
    {
        AnimationPart part;
        part.name = Lower(params->StringZ());
        const std::uint16_t boneCount = params->U16();
        for (std::uint16_t b = 0; b < boneCount; ++b)
        {
            const std::string bone = Lower(params->StringZ());
            const std::uint16_t track = static_cast<std::uint16_t>(params->U32()); // u16(MP->r_u32()) in motions_value::load
            trackNames[track] = bone;
            part.bones.push_back(bone);
        }
        set.parts.push_back(std::move(part));
    }
    set.tracks.resize(trackNames.empty() ? 0 : trackNames.rbegin()->first + 1);
    for (const auto& [index, name] : trackNames)
        set.tracks[index] = name;

    // Motion definitions (speed, blending, flags), matched to motions by name.
    struct Def
    {
        std::uint32_t flags;
        std::uint16_t partOrBone;
        float speed, power, accrue, falloff;
    };
    std::map<std::string, Def> defs;
    const std::uint16_t defCount = params->U16();
    for (std::uint16_t d = 0; d < defCount; ++d)
    {
        const std::string name = Lower(params->StringZ());
        Def def{};
        def.flags = params->U32();
        def.partOrBone = params->U16();
        params->U16(); // motion index
        def.speed = params->F32();
        def.power = params->F32();
        def.accrue = params->F32();
        def.falloff = params->F32();
        if (version >= 4)
        {
            const std::uint32_t marks = params->U32();
            for (std::uint32_t m = 0; m < marks; ++m)
            {
                params->LineString(); // mark name (CR/LF terminated)
                const std::uint32_t intervals = params->U32();
                params->Skip(static_cast<std::size_t>(intervals) * 8);
            }
        }
        defs[name] = def;
    }

    // Motions: chunk 0 = count, chunks 1..count = motions.
    ByteReader countChunk = motions->RequireChunk(0, "motion count");
    const std::uint32_t motionCount = countChunk.U32();
    if (motionCount >= 0x3FFF)
        throw std::runtime_error("too many motions");
    for (std::uint32_t m = 0; m < motionCount; ++m)
    {
        ByteReader r = motions->RequireChunk(m + 1, "motion");
        AnimationMotion motion;
        motion.name = Lower(r.StringZ());
        motion.frames = r.U32();
        if (const auto it = defs.find(motion.name); it != defs.end())
        {
            motion.flags = it->second.flags;
            motion.partOrBone = it->second.partOrBone;
            motion.speed = it->second.speed;
            motion.power = it->second.power;
            motion.accrue = it->second.accrue;
            motion.falloff = it->second.falloff;
        }
        motion.tracks.resize(set.tracks.size());
        for (AnimationTrack& track : motion.tracks)
        {
            const std::uint8_t flags = r.U8();
            const std::uint32_t rotKeys = (flags & flRKeyAbsent) ? 1 : motion.frames;
            if (!(flags & flRKeyAbsent))
                r.U32(); // crc
            r.NeedItems(rotKeys, 8); // CKeyQR
            track.rotations.reserve(rotKeys);
            for (std::uint32_t k = 0; k < rotKeys; ++k)
            {
                const float q[4] = {r.S16() * kKeyQuantI, r.S16() * kKeyQuantI, r.S16() * kKeyQuantI, r.S16() * kKeyQuantI};
                track.rotations.push_back(XrayQuatToUnreal(q));
            }
            if (flags & flTKeyPresent)
            {
                r.U32(); // crc
                r.NeedItems(motion.frames, (flags & flTKey16IsBit) ? 6 : 3); // CKeyQT16 / CKeyQT8
                std::vector<std::array<float, 3>> raw(motion.frames);
                for (auto& t : raw)
                    if (flags & flTKey16IsBit)
                        t = {static_cast<float>(r.S16()), static_cast<float>(r.S16()), static_cast<float>(r.S16())};
                    else
                        t = {static_cast<float>(static_cast<std::int8_t>(r.U8())), static_cast<float>(static_cast<std::int8_t>(r.U8())),
                            static_cast<float>(static_cast<std::int8_t>(r.U8()))};
                float size[3], init[3];
                r.Read(size, 12);
                r.Read(init, 12);
                track.translations.reserve(raw.size());
                for (const auto& t : raw)
                {
                    const Vec3 v = ToUnreal(t[0] * size[0] + init[0], t[1] * size[1] + init[1], t[2] * size[2] + init[2]);
                    track.translations.push_back({v.x, v.y, v.z});
                }
            }
            else
            {
                float init[3];
                r.Read(init, 12);
                const Vec3 v = ToUnreal(init[0], init[1], init[2]);
                track.translations.push_back({v.x, v.y, v.z});
            }
        }
        set.motions.push_back(std::move(motion));
    }
    return set;
}

Bytes WriteNanim(const AnimationSet& set)
{
    Bytes out;
    Put(out, kNanimMagic);
    Put(out, kNanimVersion);
    Put(out, kXrayAnimationFps);
    Put(out, static_cast<std::uint32_t>(set.tracks.size()));
    Put(out, static_cast<std::uint32_t>(set.motions.size()));
    for (const std::string& t : set.tracks)
        PutString(out, t);
    // Partitions (version 2): name and the tracks of their bones.
    Put(out, static_cast<std::uint32_t>(set.parts.size()));
    for (const AnimationPart& part : set.parts)
    {
        PutString(out, part.name);
        std::vector<std::uint32_t> tracks;
        for (const std::string& bone : part.bones)
            for (std::size_t t = 0; t < set.tracks.size(); ++t)
                if (set.tracks[t] == bone)
                {
                    tracks.push_back(static_cast<std::uint32_t>(t));
                    break;
                }
        Put(out, static_cast<std::uint32_t>(tracks.size()));
        PutBytes(out, tracks.data(), tracks.size() * sizeof(std::uint32_t));
    }
    for (const AnimationMotion& m : set.motions)
    {
        PutString(out, m.name);
        Put(out, m.frames);
        Put(out, m.flags);
        Put(out, m.speed);
        Put(out, m.power);
        Put(out, m.accrue);
        Put(out, m.falloff);
        Put(out, m.partOrBone);
        Put(out, static_cast<std::uint16_t>(0));
        for (const AnimationTrack& t : m.tracks)
        {
            Put(out, static_cast<std::uint32_t>(t.rotations.size()));
            PutBytes(out, t.rotations.data(), t.rotations.size() * sizeof(t.rotations[0]));
            Put(out, static_cast<std::uint32_t>(t.translations.size()));
            PutBytes(out, t.translations.data(), t.translations.size() * sizeof(t.translations[0]));
        }
    }
    return out;
}
} // namespace noolith
