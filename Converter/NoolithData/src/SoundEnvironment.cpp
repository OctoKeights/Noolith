#include "NoolithData/SoundEnvironment.h"
#include "NoolithData/Mesh.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <stdexcept>

namespace noolith
{
namespace
{
std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

float MbToGain(float mb) { return std::pow(10.0f, mb / 2000.0f); }

float Clamp(float v, float lo, float hi) { return std::min(hi, std::max(lo, v)); }
} // namespace

ReverbSettings ToReverb(const SoundEnvironment& e)
{
    ReverbSettings r;
    r.silent = e.room <= -9999.0f;
    // EAX environment size drives EFX density (size^3 / 16, capped at 1)
    r.density = Clamp(e.environmentSize * e.environmentSize * e.environmentSize / 16.0f, 0.0f, 1.0f);
    r.diffusion = Clamp(e.environmentDiffusion, 0.0f, 1.0f);
    r.gain = Clamp(MbToGain(e.room), 0.0f, 1.0f);
    r.gainHF = Clamp(MbToGain(e.roomHF), 0.0f, 1.0f);
    r.decayTime = Clamp(e.decayTime, 0.1f, 20.0f);
    r.decayHFRatio = Clamp(e.decayHFRatio, 0.1f, 2.0f);
    r.reflectionsGain = Clamp(MbToGain(e.reflections), 0.0f, 3.16f);
    r.reflectionsDelay = Clamp(e.reflectionsDelay, 0.0f, 0.3f);
    r.lateGain = Clamp(MbToGain(e.reverb), 0.0f, 10.0f);
    r.lateDelay = Clamp(e.reverbDelay, 0.0f, 0.1f);
    r.airAbsorptionGainHF = Clamp(MbToGain(e.airAbsorptionHF), 0.892f, 1.0f);
    r.roomRolloffFactor = Clamp(e.roomRolloffFactor, 0.0f, 10.0f);
    return r;
}

void SoundEnvironmentLibrary::Load(const Bytes& data)
{
    m_envs.clear();
    std::size_t p = 0;
    while (p + 8 <= data.size())
    {
        std::uint32_t id, size;
        std::memcpy(&id, data.data() + p, 4);
        std::memcpy(&size, data.data() + p + 4, 4);
        p += 8;
        if (size > data.size() - p)
            break;
        ByteReader r(data.data() + p, size);
        p += size;
        const std::uint32_t version = r.U32();
        if (version < 3)
            continue;
        SoundEnvironment e;
        e.name = r.StringZ();
        e.room = r.F32();
        e.roomHF = r.F32();
        e.roomRolloffFactor = r.F32();
        e.decayTime = r.F32();
        e.decayHFRatio = r.F32();
        e.reflections = r.F32();
        e.reflectionsDelay = r.F32();
        e.reverb = r.F32();
        e.reverbDelay = r.F32();
        e.environmentSize = r.F32();
        e.environmentDiffusion = r.F32();
        e.airAbsorptionHF = r.F32();
        m_envs.push_back(std::move(e));
    }
}

int SoundEnvironmentLibrary::IndexOf(const std::string& name) const
{
    const std::string key = Lower(name);
    for (std::size_t i = 0; i < m_envs.size(); ++i)
        if (Lower(m_envs[i].name) == key)
            return static_cast<int>(i);
    return -1;
}

void SoundEnvironmentGeometry::Load(const Bytes& data, const SoundEnvironmentLibrary& library)
{
    m_tris.clear();
    m_grid.clear();
    const ByteReader root(data);

    // Chunk 0: preset names (stringZ...), chunk 1: hdrCFORM + Fvector[] + TRI{u32 v[3], u32 dummy}[]
    std::vector<std::uint16_t> ids;
    ByteReader names = root.RequireChunk(0, "snd_env names");
    while (!names.AtEnd())
    {
        const std::string n = names.StringZ();
        const int index = library.IndexOf(n);
        ids.push_back(static_cast<std::uint16_t>(index < 0 ? 0 : index));
    }
    ByteReader geom = root.RequireChunk(1, "snd_env geometry");
    geom.U32(); // version
    const std::uint32_t vcount = geom.U32();
    const std::uint32_t fcount = geom.U32();
    geom.Skip(24); // bounding box
    geom.NeedItems(vcount, 12);
    std::vector<Vec3> verts(vcount);
    for (Vec3& v : verts)
    {
        float p[3];
        geom.Read(p, 12);
        v = ToUnreal(p[0], p[1], p[2]);
    }
    geom.NeedItems(fcount, 16); // CDB::TRI
    m_tris.reserve(fcount);
    for (std::uint32_t f = 0; f < fcount; ++f)
    {
        std::uint32_t t[4];
        geom.Read(t, 16);
        if (t[0] >= vcount || t[1] >= vcount || t[2] >= vcount)
            continue;
        Tri tri{};
        for (int k = 0; k < 3; ++k)
        {
            tri.v[k][0] = verts[t[k]].x;
            tri.v[k][1] = verts[t[k]].y;
            tri.v[k][2] = verts[t[k]].z;
        }
        const std::uint16_t front = static_cast<std::uint16_t>(t[3] & 0xFFFF), back = static_cast<std::uint16_t>(t[3] >> 16);
        tri.front = front < ids.size() ? ids[front] : 0;
        tri.back = back < ids.size() ? ids[back] : 0;
        tri.minX = std::min({tri.v[0][0], tri.v[1][0], tri.v[2][0]});
        tri.maxX = std::max({tri.v[0][0], tri.v[1][0], tri.v[2][0]});
        tri.minY = std::min({tri.v[0][1], tri.v[1][1], tri.v[2][1]});
        tri.maxY = std::max({tri.v[0][1], tri.v[1][1], tri.v[2][1]});
        m_tris.push_back(tri);
    }
    if (m_tris.empty())
        return;

    float maxX = m_tris[0].maxX, maxY = m_tris[0].maxY;
    m_minX = m_tris[0].minX;
    m_minY = m_tris[0].minY;
    for (const Tri& t : m_tris)
    {
        m_minX = std::min(m_minX, t.minX);
        m_minY = std::min(m_minY, t.minY);
        maxX = std::max(maxX, t.maxX);
        maxY = std::max(maxY, t.maxY);
    }
    m_sizeX = std::max(1, static_cast<int>((maxX - m_minX) / kCell) + 1);
    m_sizeY = std::max(1, static_cast<int>((maxY - m_minY) / kCell) + 1);
    m_grid.assign(static_cast<std::size_t>(m_sizeX) * m_sizeY, {});
    for (std::uint32_t i = 0; i < m_tris.size(); ++i)
    {
        const Tri& t = m_tris[i];
        const int x0 = static_cast<int>((t.minX - m_minX) / kCell), x1 = static_cast<int>((t.maxX - m_minX) / kCell);
        const int y0 = static_cast<int>((t.minY - m_minY) / kCell), y1 = static_cast<int>((t.maxY - m_minY) / kCell);
        for (int y = y0; y <= y1 && y < m_sizeY; ++y)
            for (int x = x0; x <= x1 && x < m_sizeX; ++x)
                m_grid[static_cast<std::size_t>(y) * m_sizeX + x].push_back(i);
    }
}

int SoundEnvironmentGeometry::Query(const float p[3]) const
{
    if (m_tris.empty())
        return -1;
    const int gx = static_cast<int>(std::floor((p[0] - m_minX) / kCell));
    const int gy = static_cast<int>(std::floor((p[1] - m_minY) / kCell));
    if (gx < 0 || gy < 0 || gx >= m_sizeX || gy >= m_sizeY)
        return -1;
    constexpr float kRange = 1000.0f * 100.0f; // X-Ray: 1000 m
    float bestDist = kRange;
    int best = -1;
    for (std::uint32_t i : m_grid[static_cast<std::size_t>(gy) * m_sizeX + gx])
    {
        const Tri& t = m_tris[i];
        if (p[0] < t.minX || p[0] > t.maxX || p[1] < t.minY || p[1] > t.maxY)
            continue;
        // Barycentric test in the XY plane, then the height of the triangle at p.
        const float* a = t.v[0];
        const float* b = t.v[1];
        const float* c = t.v[2];
        const float d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if (std::fabs(d) < 1e-6f)
            continue;
        const float u = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / d;
        const float v = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / d;
        const float w = 1.0f - u - v;
        if (u < 0 || v < 0 || w < 0)
            continue;
        const float z = u * a[2] + v * b[2] + w * c[2];
        const float dist = p[2] - z;
        if (dist < 0 || dist >= bestDist)
            continue;
        bestDist = dist;
        // The ray points down, so a face whose normal points up is seen from its front. This is
        // X-Ray's normal (v1 - v0) x (v2 - v0) up component, written with the Unreal axes
        // (X-Ray x, y, z = Unreal y, z, x).
        const float up = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        best = up > 0 ? t.front : t.back;
    }
    return best;
}
} // namespace noolith
