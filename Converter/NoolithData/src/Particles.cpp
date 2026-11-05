#include "NoolithData/Particles.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace noolith
{
namespace
{
// psystem.h
enum : std::uint32_t
{
    PDPoint = 0, PDLine, PDTriangle, PDPlane, PDBox, PDSphere, PDCylinder, PDCone, PDBlob, PDDisc, PDRectangle,
};
enum : std::uint32_t
{
    PAAvoid = 0, PABounce, PACallActionList, PACopyVertexB, PADamping, PAExplosion, PAFollow, PAGravitate, PAGravity,
    PAJet, PAKillOld, PAMatchVelocity, PAMove, PAOrbitLine, PAOrbitPoint, PARandomAccel, PARandomDisplace,
    PARandomVelocity, PARestore, PASink, PASinkVelocity, PASource, PASpeedLimit, PATargetColor, PATargetSize,
    PATargetRotate, PATargetRotateD, PATargetVelocity, PATargetVelocityD, PAVortex, PATurbulence, PAScatter,
};
constexpr std::uint32_t ALLOW_ROTATE = 1u << 1;
constexpr std::uint32_t flSingleSize = 1u << 29;
constexpr std::uint32_t flVertexB_tracks = 1u << 31;
constexpr float P_MAXFLOAT = 1.0e16f;
constexpr float kStep = 0.033f; // PS::fDT_STEP
constexpr float kOneOverSqrt2Pi = 0.39894228f;

PVec operator+(PVec a, PVec b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
PVec operator-(PVec a, PVec b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
PVec operator*(PVec a, float s) { return {a.x * s, a.y * s, a.z * s}; }
PVec operator/(PVec a, float s) { return {a.x / s, a.y / s, a.z / s}; }
float Dot(PVec a, PVec b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
PVec Cross(PVec a, PVec b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
float Len2(PVec a) { return Dot(a, a); }
float Len(PVec a) { return std::sqrt(Len2(a)); }
PVec Norm(PVec a)
{
    const float l = Len(a);
    return l > 1e-12f ? a / l : PVec{};
}

// Fmatrix (row-vector): p' = p.x * i + p.y * j + p.z * k + c
PVec Tiny(const float m[16], PVec p)
{
    return {p.x * m[0] + p.y * m[4] + p.z * m[8] + m[12], p.x * m[1] + p.y * m[5] + p.z * m[9] + m[13],
        p.x * m[2] + p.y * m[6] + p.z * m[10] + m[14]};
}
PVec Dir(const float m[16], PVec p)
{
    return {p.x * m[0] + p.y * m[4] + p.z * m[8], p.x * m[1] + p.y * m[5] + p.z * m[9], p.x * m[2] + p.y * m[6] + p.z * m[10]};
}

// pDomain::transform
void TransformDomain(PDomain& out, const PDomain& in, const float m[16], bool dirOnly)
{
    float M[16];
    std::memcpy(M, m, sizeof M);
    if (dirOnly)
        M[12] = M[13] = M[14] = 0;
    out = in;
    switch (in.type)
    {
    case PDBox:
    {
        // Fbox::xform: the box of the transformed corners
        PVec mn{1e30f, 1e30f, 1e30f}, mx{-1e30f, -1e30f, -1e30f};
        for (int c = 0; c < 8; ++c)
        {
            const PVec p{(c & 1) ? in.p2.x : in.p1.x, (c & 2) ? in.p2.y : in.p1.y, (c & 4) ? in.p2.z : in.p1.z};
            const PVec t = Tiny(M, p);
            mn = {std::min(mn.x, t.x), std::min(mn.y, t.y), std::min(mn.z, t.z)};
            mx = {std::max(mx.x, t.x), std::max(mx.y, t.y), std::max(mx.z, t.z)};
        }
        out.p1 = mn;
        out.p2 = mx;
        break;
    }
    case PDPlane:
        out.p1 = Tiny(M, in.p1);
        out.p2 = Dir(M, in.p2);
        out.radius1 = -Dot(out.p1, out.p2);
        break;
    case PDSphere:
    case PDBlob:
    case PDPoint:
        out.p1 = Tiny(M, in.p1);
        break;
    case PDLine:
        out.p1 = Tiny(M, in.p1);
        out.p2 = Dir(M, in.p2);
        break;
    default: // cylinder, cone, rectangle, triangle, disc
        out.p1 = Tiny(M, in.p1);
        out.p2 = Dir(M, in.p2);
        out.u = Dir(M, in.u);
        out.v = Dir(M, in.v);
        break;
    }
}

PDomain ReadDomain(ByteReader& r)
{
    PDomain d;
    d.type = r.U32();
    r.Read(&d.p1, 12);
    r.Read(&d.p2, 12);
    r.Read(&d.u, 12);
    r.Read(&d.v, 12);
    d.radius1 = r.F32();
    d.radius2 = r.F32();
    d.radius1Sqr = r.F32();
    d.radius2Sqr = r.F32();
    return d;
}
PVec ReadVec(ByteReader& r)
{
    PVec v;
    r.Read(&v, 12);
    return v;
}

// particle_actions_collection_io.cpp. socTargetColor: Shadow of Chernobyl's PATargetColor has no time range.
bool ReadActions(ByteReader r, std::vector<PAction>& out, bool socTargetColor)
{
    out.clear();
    if (r.Size() == 0)
        return true;
    const std::uint32_t count = r.U32();
    if (count > 256)
        return false;
    for (std::uint32_t k = 0; k < count; ++k)
    {
        PAction a;
        a.type = r.U32();
        a.flags = r.U32();
        r.U32(); // type again
        switch (a.type)
        {
        case PAAvoid:
            a.domain[0] = ReadDomain(r);
            a.f[0] = r.F32(); a.f[1] = r.F32(); a.f[2] = r.F32();
            break;
        case PABounce:
            a.domain[0] = ReadDomain(r);
            a.f[0] = r.F32(); a.f[1] = r.F32(); a.f[2] = r.F32();
            break;
        case PACopyVertexB: a.u = r.U32(); break;
        case PADamping:
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32(); a.f[1] = r.F32();
            break;
        case PAExplosion:
            a.vec[0] = ReadVec(r);
            for (int i = 0; i < 5; ++i) a.f[i] = r.F32(); // velocity, magnitude, stdev, age, epsilon
            break;
        case PAFollow:
        case PAGravitate:
        case PAMatchVelocity:
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32(); // magnitude, epsilon, max radius
            break;
        case PAGravity: a.vec[0] = ReadVec(r); break;
        case PAJet:
            a.vec[0] = ReadVec(r);
            a.domain[0] = ReadDomain(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PAKillOld:
            a.f[0] = r.F32();
            a.u = r.U32();
            break;
        case PAMove: break;
        case PAOrbitLine:
            a.vec[0] = ReadVec(r);
            a.vec[1] = ReadVec(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PAOrbitPoint:
        case PAScatter:
            a.vec[0] = ReadVec(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PARandomAccel:
        case PARandomDisplace:
        case PARandomVelocity:
            a.domain[0] = ReadDomain(r);
            break;
        case PARestore: a.f[0] = r.F32(); break;
        case PASink:
        case PASinkVelocity:
            a.u = r.U32();
            a.domain[0] = ReadDomain(r);
            break;
        case PASource:
            for (int i = 0; i < 5; ++i) a.domain[i] = ReadDomain(r); // position, velocity, rot, size, colour
            for (int i = 0; i < 4; ++i) a.f[i] = r.F32();             // alpha, rate, age, age sigma
            a.vec[0] = ReadVec(r);                                     // parent velocity
            a.f[4] = r.F32();                                          // parent motion
            break;
        case PASpeedLimit: a.f[0] = r.F32(); a.f[1] = r.F32(); break;
        case PATargetColor:
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32(); // alpha
            a.f[1] = r.F32(); // scale
            a.f[2] = 0.0f;
            a.f[3] = 1.0f;
            if (!socTargetColor)
            {
                a.f[2] = r.F32(); // time from
                a.f[3] = r.F32(); // time to
            }
            break;
        case PATargetSize:
            a.vec[0] = ReadVec(r);
            a.vec[1] = ReadVec(r);
            break;
        case PATargetRotate:
        case PATargetRotateD:
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32();
            break;
        case PATargetVelocity:
        case PATargetVelocityD:
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32();
            break;
        case PAVortex:
            a.vec[0] = ReadVec(r);
            a.vec[1] = ReadVec(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PATurbulence:
            a.f[0] = r.F32();                                 // frequency
            a.u = r.U32();                                    // octaves
            a.f[1] = r.F32();                                 // magnitude
            a.f[2] = r.F32();                                 // epsilon
            a.vec[0] = ReadVec(r);                            // offset
            break;
        default:
            return false;
        }
        out.push_back(a);
    }
    return r.AtEnd();
}

std::string Key(std::string s)
{
    std::replace(s.begin(), s.end(), '/', '\\');
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

// Smooth value noise (stands in for X-Ray's Perlin fractalsum3; same role, not the same numbers).
float Hash(int x, int y, int z)
{
    std::uint32_t h = static_cast<std::uint32_t>(x) * 374761393u + static_cast<std::uint32_t>(y) * 668265263u +
        static_cast<std::uint32_t>(z) * 2147483647u;
    h = (h ^ (h >> 13)) * 1274126177u;
    return float(h & 0xFFFF) / 32767.5f - 1.0f;
}
float Noise3(float x, float y, float z)
{
    const int ix = static_cast<int>(std::floor(x)), iy = static_cast<int>(std::floor(y)), iz = static_cast<int>(std::floor(z));
    const float fx = x - ix, fy = y - iy, fz = z - iz;
    auto s = [](float t) { return t * t * (3 - 2 * t); };
    const float ux = s(fx), uy = s(fy), uz = s(fz);
    auto lerp = [](float a, float b, float t) { return a + (b - a) * t; };
    float c[2][2][2];
    for (int dz = 0; dz < 2; ++dz)
        for (int dy = 0; dy < 2; ++dy)
            for (int dx = 0; dx < 2; ++dx)
                c[dz][dy][dx] = Hash(ix + dx, iy + dy, iz + dz);
    return lerp(lerp(lerp(c[0][0][0], c[0][0][1], ux), lerp(c[0][1][0], c[0][1][1], ux), uy),
        lerp(lerp(c[1][0][0], c[1][0][1], ux), lerp(c[1][1][0], c[1][1][1], ux), uy), uz);
}
float FractalSum3(PVec p, float freq, int octaves)
{
    float sum = 0, scale = 1;
    p = p * freq;
    for (int i = 0; i < std::max(1, octaves); ++i)
    {
        sum += Noise3(p.x, p.y, p.z) * scale;
        p = p * 2.0f;
        scale *= 0.5f;
    }
    return sum;
}
} // namespace

// ---- Library -----------------------------------------------------------------------------------

void ParticleLibrary::Load(const Bytes& data)
{
    m_effects.clear();
    m_groups.clear();
    const ByteReader root(data);
    auto forEach = [](const ByteReader& r, auto fn) {
        std::size_t p = 0;
        while (p + 8 <= r.Size())
        {
            std::uint32_t id, size;
            std::memcpy(&id, r.Data() + p, 4);
            std::memcpy(&size, r.Data() + p + 4, 4);
            p += 8;
            if (size > r.Size() - p)
                break;
            fn(ByteReader(r.Data() + p, size));
            p += size;
        }
    };

    // PS_CHUNK_SECONDGEN (3): effects (CPEDef::Load)
    if (auto effects = root.Chunk(3))
    {
        forEach(*effects, [&](const ByteReader& c) {
            try
            {
                ParticleEffectDef e;
                if (auto v = c.Chunk(1); !v || v->U16() != 1)
                    return;
                e.name = Key(c.RequireChunk(2, "effect name").StringZ());
                e.maxParticles = c.RequireChunk(3, "effect data").U32();
                if (auto f = c.Chunk(5))
                    e.flags = f->U32();
                const ByteReader actions = c.RequireChunk(4, "action list");
                if (!ReadActions(actions, e.actions, false) && !ReadActions(actions, e.actions, true))
                    return;
                if (e.flags & ParticleEffectDef::Sprite)
                    if (auto s = c.Chunk(7))
                    {
                        e.shader = s->StringZ();
                        e.texture = s->StringZ();
                    }
                if (e.flags & ParticleEffectDef::Framed)
                    if (auto f = c.Chunk(6))
                    {
                        e.frameSize[0] = f->F32();
                        e.frameSize[1] = f->F32();
                        f->Skip(8); // reserved
                        e.frameDimX = std::max(1, static_cast<int>(f->U32()));
                        e.frameCount = std::max(1, static_cast<int>(f->U32()));
                        e.frameSpeed = f->F32();
                    }
                if (e.flags & ParticleEffectDef::TimeLimit)
                    if (auto t = c.Chunk(8))
                        e.timeLimit = t->F32();
                if (e.flags & ParticleEffectDef::VelocityScale)
                    if (auto v = c.Chunk(0x22))
                        v->Read(e.velocityScale, 12);
                e.maxParticles = std::min<std::uint32_t>(e.maxParticles, 4096);
                m_effects.push_back(std::move(e));
            }
            catch (const std::exception&)
            {
            }
        });
    }
    // PS_CHUNK_THIRDGEN (4): groups (CPGDef::Load)
    if (auto groups = root.Chunk(4))
    {
        forEach(*groups, [&](const ByteReader& c) {
            try
            {
                if (auto v = c.Chunk(1); !v || v->U16() != 3)
                    return;
                ParticleGroupDef g;
                g.name = Key(c.RequireChunk(2, "group name").StringZ());
                bool explicitLimit = false;
                if (auto t = c.Chunk(5))
                {
                    g.timeLimit = t->F32();
                    explicitLimit = g.timeLimit > 0.0f;
                }
                if (auto e = c.Chunk(4))
                {
                    const std::uint32_t n = e->U32();
                    for (std::uint32_t i = 0; i < n && i < 64; ++i)
                    {
                        ParticleGroupDef::Item item;
                        item.effect = Key(e->StringZ());
                        e->StringZ(); // on-play child
                        e->StringZ(); // on-birth child
                        e->StringZ(); // on-dead child
                        item.time0 = e->F32();
                        item.time1 = e->F32();
                        item.flags = e->U32();
                        if (!explicitLimit)
                            g.timeLimit = std::max(g.timeLimit, item.time1);
                        g.items.push_back(std::move(item));
                    }
                }
                m_groups.push_back(std::move(g));
            }
            catch (const std::exception&)
            {
            }
        });
    }
    std::sort(m_effects.begin(), m_effects.end(), [](const auto& a, const auto& b) { return a.name < b.name; });
    std::sort(m_groups.begin(), m_groups.end(), [](const auto& a, const auto& b) { return a.name < b.name; });
}

const ParticleEffectDef* ParticleLibrary::FindEffect(const std::string& name) const
{
    const std::string k = Key(name);
    auto it = std::lower_bound(m_effects.begin(), m_effects.end(), k, [](const auto& e, const std::string& n) { return e.name < n; });
    return it != m_effects.end() && it->name == k ? &*it : nullptr;
}

const ParticleGroupDef* ParticleLibrary::FindGroup(const std::string& name) const
{
    const std::string k = Key(name);
    auto it = std::lower_bound(m_groups.begin(), m_groups.end(), k, [](const auto& g, const std::string& n) { return g.name < n; });
    return it != m_groups.end() && it->name == k ? &*it : nullptr;
}

// ---- Emitter -----------------------------------------------------------------------------------

ParticleEmitter::ParticleEmitter(const ParticleEffectDef& def, std::uint32_t seed)
    : m_def(&def), m_actions(def.actions), m_rand(static_cast<std::int32_t>(seed | 1u))
{
    m_particles.reserve(std::min<std::uint32_t>(def.maxParticles, 512));
    const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    SetTransform(identity);
}

float ParticleEmitter::Rand()
{
    m_rand = m_rand * 214013 + 2531011;
    return float((m_rand >> 16) & 0x7fff) / 32767.0f;
}

float ParticleEmitter::NRand(float sigma)
{
    // PAPI::NRand
    if (sigma == 0)
        return 0;
    float y;
    int guard = 0;
    do
    {
        y = -std::log(std::max(Rand(), 1e-6f));
    } while (Rand() > std::exp(-(y - 1.0f) * (y - 1.0f) * 0.5f) && ++guard < 32);
    const float oneOverSigmaExp = 1.0f / 0.7975f;
    return (Rand() < 0.5f ? 1.0f : -1.0f) * y * sigma * oneOverSigmaExp;
}

void ParticleEmitter::Generate(const PDomain& d, PVec& pos)
{
    switch (d.type)
    {
    case PDPoint: pos = d.p1; break;
    case PDLine: pos = d.p1 + d.p2 * Rand(); break;
    case PDBox:
        pos.x = d.p1.x + (d.p2.x - d.p1.x) * Rand();
        pos.y = d.p1.y + (d.p2.y - d.p1.y) * Rand();
        pos.z = d.p1.z + (d.p2.z - d.p1.z) * Rand();
        break;
    case PDTriangle:
    {
        const float r1 = Rand(), r2 = Rand();
        pos = r1 + r2 < 1.0f ? d.p1 + d.u * r1 + d.v * r2 : d.p1 + d.u * (1.0f - r1) + d.v * (1.0f - r2);
        break;
    }
    case PDRectangle:
    {
        const float a = Rand(), b = Rand();
        pos = d.p1 + d.u * a + d.v * b;
        break;
    }
    case PDPlane: pos = d.p1; break;
    case PDSphere:
    {
        const float a = Rand(), b = Rand(), c = Rand();
        pos = Norm(PVec{a - 0.5f, b - 0.5f, c - 0.5f});
        pos = d.radius1 == d.radius2 ? d.p1 + pos * d.radius1 : d.p1 + pos * (d.radius2 + Rand() * (d.radius1 - d.radius2));
        break;
    }
    case PDCylinder:
    case PDCone:
    {
        const float dist = Rand();
        const float theta = Rand() * 2.0f * 3.14159265f;
        const float r = d.radius2 + Rand() * (d.radius1 - d.radius2);
        float x = r * std::cos(theta), y = r * std::sin(theta);
        if (d.type == PDCone)
        {
            x *= dist;
            y *= dist;
        }
        pos = d.p1 + d.p2 * dist + d.u * x + d.v * y;
        break;
    }
    case PDBlob:
        pos.x = d.p1.x + NRand(d.radius1);
        pos.y = d.p1.y + NRand(d.radius1);
        pos.z = d.p1.z + NRand(d.radius1);
        break;
    case PDDisc:
    {
        const float theta = Rand() * 2.0f * 3.14159265f;
        const float r = d.radius2 + Rand() * (d.radius1 - d.radius2);
        pos = d.p1 + d.u * (r * std::cos(theta)) + d.v * (r * std::sin(theta));
        break;
    }
    default: pos = PVec{}; break;
    }
}

bool ParticleEmitter::Within(const PDomain& d, const PVec& pos)
{
    switch (d.type)
    {
    case PDBox:
        return !(pos.x < d.p1.x || pos.x > d.p2.x || pos.y < d.p1.y || pos.y > d.p2.y || pos.z < d.p1.z || pos.z > d.p2.z);
    case PDPlane: return Dot(pos, d.p2) >= -d.radius1;
    case PDSphere:
    {
        const float r = Len2(pos - d.p1);
        return r <= d.radius1Sqr && r >= d.radius2Sqr;
    }
    case PDCylinder:
    case PDCone:
    {
        const PVec x = pos - d.p1;
        const float dist = Dot(d.p2, x) * d.radius2Sqr;
        if (dist < 0.0f || dist > 1.0f)
            return false;
        const float rSqr = Len2(x - d.p2 * dist);
        if (d.type == PDCone)
            return rSqr <= (dist * d.radius1) * (dist * d.radius1) && rSqr >= (dist * d.radius2) * (dist * d.radius2);
        return rSqr <= d.radius1Sqr && rSqr >= d.radius2 * d.radius2;
    }
    case PDBlob:
    {
        const float g = std::exp(Len2(pos - d.p1) * d.radius2Sqr) * d.radius2;
        return Rand() < g;
    }
    default: return false;
    }
}

void ParticleEmitter::SetTransform(const float m[16], const PVec& velocity)
{
    // CParticleManager::Transform: actions with ALLOW_ROTATE follow the full transform, the rest
    // only its translation.
    float t[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, m[12], m[13], m[14], 1};
    for (std::size_t i = 0; i < m_actions.size(); ++i)
    {
        const PAction& src = m_def->actions[i];
        PAction& a = m_actions[i];
        const float* M = (src.flags & ALLOW_ROTATE) ? m : t;
        switch (src.type)
        {
        case PASource:
            TransformDomain(a.domain[0], src.domain[0], M, false);
            TransformDomain(a.domain[1], src.domain[1], M, true);
            a.vec[0] = velocity * src.f[4]; // parent velocity x parent motion
            break;
        case PAExplosion:
        case PAScatter:
        case PAOrbitPoint: a.vec[0] = Tiny(M, src.vec[0]); break;
        case PAJet:
            a.vec[0] = Tiny(M, src.vec[0]);
            TransformDomain(a.domain[0], src.domain[0], M, true);
            break;
        case PAOrbitLine:
        case PAVortex:
            a.vec[0] = Tiny(M, src.vec[0]);
            a.vec[1] = Dir(M, src.vec[1]);
            break;
        case PARandomAccel:
        case PARandomDisplace:
        case PARandomVelocity:
        case PASinkVelocity: TransformDomain(a.domain[0], src.domain[0], M, true); break;
        case PASink:
        case PAAvoid:
        case PABounce: TransformDomain(a.domain[0], src.domain[0], M, false); break;
        case PATargetVelocity:
        case PATargetVelocityD: a.vec[0] = Dir(M, src.vec[0]); break;
        default: break;
        }
    }
}

void ParticleEmitter::Play()
{
    m_playing = true;
    m_silent = false;
    m_limit = m_def->timeLimit;
}

void ParticleEmitter::Stop(bool deferred)
{
    if (deferred)
        m_silent = true; // sources stop; the particles live out their lives
    else
    {
        m_particles.clear();
        m_playing = false;
    }
}

void ParticleEmitter::Add(const Particle& p)
{
    if (m_particles.size() >= m_def->maxParticles)
        return;
    Particle q = p;
    if (m_def->flags & ParticleEffectDef::RandomFrame)
        q.frame = std::floor(Rand() * m_def->frameCount * 0.9999f);
    if ((m_def->flags & ParticleEffectDef::Animated) && (m_def->flags & ParticleEffectDef::RandomPlayback) && Rand() < 0.5f)
        q.ccw = true;
    m_particles.push_back(q);
}

void ParticleEmitter::Update(float dt)
{
    if (!m_playing)
        return;
    m_mem += dt;
    int steps = static_cast<int>(m_mem / kStep);
    m_mem -= steps * kStep;
    steps = std::min(steps, 3);
    for (; steps > 0; --steps)
    {
        if ((m_def->flags & ParticleEffectDef::TimeLimit) && !m_silent)
        {
            m_limit -= kStep;
            if (m_limit < 0.0f)
            {
                m_limit = m_def->timeLimit;
                Stop(true);
            }
        }
        Step(kStep);
        if (m_silent && m_particles.empty())
        {
            m_playing = false;
            return;
        }
    }
}

void ParticleEmitter::Step(float dt)
{
    std::vector<Particle>& P = m_particles;
    // ParticleEffect::Remove: the last particle takes the removed one's place.
    auto remove = [&](std::size_t i) {
        P[i] = P.back();
        P.pop_back();
    };
    float tmMax = 1.0f;
    for (PAction& a : m_actions)
    {
        switch (a.type)
        {
        case PACopyVertexB:
            if (a.u)
                for (Particle& m : P)
                    m.posB = m.pos;
            break;
        case PADamping:
        {
            const PVec scale{1 - (1 - a.vec[0].x) * dt, 1 - (1 - a.vec[0].y) * dt, 1 - (1 - a.vec[0].z) * dt};
            for (Particle& m : P)
            {
                const float v = Len2(m.vel);
                if (v >= a.f[0] && v <= a.f[1])
                    m.vel = {m.vel.x * scale.x, m.vel.y * scale.y, m.vel.z * scale.z};
            }
            break;
        }
        case PAExplosion:
        {
            const float radius = a.f[0] * a.f[3], magdt = a.f[1] * dt;
            const float oneOverSigma = 1.0f / std::max(a.f[2], 1e-6f);
            const float inexp = -0.5f * oneOverSigma * oneOverSigma, outexp = kOneOverSqrt2Pi * oneOverSigma;
            for (Particle& m : P)
            {
                const PVec d = m.pos - a.vec[0];
                const float distSqr = Len2(d), dist = std::sqrt(distSqr);
                const float g = std::exp((radius - dist) * (radius - dist) * inexp) * outexp;
                m.vel = m.vel + d * (g * magdt / ((dist + 1e-4f) * (distSqr + a.f[4])));
            }
            a.f[3] += dt;
            break;
        }
        case PAFollow:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (std::size_t i = 0; i + 1 < P.size(); ++i)
            {
                const PVec to = P[i + 1].pos - P[i].pos;
                const float l = Len2(to);
                if (maxR >= P_MAXFLOAT || l < maxR)
                    P[i].vel = P[i].vel + to * (magdt / (std::sqrt(l) * (l + a.f[1]) + 1e-12f));
            }
            break;
        }
        case PAGravitate:
        case PAMatchVelocity:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (std::size_t i = 0; i < P.size(); ++i)
                for (std::size_t j = i + 1; j < P.size(); ++j)
                {
                    const PVec to = P[j].pos - P[i].pos;
                    const float l = Len2(to) + (a.type == PAGravitate ? 1e-6f : 0.0f);
                    if (maxR < P_MAXFLOAT && l >= maxR)
                        continue;
                    const PVec acc = a.type == PAGravitate ? to * (magdt / (std::sqrt(l) * (l + a.f[1])))
                                                           : P[j].vel * (magdt / (l + a.f[1]));
                    P[i].vel = P[i].vel + acc;
                    P[j].vel = P[j].vel - acc;
                }
            break;
        }
        case PAGravity:
            for (Particle& m : P)
                m.vel = m.vel + a.vec[0] * dt;
            break;
        case PAJet:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (Particle& m : P)
            {
                const float r = Len2(m.pos - a.vec[0]);
                if (maxR < P_MAXFLOAT && r >= maxR)
                    continue;
                PVec acc;
                Generate(a.domain[0], acc);
                m.vel = m.vel + acc * (magdt / (r + a.f[1]));
            }
            break;
        }
        case PAKillOld:
            tmMax = a.f[0];
            for (std::size_t i = P.size(); i-- > 0;)
                if (!((P[i].age < a.f[0]) ^ (a.u != 0)))
                    remove(i);
            break;
        case PAMove:
            for (Particle& m : P)
            {
                m.age += dt;
                m.posB = m.pos;
                m.pos = m.pos + m.vel * dt;
            }
            break;
        case PAOrbitLine:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (Particle& m : P)
            {
                const PVec f = m.pos - a.vec[0];
                const PVec into = a.vec[1] * Dot(f, a.vec[1]) - f;
                const float r = Len2(into);
                if (maxR >= P_MAXFLOAT || r < maxR)
                    m.vel = m.vel + into * (magdt / (std::sqrt(r) + (r + a.f[1])));
            }
            break;
        }
        case PAOrbitPoint:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (Particle& m : P)
            {
                const PVec d = a.vec[0] - m.pos;
                const float r = Len2(d);
                if (maxR >= P_MAXFLOAT || r < maxR)
                    m.vel = m.vel + d * (magdt / (std::sqrt(r) + (r + a.f[1])));
            }
            break;
        }
        case PAScatter:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (Particle& m : P)
            {
                const PVec d = m.pos - a.vec[0];
                const float r = Len2(d);
                if ((maxR < P_MAXFLOAT && r >= maxR) || r <= 0.0f)
                    continue;
                m.vel = m.vel + (d / std::sqrt(r)) * (magdt / (r + a.f[1]));
            }
            break;
        }
        case PARandomAccel:
            for (Particle& m : P)
            {
                PVec acc;
                Generate(a.domain[0], acc);
                m.vel = m.vel + acc * dt;
            }
            break;
        case PARandomDisplace:
            for (Particle& m : P)
            {
                PVec d;
                Generate(a.domain[0], d);
                m.pos = m.pos + d * dt;
            }
            break;
        case PARandomVelocity:
            for (Particle& m : P)
                Generate(a.domain[0], m.vel);
            break;
        case PARestore:
            if (a.f[0] <= 0)
                for (Particle& m : P)
                {
                    m.pos = m.posB;
                    m.vel = PVec{};
                }
            else
            {
                const float t = a.f[0];
                const float k2 = dt * 2.0f / (t * t), k3 = dt * dt * 3.0f / (t * t * t);
                for (Particle& m : P)
                {
                    float* v = &m.vel.x;
                    const float* p = &m.pos.x;
                    const float* b = &m.posB.x;
                    for (int c = 0; c < 3; ++c)
                        v[c] += (t * v[c] - 2 * b[c] + 2 * p[c]) * k3 + (-2 * t * v[c] + 3 * b[c] - 3 * p[c]) * k2;
                }
            }
            a.f[0] -= dt;
            break;
        case PASink:
            for (std::size_t i = P.size(); i-- > 0;)
                if (!(Within(a.domain[0], P[i].pos) ^ (a.u != 0)))
                    remove(i);
            break;
        case PASinkVelocity:
            for (std::size_t i = P.size(); i-- > 0;)
                if (!(Within(a.domain[0], P[i].vel) ^ (a.u != 0)))
                    remove(i);
            break;
        case PASource:
        {
            if (m_silent)
                break;
            const float rateF = a.f[1] * dt;
            int rate = static_cast<int>(std::floor(rateF));
            if (Rand() < rateF - float(rate))
                ++rate;
            rate = std::min<int>(rate, static_cast<int>(m_def->maxParticles) - static_cast<int>(P.size()));
            for (int i = 0; i < rate; ++i)
            {
                Particle p;
                Generate(a.domain[0], p.pos);
                Generate(a.domain[3], p.size);
                if (a.flags & flSingleSize)
                    p.size = {p.size.x, p.size.x, p.size.x};
                PVec rot;
                Generate(a.domain[2], rot);
                p.rot = rot.x;
                Generate(a.domain[1], p.vel);
                p.vel = p.vel + a.vec[0];
                PVec col;
                Generate(a.domain[4], col);
                p.color[0] = std::clamp(col.x, 0.0f, 1.0f);
                p.color[1] = std::clamp(col.y, 0.0f, 1.0f);
                p.color[2] = std::clamp(col.z, 0.0f, 1.0f);
                p.color[3] = std::clamp(a.f[0], 0.0f, 1.0f);
                p.age = a.f[2] + NRand(a.f[3]);
                p.posB = (a.flags & flVertexB_tracks) ? p.pos : PVec{};
                Add(p);
            }
            break;
        }
        case PASpeedLimit:
            for (Particle& m : P)
            {
                const float s = Len2(m.vel);
                if (s < a.f[0] * a.f[0] && s > 0)
                    m.vel = m.vel * (a.f[0] / std::sqrt(s));
                else if (s > a.f[1] * a.f[1])
                    m.vel = m.vel * (a.f[1] / std::sqrt(s));
            }
            break;
        case PATargetColor:
        {
            const float k = a.f[1] * dt;
            const float target[4] = {a.vec[0].x, a.vec[0].y, a.vec[0].z, a.f[0]};
            for (Particle& m : P)
            {
                if (m.age < a.f[2] * tmMax || m.age > a.f[3] * tmMax)
                    continue;
                for (int c = 0; c < 4; ++c)
                    m.color[c] = std::clamp(m.color[c] + (target[c] - m.color[c]) * k, 0.0f, 1.0f);
            }
            break;
        }
        case PATargetSize:
            for (Particle& m : P)
            {
                m.size.x += (a.vec[0].x - m.size.x) * a.vec[1].x * dt;
                m.size.y += (a.vec[0].y - m.size.y) * a.vec[1].y * dt;
                m.size.z += (a.vec[0].z - m.size.z) * a.vec[1].z * dt;
            }
            break;
        case PATargetRotate:
        case PATargetRotateD:
        {
            const float k = a.f[0] * dt, r = std::fabs(a.vec[0].x);
            for (Particle& m : P)
                m.rot += (r - std::fabs(m.rot)) * (m.rot >= 0.0f ? k : -k);
            break;
        }
        case PATargetVelocity:
        case PATargetVelocityD:
            for (Particle& m : P)
                m.vel = m.vel + (a.vec[0] - m.vel) * (a.f[0] * dt);
            break;
        case PAVortex:
        {
            const float magdt = a.f[0] * dt, maxR = a.f[2] * a.f[2];
            for (Particle& m : P)
            {
                PVec offset = m.pos - a.vec[0];
                const float rSqr = Len2(offset);
                if ((maxR < P_MAXFLOAT && rSqr > maxR) || rSqr <= 0.0f)
                    continue;
                const float r = std::sqrt(rSqr);
                const PVec n = offset / r;
                const PVec w = a.vec[1] * Dot(n, a.vec[1]);
                const PVec u = n - w;
                const PVec v = Cross(a.vec[1], u);
                const float theta = magdt / (rSqr + a.f[1]);
                offset = (u * std::cos(theta) + v * std::sin(theta) + w) * r;
                m.pos = offset + a.vec[0];
            }
            break;
        }
        case PATurbulence:
        {
            m_turbulenceAge += dt;
            const float freq = a.f[0], mag = a.f[1], eps = a.f[2];
            const int oct = static_cast<int>(a.u);
            for (Particle& m : P)
            {
                const PVec pv = m.pos + a.vec[0] * m_turbulenceAge;
                const float d = FractalSum3(pv, freq, oct);
                const PVec D{(FractalSum3({pv.x + eps, pv.y, pv.z}, freq, oct) - d) * mag,
                    (FractalSum3({pv.x, pv.y + eps, pv.z}, freq, oct) - d) * mag,
                    (FractalSum3({pv.x, pv.y, pv.z + eps}, freq, oct) - d) * mag};
                const float before = Len(m.vel);
                m.vel = m.vel + D;
                const float after = Len(m.vel);
                if (after > 1e-6f)
                    m.vel = m.vel * (before / after);
            }
            break;
        }
        default: // Avoid, Bounce: not simulated
            break;
        }
    }

    // CPEDef::ExecuteAnimate
    if (m_def->flags & (ParticleEffectDef::Framed | ParticleEffectDef::Animated))
    {
        const float speed = m_def->frameSpeed * dt;
        const float count = static_cast<float>(m_def->frameCount);
        for (Particle& m : P)
        {
            m.frame += m.ccw ? -speed : speed;
            if (m.frame > count)
                m.frame -= count;
            if (m.frame < 0.0f)
                m.frame += count;
        }
    }
}

void ParticleEmitter::FrameUV(const Particle& p, float out[4]) const
{
    if (!(m_def->flags & ParticleEffectDef::Framed))
    {
        out[0] = out[1] = 0;
        out[2] = out[3] = 1;
        return;
    }
    // SFrame::CalculateTC
    const int frame = std::clamp(static_cast<int>(std::floor(p.frame)), 0, m_def->frameCount - 1);
    out[0] = float(frame % m_def->frameDimX) * m_def->frameSize[0];
    out[1] = float(frame / m_def->frameDimX) * m_def->frameSize[1];
    out[2] = out[0] + m_def->frameSize[0];
    out[3] = out[1] + m_def->frameSize[1];
}

// ---- Player ------------------------------------------------------------------------------------

bool ParticlePlayer::Start(const ParticleLibrary& library, const std::string& name, bool loop, std::uint32_t seed)
{
    m_emitters.clear();
    m_started.clear();
    m_group = library.FindGroup(name);
    m_loop = loop;
    m_time = 0;
    m_stopping = false;
    if (m_group)
    {
        for (std::size_t i = 0; i < m_group->items.size(); ++i)
        {
            const ParticleEffectDef* def = library.FindEffect(m_group->items[i].effect);
            m_emitters.push_back(def && (m_group->items[i].flags & 4u) ? std::make_unique<ParticleEmitter>(*def, seed + 7919u * std::uint32_t(i)) : nullptr);
            m_started.push_back(false);
        }
    }
    else if (const ParticleEffectDef* def = library.FindEffect(name))
    {
        m_emitters.push_back(std::make_unique<ParticleEmitter>(*def, seed));
        m_emitters.back()->Play();
        m_started.push_back(true);
    }
    else
        return false;
    SetTransform(m_matrix);
    return true;
}

void ParticlePlayer::SetTransform(const float m[16])
{
    std::memcpy(m_matrix, m, sizeof m_matrix);
    for (auto& e : m_emitters)
        if (e)
            e->SetTransform(m_matrix);
}

void ParticlePlayer::Stop(bool deferred)
{
    m_stopping = true;
    for (auto& e : m_emitters)
        if (e)
            e->Stop(deferred);
}

bool ParticlePlayer::Alive() const
{
    for (const auto& e : m_emitters)
        if (e && e->Playing())
            return true;
    return m_group && !m_stopping; // a group runs until it's stopped (or its time limit passes)
}

void ParticlePlayer::Update(float dt)
{
    if (m_group)
    {
        // CParticleGroup::OnFrame: items start at time0 and stop at time1.
        const float ct = m_time;
        for (std::size_t i = 0; i < m_group->items.size(); ++i)
        {
            ParticleEmitter* e = m_emitters[i].get();
            if (!e)
                continue;
            const auto& item = m_group->items[i];
            if (e->Playing())
            {
                if (ct <= item.time1 && ct + dt >= item.time1)
                    e->Stop((item.flags & 1u) != 0);
            }
            else if (!m_stopping && !m_started[i] && ct <= item.time0 && ct + dt >= item.time0)
            {
                e->Play();
                m_started[i] = true;
            }
        }
        m_time += dt;
        if (m_group->timeLimit > 0.0f && m_time > m_group->timeLimit && !m_stopping)
            Stop(true);
    }
    for (auto& e : m_emitters)
        if (e)
            e->Update(dt);

    // Static effects loop: start over once everything has died down.
    if (m_loop && m_stopping && !Alive())
    {
        m_stopping = false;
        m_time = 0;
        std::fill(m_started.begin(), m_started.end(), false);
        if (!m_group)
            for (auto& e : m_emitters)
                if (e)
                    e->Play();
    }
    else if (m_loop && !m_group && !m_emitters.empty() && m_emitters[0] && !m_emitters[0]->Playing())
        m_emitters[0]->Play(); // a single time-limited effect: again
}
} // namespace noolith
