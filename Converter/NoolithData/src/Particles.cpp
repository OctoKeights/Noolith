#include "NoolithData/Particles.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <limits>
#include <stdexcept>

// A port of OpenXRay (MIT, OpenXRay contributors): xrParticles/particle_actions_collection.cpp,
// particle_actions_collection_io.cpp, particle_core.cpp, particle_manager.cpp, particle_effect.cpp,
// noise.cpp; Layers/xrRender/ParticleEffect.cpp, ParticleEffectDef.cpp, ParticleGroup.cpp. The
// structure follows the original function by function so the two can be compared; the graphics
// card version (Shaders/NoolithParticles.usf) follows this file.

namespace noolith
{
namespace
{
constexpr float P_MAXFLOAT = 1.0e16f;
constexpr float EPS_S = 0.0000001f;
constexpr float EPS = 0.0000100f;
constexpr float ONEOVERSQRT2PI = 0.398942280401f; // 1 / sqrt(2 pi)
constexpr std::uint32_t uDT_STEP = 33;
constexpr float fDT_STEP = float(uDT_STEP) / 1000.f;
constexpr float PI = 3.14159265358979323846f;

PVec operator+(PVec a, PVec b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
PVec operator-(PVec a, PVec b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
PVec operator*(PVec a, float s) { return {a.x * s, a.y * s, a.z * s}; }
PVec operator/(PVec a, float s) // pVector::operator/: times the reciprocal
{
    const float invs = 1.0f / s;
    return {a.x * invs, a.y * invs, a.z * invs};
}
PVec Div(PVec a, float s) { return {a.x / s, a.y / s, a.z / s}; } // Fvector::div: true division
float Dot(PVec a, PVec b) { return a.x * b.x + a.y * b.y + a.z * b.z; } // pVector * pVector
PVec Cross(PVec a, PVec b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; } // ^
float Length2(PVec a) { return Dot(a, a); }
float Length(PVec a) { return std::sqrt(Length2(a)); }
PVec NormalizeSafe(PVec a) // _vector3::normalize_safe
{
    const float m = Length2(a);
    if (m > std::numeric_limits<float>::min())
        return a * std::sqrt(1.0f / m);
    return a;
}
PVec Normalize(PVec a) { return a * std::sqrt(1.0f / Length2(a)); }

// Fmatrix (row vectors): p' = p.x * i + p.y * j + p.z * k + c
PVec TransformTiny(const float m[16], PVec p)
{
    return {p.x * m[0] + p.y * m[4] + p.z * m[8] + m[12], p.x * m[1] + p.y * m[5] + p.z * m[9] + m[13],
        p.x * m[2] + p.y * m[6] + p.z * m[10] + m[14]};
}
PVec TransformDir(const float m[16], PVec p)
{
    return {p.x * m[0] + p.y * m[4] + p.z * m[8], p.x * m[1] + p.y * m[5] + p.z * m[9], p.x * m[2] + p.y * m[6] + p.z * m[10]};
}

// pDomain::transform
void TransformDomain(PDomain& out, const PDomain& in, const float m[16])
{
    out = in;
    switch (in.type)
    {
    case PDBox:
    {
        // Fbox::xform: the transformed min corner, grown by the three transformed edges
        const PVec edges[3] = {PVec{m[0], m[1], m[2]} * (in.p2.x - in.p1.x), PVec{m[4], m[5], m[6]} * (in.p2.y - in.p1.y),
            PVec{m[8], m[9], m[10]} * (in.p2.z - in.p1.z)};
        PVec mn = TransformTiny(m, in.p1), mx = mn;
        for (const PVec& e : edges)
        {
            (std::signbit(e.x) ? mn.x : mx.x) += e.x;
            (std::signbit(e.y) ? mn.y : mx.y) += e.y;
            (std::signbit(e.z) ? mn.z : mx.z) += e.z;
        }
        out.p1 = mn;
        out.p2 = mx;
        break;
    }
    case PDPlane:
        out.p1 = TransformTiny(m, in.p1);
        out.p2 = TransformDir(m, in.p2);
        out.radius1 = -Dot(out.p1, out.p2);
        break;
    case PDSphere:
    case PDBlob:
    case PDPoint: out.p1 = TransformTiny(m, in.p1); break;
    case PDLine:
        out.p1 = TransformTiny(m, in.p1);
        out.p2 = TransformDir(m, in.p2);
        break;
    case PDCylinder:
    case PDCone:
    case PDRectangle:
    case PDTriangle:
    case PDDisc:
        // (the plane's d in radius1 / radius1Sqr isn't recomputed, as in the game)
        out.p1 = TransformTiny(m, in.p1);
        out.p2 = TransformDir(m, in.p2);
        out.u = TransformDir(m, in.u);
        out.v = TransformDir(m, in.v);
        break;
    default: break;
    }
}
void TransformDomainDir(PDomain& out, const PDomain& in, const float m[16])
{
    float M[16];
    std::memcpy(M, m, sizeof M);
    M[12] = M[13] = M[14] = 0;
    TransformDomain(out, in, M);
}

// PAPI::NRand
float NRand(float sigma, ParticleRandom& r)
{
    if (sigma == 0)
        return 0;
    float y;
    int guard = 0; // (not in the game; reaching it is about as likely as 0.25^64)
    do
    {
        y = -std::log(r.F());
    } while (r.F() > std::exp(-((y - 1.0f) * (y - 1.0f)) * 0.5f) && ++guard < 64);
    if (r.I() & 0x1) // rand() & 1
        return y * sigma * (1.0f / 0.7975f);
    return -y * sigma * (1.0f / 0.7975f);
}

// pDomain::Generate
PVec Generate(const PDomain& d, ParticleRandom& r)
{
    PVec pos;
    switch (d.type)
    {
    case PDPoint: pos = d.p1; break;
    case PDLine: pos = d.p1 + d.p2 * r.F(); break;
    case PDBox:
        pos.x = d.p1.x + (d.p2.x - d.p1.x) * r.F();
        pos.y = d.p1.y + (d.p2.y - d.p1.y) * r.F();
        pos.z = d.p1.z + (d.p2.z - d.p1.z) * r.F();
        break;
    case PDTriangle:
    {
        const float r1 = r.F();
        const float r2 = r.F();
        if (r1 + r2 < 1.0f)
            pos = d.p1 + d.u * r1 + d.v * r2;
        else
            pos = d.p1 + d.u * (1.0f - r1) + d.v * (1.0f - r2);
        break;
    }
    case PDRectangle:
    {
        const float a = r.F();
        const float b = r.F();
        pos = d.p1 + d.u * a + d.v * b;
        break;
    }
    case PDPlane: pos = d.p1; break;
    case PDSphere:
    {
        // RandVec() = pVector(drand48(), drand48(), drand48()): arguments are evaluated right to left
        const float c = r.F();
        const float b = r.F();
        const float a = r.F();
        pos = NormalizeSafe(PVec{a - 0.5f, b - 0.5f, c - 0.5f});
        if (d.radius1 == d.radius2)
            pos = d.p1 + pos * d.radius1;
        else
            pos = d.p1 + pos * (d.radius2 + r.F() * (d.radius1 - d.radius2));
        break;
    }
    case PDCylinder:
    case PDCone:
    {
        const float dist = r.F();
        const float theta = r.F() * 2.0f * PI;
        const float rad = d.radius2 + r.F() * (d.radius1 - d.radius2);
        float x = rad * std::cos(theta);
        float y = rad * std::sin(theta);
        if (d.type == PDCone)
        {
            x *= dist;
            y *= dist;
        }
        pos = d.p1 + d.p2 * dist + d.u * x + d.v * y;
        break;
    }
    case PDBlob:
        pos.x = d.p1.x + NRand(d.radius1, r);
        pos.y = d.p1.y + NRand(d.radius1, r);
        pos.z = d.p1.z + NRand(d.radius1, r);
        break;
    case PDDisc:
    {
        const float theta = r.F() * 2.0f * PI;
        const float rad = d.radius2 + r.F() * (d.radius1 - d.radius2);
        const float x = rad * std::cos(theta);
        const float y = rad * std::sin(theta);
        pos = d.p1 + d.u * x + d.v * y;
        break;
    }
    default: pos = PVec{}; break;
    }
    return pos;
}

// pDomain::Within
bool Within(const PDomain& d, const PVec& pos, ParticleRandom& r)
{
    switch (d.type)
    {
    case PDBox: return !(pos.x < d.p1.x || pos.x > d.p2.x || pos.y < d.p1.y || pos.y > d.p2.y || pos.z < d.p1.z || pos.z > d.p2.z);
    case PDPlane: return Dot(pos, d.p2) >= -d.radius1;
    case PDSphere:
    {
        const float rSqr = Length2(pos - d.p1);
        return rSqr <= d.radius1Sqr && rSqr >= d.radius2Sqr;
    }
    case PDCylinder:
    case PDCone:
    {
        const PVec x = pos - d.p1;
        const float dist = Dot(d.p2, x) * d.radius2Sqr;
        if (dist < 0.0f || dist > 1.0f)
            return false;
        const PVec xrad = x - d.p2 * dist;
        const float rSqr = Length2(xrad);
        if (d.type == PDCone)
            return rSqr <= (dist * d.radius1) * (dist * d.radius1) && rSqr >= (dist * d.radius2) * (dist * d.radius2);
        return rSqr <= d.radius1Sqr && rSqr >= d.radius2 * d.radius2;
    }
    case PDBlob:
    {
        const PVec x = pos - d.p1;
        const float Gx = std::exp(Length2(x) * d.radius2Sqr) * d.radius2;
        return r.F() < Gx;
    }
    default: return false;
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
        case PAAvoid: // position; look_ahead, magnitude, epsilon
        case PABounce: // position; oneMinusFriction, resilience, cutoffSqr
            a.domain[0] = ReadDomain(r);
            a.f[0] = r.F32(); a.f[1] = r.F32(); a.f[2] = r.F32();
            break;
        case PACopyVertexB: a.u = r.U32(); break; // copy_pos
        case PADamping: // damping; vlowSqr, vhighSqr
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32(); a.f[1] = r.F32();
            break;
        case PAExplosion: // center; velocity, magnitude, stdev, age, epsilon
            a.vec[0] = ReadVec(r);
            for (int i = 0; i < 5; ++i) a.f[i] = r.F32();
            break;
        case PAFollow:
        case PAGravitate:
        case PAMatchVelocity: // magnitude, epsilon, max_radius
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PAGravity: a.vec[0] = ReadVec(r); break; // direction
        case PAJet: // center; acc; magnitude, epsilon, max_radius
            a.vec[0] = ReadVec(r);
            a.domain[0] = ReadDomain(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PAKillOld: // age_limit; kill_less_than
            a.f[0] = r.F32();
            a.u = r.U32();
            break;
        case PAMove: break;
        case PAOrbitLine: // p, axis; magnitude, epsilon, max_radius
        case PAVortex: // center, axis; magnitude, epsilon, max_radius
            a.vec[0] = ReadVec(r);
            a.vec[1] = ReadVec(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PAOrbitPoint:
        case PAScatter: // center; magnitude, epsilon, max_radius
            a.vec[0] = ReadVec(r);
            for (int i = 0; i < 3; ++i) a.f[i] = r.F32();
            break;
        case PARandomAccel:
        case PARandomDisplace:
        case PARandomVelocity: a.domain[0] = ReadDomain(r); break;
        case PARestore: a.f[0] = r.F32(); break; // time_left
        case PASink:
        case PASinkVelocity: // kill_inside; position / velocity
            a.u = r.U32();
            a.domain[0] = ReadDomain(r);
            break;
        case PASource:
            for (int i = 0; i < 5; ++i) a.domain[i] = ReadDomain(r); // position, velocity, rot, size, colour
            for (int i = 0; i < 4; ++i) a.f[i] = r.F32();             // alpha, particle_rate, age, age_sigma
            a.vec[0] = ReadVec(r);                                     // parent_vel
            a.f[4] = r.F32();                                          // parent_motion
            break;
        case PASpeedLimit: a.f[0] = r.F32(); a.f[1] = r.F32(); break; // min_speed, max_speed
        case PATargetColor: // color; alpha, scale, timeFrom, timeTo
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32();
            a.f[1] = r.F32();
            a.f[2] = 0.0f;
            a.f[3] = 1.0f;
            if (!socTargetColor)
            {
                a.f[2] = r.F32();
                a.f[3] = r.F32();
            }
            break;
        case PATargetSize: // size, scale
            a.vec[0] = ReadVec(r);
            a.vec[1] = ReadVec(r);
            break;
        case PATargetRotate:
        case PATargetRotateD: // rot; scale
        case PATargetVelocity:
        case PATargetVelocityD: // velocity; scale
            a.vec[0] = ReadVec(r);
            a.f[0] = r.F32();
            break;
        case PATurbulence: // frequency, octaves, magnitude, epsilon, offset; (age: f[3], runtime)
            a.f[0] = r.F32();
            a.u = r.U32();
            a.f[1] = r.F32();
            a.f[2] = r.F32();
            a.vec[0] = ReadVec(r);
            break;
        default: return false;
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

// ---- noise.cpp ---------------------------------------------------------------------------------

constexpr int B = 256;
struct NoiseTables
{
    int p[B + B + 2];
    float g[B + B + 2][3];
    NoiseTables()
    {
        // noise3Init, with MSVC's rand() after srand(1)
        std::uint32_t holdrand = 1;
        auto rnd = [&]() {
            holdrand = holdrand * 214013u + 2531011u;
            return static_cast<int>((holdrand >> 16) & 0x7fffu);
        };
        int i, j, k;
        float v[3], s;
        for (i = 0; i < B; i++)
        {
            do
            {
                for (j = 0; j < 3; j++)
                    v[j] = float((rnd() % (B + B)) - B) / B;
                s = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            } while (s > 1.0);
            s = std::sqrt(s);
            for (j = 0; j < 3; j++)
                g[i][j] = v[j] / s;
        }
        for (i = 0; i < B; i++)
            p[i] = i;
        for (i = B; i > 0; i -= 2)
        {
            const int r = rnd();
            k = p[i];
            p[i] = p[(j = r % B)];
            p[j] = k;
        }
        for (i = 0; i < B + 2; i++)
        {
            p[B + i] = p[i];
            for (j = 0; j < 3; j++)
                g[B + i][j] = g[i][j];
        }
    }
};
const NoiseTables& Noise()
{
    static const NoiseTables tables;
    return tables;
}
} // namespace

std::uint32_t ParticleHash(std::uint32_t x)
{
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

std::uint32_t ParticleChildSeed(std::uint32_t parentSeed, std::uint32_t step, std::uint32_t kind, std::uint32_t index)
{
    return ParticleHash(parentSeed ^ ParticleHash((0xC41D0000u + kind) ^ ParticleHash(step ^ ParticleHash(index + 0x51ED27u))));
}

std::uint32_t ParticleItemSeed(std::uint32_t seed, std::uint32_t item)
{
    return ParticleHash(seed + 7919u * (item + 1u));
}

const int* ParticleNoisePermutation() { return Noise().p; }
const float* ParticleNoiseGradients() { return &Noise().g[0][0]; }

float ParticleNoise3(const PVec& vecIn)
{
    const NoiseTables& T = Noise();
    const float vec[3] = {vecIn.x, vecIn.y, vecIn.z};
    int bx0, bx1, by0, by1, bz0, bz1, b00, b10, b01, b11;
    float rx0, rx1, ry0, ry1, rz0, rz1, sx, sy, sz, a, b, c, d, t, u, v;
    int i, j, tt;
    const float* q;
    auto setup = [&](int n, int& b0, int& b1, float& r0, float& r1) {
        t = vec[n] + 10000.f;
        tt = static_cast<int>(t); // _mm_cvtt_ss2si: truncation
        b0 = tt & (B - 1);
        b1 = (b0 + 1) & (B - 1);
        r0 = t - float(tt);
        r1 = r0 - 1.f;
    };
    setup(0, bx0, bx1, rx0, rx1);
    setup(1, by0, by1, ry0, ry1);
    setup(2, bz0, bz1, rz0, rz1);
    i = T.p[bx0];
    j = T.p[bx1];
    b00 = T.p[i + by0];
    b10 = T.p[j + by0];
    b01 = T.p[i + by1];
    b11 = T.p[j + by1];
    auto curve = [](float x) { return x * x * (3.f - 2.f * x); };
    auto lerp = [](float x, float lo, float hi) { return lo + x * (hi - lo); };
    auto at = [&](float rx, float ry, float rz) { return rx * q[0] + ry * q[1] + rz * q[2]; };
    sx = curve(rx0);
    sy = curve(ry0);
    sz = curve(rz0);
    q = T.g[b00 + bz0]; u = at(rx0, ry0, rz0);
    q = T.g[b10 + bz0]; v = at(rx1, ry0, rz0);
    a = lerp(sx, u, v);
    q = T.g[b01 + bz0]; u = at(rx0, ry1, rz0);
    q = T.g[b11 + bz0]; v = at(rx1, ry1, rz0);
    b = lerp(sx, u, v);
    c = lerp(sy, a, b);
    q = T.g[b00 + bz1]; u = at(rx0, ry0, rz1);
    q = T.g[b10 + bz1]; v = at(rx1, ry0, rz1);
    a = lerp(sx, u, v);
    q = T.g[b01 + bz1]; u = at(rx0, ry1, rz1);
    q = T.g[b11 + bz1]; v = at(rx1, ry1, rz1);
    b = lerp(sx, u, v);
    d = lerp(sy, a, b);
    return 1.5f * lerp(sz, c, d);
}

float ParticleFractalSum3(const PVec& v, float freq, int octaves)
{
    float sum = 0.0;
    const float boost = freq;
    PVec v_ = v * freq;
    for (int i = 0; i < octaves; i++)
    {
        sum += ParticleNoise3(v_) / freq;
        freq *= 2.059f;
        v_ = v * freq;
    }
    return sum * boost;
}

std::uint32_t ParticleColor(float a, float r, float g, float b)
{
    auto c = [](float x) { return static_cast<std::uint32_t>(std::clamp(static_cast<int>(std::floor(x * 255.f)), 0, 255)); };
    return (c(a) << 24) | (c(r) << 16) | (c(g) << 8) | c(b);
}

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
                // Call of Pripyat / Clear Sky layout first, then Shadow of Chernobyl's
                auto tryRead = [&](bool soc) {
                    try
                    {
                        return ReadActions(actions, e.actions, soc);
                    }
                    catch (const std::exception&)
                    {
                        return false;
                    }
                };
                if (!tryRead(false) && !tryRead(true))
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
                        e.frameDimX = static_cast<int>(f->U32());
                        e.frameCount = static_cast<int>(f->U32());
                        e.frameSpeed = f->F32();
                        if (e.frameDimX <= 0 || e.frameCount <= 0)
                            e.flags &= ~(ParticleEffectDef::Framed | ParticleEffectDef::Animated | ParticleEffectDef::RandomFrame);
                    }
                if (e.flags & ParticleEffectDef::TimeLimit)
                    if (auto t = c.Chunk(8))
                        e.timeLimit = t->F32();
                if (e.flags & ParticleEffectDef::Collision)
                    if (auto t = c.Chunk(0x21))
                    {
                        e.collideOneMinusFriction = t->F32();
                        e.collideResilience = t->F32();
                        e.collideSqrCutoff = t->F32();
                    }
                if (e.flags & ParticleEffectDef::VelocityScale)
                    if (auto v = c.Chunk(0x22))
                        v->Read(e.velocityScale, 12);
                if (e.flags & ParticleEffectDef::AlignToPath)
                    if (auto v = c.Chunk(0x25))
                        v->Read(e.apDefaultRotation, 12);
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
                if (auto f = c.Chunk(3); f && f->Size() >= 4)
                    g.flags = f->U32();
                bool explicitLimit = false;
                if (auto t = c.Chunk(5))
                {
                    g.timeLimit = t->F32();
                    explicitLimit = g.timeLimit > 0.0f;
                }
                if (auto e = c.Chunk(4))
                {
                    const std::uint32_t n = e->U32();
                    for (std::uint32_t i = 0; i < n && i < 256; ++i)
                    {
                        ParticleGroupDef::Item item;
                        item.effect = Key(e->StringZ());
                        item.onPlayChild = Key(e->StringZ());
                        item.onBirthChild = Key(e->StringZ());
                        item.onDeadChild = Key(e->StringZ());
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

// ---- Effect ------------------------------------------------------------------------------------

ParticleEffect::ParticleEffect(const ParticleEffectDef& def, std::uint32_t seed)
    : m_def(&def), m_actions(def.actions), m_seed(seed)
{
    m_particles.reserve(std::min<std::uint32_t>(def.maxParticles, 1024));
    // CParticleEffect::Compile
    if (def.flags & ParticleEffectDef::TimeLimit)
        m_elapsedLimit = def.timeLimit;
}

// CParticleManager::PlayEffect + CParticleEffect::Play
void ParticleEffect::Play()
{
    m_deferredStop = false;
    m_playing = true;
    for (PAction& a : m_actions)
    {
        switch (a.type)
        {
        case PASource: a.flags &= ~PAction::Silent; break;
        case PAExplosion: a.f[3] = 0.f; break; // age
        case PATurbulence: a.f[3] = 0.f; break; // age
        default: break;
        }
    }
}

// CParticleManager::StopEffect + CParticleEffect::Stop
void ParticleEffect::Stop(bool deferred)
{
    for (PAction& a : m_actions)
        if (a.type == PASource)
            a.flags |= PAction::Silent;
    if (!deferred)
        m_particles.clear();
    if (deferred)
        m_deferredStop = true;
    else
        m_playing = false;
}

// CParticleManager::Transform: actions with ALLOW_ROTATE take the full transform, the rest only its
// translation; each action's Transform() rebuilds its world copy from the stored (local) one.
void ParticleEffect::UpdateParent(const float full[16], const PVec& vel)
{
    const float mT[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, full[12], full[13], full[14], 1};
    for (std::size_t i = 0; i < m_actions.size(); ++i)
    {
        const PAction& L = m_def->actions[i];
        PAction& a = m_actions[i];
        const float* m = (a.flags & PAction::AllowRotate) ? full : mT;
        switch (a.type)
        {
        case PAAvoid:
        case PABounce:
        case PASink: TransformDomain(a.domain[0], L.domain[0], m); break;
        case PAExplosion:
        case PAOrbitPoint:
        case PAScatter: a.vec[0] = TransformTiny(m, L.vec[0]); break;
        case PAJet:
            a.vec[0] = TransformTiny(m, L.vec[0]);
            TransformDomainDir(a.domain[0], L.domain[0], m);
            break;
        case PAOrbitLine:
        case PAVortex:
            a.vec[0] = TransformTiny(m, L.vec[0]);
            a.vec[1] = TransformDir(m, L.vec[1]);
            break;
        case PARandomAccel:
        case PARandomDisplace:
        case PARandomVelocity:
        case PASinkVelocity: TransformDomainDir(a.domain[0], L.domain[0], m); break;
        case PASource:
            TransformDomain(a.domain[0], L.domain[0], m);
            TransformDomainDir(a.domain[1], L.domain[1], m);
            a.vec[0] = vel * a.f[4]; // parent_vel = vel * parent_motion
            break;
        case PATargetVelocity:
        case PATargetVelocityD: a.vec[0] = TransformDir(m, L.vec[0]); break;
        default: break;
        }
    }
}

// CParticleEffect::OnFrame
void ParticleEffect::OnFrame(std::uint32_t frameDT)
{
    if (!m_playing)
        return;
    m_memDT += frameDT;
    std::uint32_t stepCount = 0;
    if (m_memDT >= uDT_STEP)
    {
        stepCount = m_memDT / uDT_STEP;
        m_memDT = m_memDT % uDT_STEP;
        stepCount = std::min<std::uint32_t>(stepCount, 3);
    }
    for (; stepCount; stepCount--)
    {
        if (m_def->flags & ParticleEffectDef::TimeLimit)
        {
            if (!m_deferredStop)
            {
                m_elapsedLimit -= fDT_STEP;
                if (m_elapsedLimit < 0.f)
                {
                    m_elapsedLimit = m_def->timeLimit;
                    Stop(true);
                    break;
                }
            }
        }
        Update(fDT_STEP);
        if (m_def->flags & (ParticleEffectDef::Framed | ParticleEffectDef::Animated))
            Animate(fDT_STEP);
        if (m_def->flags & ParticleEffectDef::Collision)
            Collide(fDT_STEP);
        ++m_step;
        if (m_deferredStop && m_particles.empty())
        {
            m_playing = false;
            m_deferredStop = false;
            break;
        }
    }
}

// CParticleManager::Update
void ParticleEffect::Update(float dt)
{
    float killOldTime = 1.0f;
    for (std::size_t i = 0; i < m_actions.size(); ++i)
        Execute(static_cast<std::uint32_t>(i), m_actions[i], dt, killOldTime);
}

// ParticleEffect::Add (and the birth callbacks: OnEffectParticleBirth, then the group's)
void ParticleEffect::Add(const PVec& pos, const PVec& posB, const PVec& size, const PVec& rot, const PVec& vel,
    std::uint32_t color, float age, ParticleRandom& random)
{
    if (m_particles.size() >= m_def->maxParticles)
        return;
    Particle P;
    P.pos = pos;
    P.posB = posB;
    P.size = size;
    P.rot = rot.x;
    P.vel = vel;
    P.color = color;
    P.age = age;
    P.frame = 0;
    P.flags = 0;
    if (m_def->flags & ParticleEffectDef::RandomFrame)
        P.frame = static_cast<std::uint16_t>(static_cast<int>(std::floor(random.I(m_def->frameCount) * 255.f)));
    if ((m_def->flags & ParticleEffectDef::Animated) && (m_def->flags & ParticleEffectDef::RandomPlayback) && random.I(2))
        P.flags |= Particle::AnimateCCW;
    if (onBirth)
        onBirth(P, static_cast<std::uint32_t>(m_particles.size()));
    m_particles.push_back(P);
}

// ParticleEffect::Remove: the last particle takes the removed one's place
// ("не менять правило удаления !!! (dependence ParticleGroup)").
void ParticleEffect::Remove(std::uint32_t i)
{
    if (m_particles.empty())
        return;
    if (onDead)
        onDead(m_particles[i], i);
    m_particles[i] = m_particles.back();
    m_particles.pop_back();
}

// CPEDef::ExecuteAnimate
void ParticleEffect::Animate(float dt)
{
    const float speedFac = m_def->frameSpeed * dt;
    for (Particle& m : m_particles)
    {
        float f = (float(m.frame) / 255.f + ((m.flags & Particle::AnimateCCW) ? -1.f : 1.f) * speedFac);
        if (f > m_def->frameCount)
            f -= m_def->frameCount;
        if (f < 0.f)
            f += m_def->frameCount;
        m.frame = static_cast<std::uint16_t>(static_cast<int>(std::floor(f * 255.f)));
    }
}

// CPEDef::ExecuteCollision (static geometry only)
void ParticleEffect::Collide(float dt)
{
    if (!rayPick)
        return;
    for (int i = static_cast<int>(m_particles.size()) - 1; i >= 0; i--)
    {
        Particle& m = m_particles[i];
        bool pickNeeded;
        int pickCount = 0;
        do
        {
            pickNeeded = false;
            PVec dir = m.pos - m.posB;
            const float dist = Length(dir);
            if (dist >= EPS)
            {
                dir = Div(dir, dist);
                float range;
                PVec n;
                if (rayPick(m.posB, dir, dist, range, n))
                {
                    pickCount++;
                    if (m_def->flags & ParticleEffectDef::CollisionDel)
                        Remove(static_cast<std::uint32_t>(i));
                    else
                    {
                        const float nmag = Dot(m.vel, n);
                        const PVec vn = n * nmag;
                        const PVec vt = m.vel - vn;
                        if (Length2(vt) <= m_def->collideSqrCutoff)
                            m.vel = vt - vn * m_def->collideResilience;
                        else
                            m.vel = vt * m_def->collideOneMinusFriction - vn * m_def->collideResilience;
                        m.pos = m.posB + m.vel * dt;
                        pickNeeded = true;
                    }
                }
            }
            else
                m.pos = m.posB;
        } while (pickNeeded && pickCount < 2);
    }
}

void ParticleEffect::Execute(std::uint32_t index, PAction& a, float dt, float& tm_max)
{
    std::vector<Particle>& P = m_particles;
    const std::uint32_t count = static_cast<std::uint32_t>(P.size());
    auto rnd = [&](std::uint32_t i) { return ParticleRandom(m_seed, m_step, index, i); };
    switch (a.type)
    {
    case PAAvoid:
    {
        const PDomain& position = a.domain[0];
        const float look_ahead = a.f[0], magnitude = a.f[1], epsilon = a.f[2];
        const float magdt = magnitude * dt;
        switch (position.type)
        {
        case PDPlane:
            for (Particle& m : P)
            {
                const float dist = Dot(m.pos, position.p2) + position.radius1;
                if (look_ahead < P_MAXFLOAT && !(dist < look_ahead))
                    continue;
                const float vm = Length(m.vel);
                const PVec Vn = m.vel / vm;
                const PVec tmp = (position.p2 * (magdt / (dist * dist + epsilon))) + Vn;
                m.vel = tmp * (vm / Length(tmp));
            }
            break;
        case PDRectangle:
        case PDTriangle:
        {
            const PVec u = position.u, v = position.v;
            const PVec un = u / position.radius1Sqr;
            const PVec vn = v / position.radius2Sqr;
            const PVec fn = NormalizeSafe(v - u);
            const float wx = u.y * v.z - u.z * v.y;
            const float wy = u.z * v.x - u.x * v.z;
            const float wz = u.x * v.y - u.y * v.x;
            const float det = 1 / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy + v.z * wx * u.y + u.z * v.x * wy);
            const PVec s1 = PVec{(v.y * wz - v.z * wy), (v.z * wx - v.x * wz), (v.x * wy - v.y * wx)} * det;
            const PVec s2 = PVec{(u.y * wz - u.z * wy), (u.z * wx - u.x * wz), (u.x * wy - u.y * wx)} * -det;
            for (Particle& m : P)
            {
                const PVec pnext = m.pos + m.vel * dt * look_ahead;
                const float distold = Dot(m.pos, position.p2) + position.radius1;
                const float distnew = Dot(pnext, position.p2) + position.radius1;
                if (distold * distnew >= 0)
                    continue;
                const float nv = Dot(position.p2, m.vel);
                const float t = -distold / nv;
                const PVec phit = m.pos + m.vel * t;
                const PVec offset = phit - position.p1;
                const float upos = Dot(offset, s1);
                const float vpos = Dot(offset, s2);
                PVec S;
                if (position.type == PDRectangle)
                {
                    if (upos < 0 || vpos < 0 || upos > 1 || vpos > 1)
                        continue;
                    const PVec uofs = (un * Dot(un, offset)) - offset;
                    const float udistSqr = Length2(uofs);
                    const PVec vofs = (vn * Dot(vn, offset)) - offset;
                    const float vdistSqr = Length2(vofs);
                    const PVec foffset = (u + v) - offset;
                    const PVec fofs = (un * Dot(un, foffset)) - foffset;
                    const float fdistSqr = Length2(fofs);
                    const PVec gofs = (un * Dot(un, foffset)) - foffset; // (sic: un, as in the game)
                    const float gdistSqr = Length2(gofs);
                    if (udistSqr <= vdistSqr && udistSqr <= fdistSqr && udistSqr <= gdistSqr)
                        S = uofs;
                    else if (vdistSqr <= fdistSqr && vdistSqr <= gdistSqr)
                        S = vofs;
                    else if (fdistSqr <= gdistSqr)
                        S = fofs;
                    else
                        S = gofs;
                }
                else
                {
                    if (upos < 0 || vpos < 0 || (upos + vpos) > 1)
                        continue;
                    const PVec uofs = (un * Dot(un, offset)) - offset;
                    const float udistSqr = Length2(uofs);
                    const PVec vofs = (vn * Dot(vn, offset)) - offset;
                    const float vdistSqr = Length2(vofs);
                    const PVec foffset = offset - u;
                    const PVec fofs = (fn * Dot(fn, foffset)) - foffset;
                    const float fdistSqr = Length2(fofs);
                    if (udistSqr <= vdistSqr && udistSqr <= fdistSqr)
                        S = uofs;
                    else if (vdistSqr <= fdistSqr)
                        S = vofs;
                    else
                        S = fofs;
                }
                S = NormalizeSafe(S);
                const float vm = Length(m.vel);
                const PVec Vn = m.vel / vm;
                const PVec tmp = (S * (magdt / (t * t + epsilon))) + Vn;
                m.vel = tmp * (vm / Length(tmp));
            }
            break;
        }
        case PDDisc:
        {
            const float r1Sqr = position.radius1 * position.radius1;
            const float r2Sqr = position.radius2 * position.radius2;
            for (Particle& m : P)
            {
                const PVec pnext = m.pos + m.vel * dt * look_ahead;
                const float distold = Dot(m.pos, position.p2) + position.radius1Sqr;
                const float distnew = Dot(pnext, position.p2) + position.radius1Sqr;
                if (distold * distnew >= 0)
                    continue;
                const float nv = Dot(position.p2, m.vel);
                const float t = -distold / nv;
                const PVec phit = m.pos + m.vel * t;
                const PVec offset = phit - position.p1;
                const float rad = Length2(offset);
                if (rad > r1Sqr || rad < r2Sqr)
                    continue;
                const PVec S = NormalizeSafe(offset);
                const float vm = Length(m.vel);
                const PVec Vn = m.vel / vm;
                const PVec tmp = (S * (magdt / (t * t + epsilon))) + Vn;
                m.vel = tmp * (vm / Length(tmp));
            }
            break;
        }
        case PDSphere:
        {
            const float rSqr = position.radius1 * position.radius1;
            for (Particle& m : P)
            {
                const float vm = Length(m.vel);
                const PVec Vn = m.vel / vm;
                const PVec L = position.p1 - m.pos;
                const float v = Dot(L, Vn);
                const float disc = rSqr - Dot(L, L) + v * v;
                if (disc < 0)
                    continue;
                const float t = v - std::sqrt(disc);
                if (t < 0 || t > (vm * look_ahead))
                    continue;
                const PVec C = NormalizeSafe(Cross(Vn, L));
                const PVec S = Cross(Vn, C);
                const PVec tmp = (S * (magdt / (t * t + epsilon))) + Vn;
                m.vel = tmp * (vm / Length(tmp));
            }
            break;
        }
        default: break;
        }
        break;
    }
    case PABounce:
    {
        const PDomain& position = a.domain[0];
        const float oneMinusFriction = a.f[0], resilience = a.f[1], cutoffSqr = a.f[2];
        auto respond = [&](Particle& m, const PVec& vn) {
            const PVec vt = m.vel - vn;
            if (Length2(vt) <= cutoffSqr)
                m.vel = vt - vn * resilience;
            else
                m.vel = vt * oneMinusFriction - vn * resilience;
        };
        switch (position.type)
        {
        case PDTriangle:
        case PDRectangle:
        {
            const PVec u = position.u, v = position.v;
            const float wx = u.y * v.z - u.z * v.y;
            const float wy = u.z * v.x - u.x * v.z;
            const float wz = u.x * v.y - u.y * v.x;
            const float det = 1 / (wz * u.x * v.y - wz * u.y * v.x - u.z * wx * v.y - u.x * v.z * wy + v.z * wx * u.y + u.z * v.x * wy);
            const PVec s1 = PVec{(v.y * wz - v.z * wy), (v.z * wx - v.x * wz), (v.x * wy - v.y * wx)} * det;
            const PVec s2 = PVec{(u.y * wz - u.z * wy), (u.z * wx - u.x * wz), (u.x * wy - u.y * wx)} * -det;
            for (Particle& m : P)
            {
                const PVec pnext = m.pos + m.vel * dt;
                const float distold = Dot(m.pos, position.p2) + position.radius1;
                const float distnew = Dot(pnext, position.p2) + position.radius1;
                if (distold * distnew >= 0)
                    continue;
                const float nv = Dot(position.p2, m.vel);
                const float t = -distold / nv;
                const PVec phit = m.pos + m.vel * t;
                const PVec offset = phit - position.p1;
                const float upos = Dot(offset, s1);
                const float vpos = Dot(offset, s2);
                if (position.type == PDTriangle ? (upos < 0 || vpos < 0 || (upos + vpos) > 1) : (upos < 0 || upos > 1 || vpos < 0 || vpos > 1))
                    continue;
                const float nmag = position.type == PDTriangle ? nv : Dot(m.vel, position.p2);
                respond(m, position.p2 * nmag);
            }
            break;
        }
        case PDDisc:
        {
            const float r1Sqr = position.radius1 * position.radius1;
            const float r2Sqr = position.radius2 * position.radius2;
            for (Particle& m : P)
            {
                const PVec pnext = m.pos + m.vel * dt;
                const float distold = Dot(m.pos, position.p2) + position.radius1Sqr;
                const float distnew = Dot(pnext, position.p2) + position.radius1Sqr;
                if (distold * distnew >= 0)
                    continue;
                const float nv = Dot(position.p2, m.vel);
                const float t = -distold / nv;
                const PVec phit = m.pos + m.vel * t;
                const PVec offset = phit - position.p1;
                const float rad = Length2(offset);
                if (rad > r1Sqr || rad < r2Sqr)
                    continue;
                respond(m, position.p2 * nv);
            }
            break;
        }
        case PDPlane:
            for (Particle& m : P)
            {
                const PVec pnext = m.pos + m.vel * dt;
                const float distold = Dot(m.pos, position.p2) + position.radius1;
                const float distnew = Dot(pnext, position.p2) + position.radius1;
                if (distold * distnew >= 0)
                    continue;
                const float nmag = Dot(m.vel, position.p2);
                respond(m, position.p2 * nmag);
            }
            break;
        case PDSphere:
        {
            for (std::uint32_t i = 0; i < count; ++i)
            {
                Particle& m = P[i];
                ParticleRandom r = rnd(i); // Within() of a sphere draws nothing; kept for symmetry
                const PVec pnext = m.pos + m.vel * dt;
                if (Within(position, pnext, r))
                {
                    const bool pinside = Within(position, m.pos, r);
                    const PVec n = NormalizeSafe(m.pos - position.p1);
                    const float nmag = Dot(m.vel, n);
                    const PVec vn = n * nmag;
                    const PVec vt = m.vel - vn;
                    if (pinside)
                    {
                        if (nmag < 0)
                            m.vel = vt - vn;
                    }
                    else if (Length2(vt) <= cutoffSqr)
                        m.vel = vt - vn * resilience;
                    else
                        m.vel = vt * oneMinusFriction - vn * resilience;
                }
            }
            break;
        }
        default: break;
        }
        break;
    }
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
            const float vSqr = Length2(m.vel);
            if (vSqr >= a.f[0] && vSqr <= a.f[1])
            {
                m.vel.x *= scale.x;
                m.vel.y *= scale.y;
                m.vel.z *= scale.z;
            }
        }
        break;
    }
    case PAExplosion:
    {
        const float radius = a.f[0] * a.f[3]; // velocity * age
        const float magdt = a.f[1] * dt;
        const float oneOverSigma = 1.0f / a.f[2];
        const float inexp = -0.5f * (oneOverSigma * oneOverSigma);
        const float outexp = ONEOVERSQRT2PI * oneOverSigma;
        for (Particle& m : P)
        {
            const PVec dir = m.pos - a.vec[0];
            const float distSqr = Length2(dir);
            const float dist = std::sqrt(distSqr);
            const float DistFromWaveSqr = (radius - dist) * (radius - dist);
            const float Gd = std::exp(DistFromWaveSqr * inexp) * outexp;
            m.vel = m.vel + dir * (Gd * magdt / ((dist + EPS) * (distSqr + a.f[4])));
        }
        a.f[3] += dt;
        break;
    }
    case PAFollow:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (std::uint32_t i = 0; i + 1 < count; i++) // (p_count - 1 is unsigned in the game: 0 particles would wrap)
        {
            Particle& m = P[i];
            const PVec tohim = P[i + 1].pos - m.pos;
            const float tohimlenSqr = Length2(tohim);
            if (max_radiusSqr < P_MAXFLOAT && !(tohimlenSqr < max_radiusSqr))
                continue;
            m.vel = m.vel + tohim * (magdt / (std::sqrt(tohimlenSqr) * (tohimlenSqr + epsilon)));
        }
        break;
    }
    case PAGravitate:
    case PAMatchVelocity:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (std::uint32_t i = 0; i < count; i++)
        {
            Particle& m = P[i];
            for (std::uint32_t j = i + 1; j < count; j++)
            {
                Particle& mj = P[j];
                const PVec tohim = mj.pos - m.pos;
                float tohimlenSqr = Length2(tohim);
                if (a.type == PAGravitate)
                    tohimlenSqr += EPS_S;
                if (max_radiusSqr < P_MAXFLOAT && !(tohimlenSqr < max_radiusSqr))
                    continue;
                const PVec acc = a.type == PAGravitate ? tohim * (magdt / (std::sqrt(tohimlenSqr) * (tohimlenSqr + epsilon)))
                                                       : mj.vel * (magdt / (tohimlenSqr + epsilon));
                m.vel = m.vel + acc;
                mj.vel = mj.vel - acc;
            }
        }
        break;
    }
    case PAGravity:
    {
        const PVec ddir = a.vec[0] * dt;
        for (Particle& m : P)
            m.vel = m.vel + ddir;
        break;
    }
    case PAJet:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (std::uint32_t i = 0; i < count; i++)
        {
            Particle& m = P[i];
            const PVec dir = m.pos - a.vec[0];
            const float rSqr = Length2(dir);
            if (max_radiusSqr < P_MAXFLOAT && !(rSqr < max_radiusSqr))
                continue;
            ParticleRandom r = rnd(i);
            const PVec accel = Generate(a.domain[0], r);
            m.vel = m.vel + accel * (magdt / (rSqr + epsilon));
        }
        break;
    }
    case PAKillOld:
        tm_max = a.f[0];
        for (int i = static_cast<int>(count) - 1; i >= 0; i--)
            if (!((P[i].age < a.f[0]) ^ (a.u != 0)))
                Remove(static_cast<std::uint32_t>(i));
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
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (Particle& m : P)
        {
            const PVec f = m.pos - a.vec[0];
            const PVec w = a.vec[1] * Dot(f, a.vec[1]);
            const PVec into = w - f;
            const float rSqr = Length2(into);
            if (max_radiusSqr < P_MAXFLOAT && !(rSqr < max_radiusSqr))
                continue;
            m.vel = m.vel + into * (magdt / (std::sqrt(rSqr) + (rSqr + epsilon)));
        }
        break;
    }
    case PAOrbitPoint:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (Particle& m : P)
        {
            const PVec dir = a.vec[0] - m.pos;
            const float rSqr = Length2(dir);
            if (max_radiusSqr < P_MAXFLOAT && !(rSqr < max_radiusSqr))
                continue;
            m.vel = m.vel + dir * (magdt / (std::sqrt(rSqr) + (rSqr + epsilon)));
        }
        break;
    }
    case PAScatter:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (Particle& m : P)
        {
            const PVec dir = m.pos - a.vec[0];
            const float rSqr = Length2(dir);
            if (max_radiusSqr < P_MAXFLOAT && !(rSqr < max_radiusSqr))
                continue;
            const PVec accel = dir / std::sqrt(rSqr);
            m.vel = m.vel + accel * (magdt / (rSqr + epsilon));
        }
        break;
    }
    case PARandomAccel:
        for (std::uint32_t i = 0; i < count; i++)
        {
            ParticleRandom r = rnd(i);
            P[i].vel = P[i].vel + Generate(a.domain[0], r) * dt;
        }
        break;
    case PARandomDisplace:
        for (std::uint32_t i = 0; i < count; i++)
        {
            ParticleRandom r = rnd(i);
            P[i].pos = P[i].pos + Generate(a.domain[0], r) * dt;
        }
        break;
    case PARandomVelocity:
        for (std::uint32_t i = 0; i < count; i++)
        {
            ParticleRandom r = rnd(i);
            P[i].vel = Generate(a.domain[0], r);
        }
        break;
    case PARestore:
        if (a.f[0] <= 0)
        {
            for (Particle& m : P)
            {
                m.pos = m.posB;
                m.vel = PVec{};
            }
        }
        else
        {
            const float t = a.f[0];
            const float dtSqr = dt * dt;
            const float tSqrInv2dt = dt * 2.0f / (t * t);
            const float tCubInv3dtSqr = dtSqr * 3.0f / (t * t * t);
            for (Particle& m : P)
            {
                float b = (-2 * t * m.vel.x + 3 * m.posB.x - 3 * m.pos.x) * tSqrInv2dt;
                float c = (t * m.vel.x - m.posB.x - m.posB.x + m.pos.x + m.pos.x) * tCubInv3dtSqr;
                m.vel.x += c + b;
                b = (-2 * t * m.vel.y + 3 * m.posB.y - 3 * m.pos.y) * tSqrInv2dt;
                c = (t * m.vel.y - m.posB.y - m.posB.y + m.pos.y + m.pos.y) * tCubInv3dtSqr;
                m.vel.y += c + b;
                b = (-2 * t * m.vel.z + 3 * m.posB.z - 3 * m.pos.z) * tSqrInv2dt;
                c = (t * m.vel.z - m.posB.z - m.posB.z + m.pos.z + m.pos.z) * tCubInv3dtSqr;
                m.vel.z += c + b;
            }
        }
        a.f[0] -= dt;
        break;
    case PASink:
    case PASinkVelocity:
        for (int i = static_cast<int>(count) - 1; i >= 0; i--)
        {
            ParticleRandom r = rnd(static_cast<std::uint32_t>(i));
            if (!(Within(a.domain[0], a.type == PASink ? P[i].pos : P[i].vel, r) ^ (a.u != 0)))
                Remove(static_cast<std::uint32_t>(i));
        }
        break;
    case PASource:
    {
        if (a.flags & PAction::Silent)
            break;
        int rate = static_cast<int>(std::floor(a.f[1] * dt));
        ParticleRandom dither = rnd(0xFFFFFFFFu);
        if (dither.F() < a.f[1] * dt - float(rate))
            rate++;
        if (count + rate > m_def->maxParticles)
            rate = static_cast<int>(m_def->maxParticles) - static_cast<int>(count);
        for (int i = 0; i < rate; i++)
        {
            ParticleRandom r = rnd(static_cast<std::uint32_t>(i));
            const PVec pos = Generate(a.domain[0], r);
            PVec siz = Generate(a.domain[3], r);
            if (a.flags & PAction::SingleSize)
                siz = {siz.x, siz.x, siz.x};
            const PVec rt = Generate(a.domain[2], r);
            const PVec vel = Generate(a.domain[1], r) + a.vec[0];
            const PVec col = Generate(a.domain[4], r);
            const float ag = a.f[2] + NRand(a.f[3], r);
            // (posB is an uninitialised local in the game when it doesn't track the position)
            Add(pos, (a.flags & PAction::VertexBTracks) ? pos : PVec{}, siz, rt, vel, ParticleColor(a.f[0], col.x, col.y, col.z), ag, r);
        }
        break;
    }
    case PASpeedLimit:
    {
        const float min_sqr = a.f[0] * a.f[0];
        const float max_sqr = a.f[1] * a.f[1];
        for (Particle& m : P)
        {
            const float sSqr = Length2(m.vel);
            if (sSqr < min_sqr && sSqr != 0.0f)
                m.vel = m.vel * (a.f[0] / std::sqrt(sSqr));
            else if (sSqr > max_sqr)
                m.vel = m.vel * (a.f[1] / std::sqrt(sSqr));
        }
        break;
    }
    case PATargetColor:
    {
        const float scaleFac = a.f[1] * dt;
        for (Particle& m : P)
        {
            if (m.age < a.f[2] * tm_max || m.age > a.f[3] * tm_max)
                continue;
            const float r = m.R(), g = m.G(), b = m.B(), al = m.A(); // Fcolor::set(u32)
            m.color = ParticleColor(al + (a.f[0] - al) * scaleFac, r + (a.vec[0].x - r) * scaleFac,
                g + (a.vec[0].y - g) * scaleFac, b + (a.vec[0].z - b) * scaleFac);
        }
        break;
    }
    case PATargetSize:
    {
        const float sx = a.vec[1].x * dt, sy = a.vec[1].y * dt, sz = a.vec[1].z * dt;
        for (Particle& m : P)
        {
            PVec dif = a.vec[0] - m.size;
            dif.x *= sx;
            dif.y *= sy;
            dif.z *= sz;
            m.size = m.size + dif;
        }
        break;
    }
    case PATargetRotate:
    case PATargetRotateD:
    {
        const float scaleFac = a.f[0] * dt;
        const float r = std::fabs(a.vec[0].x);
        for (Particle& m : P)
        {
            const float sign = m.rot >= 0.f ? scaleFac : -scaleFac;
            const float dif = (r - std::fabs(m.rot)) * sign;
            m.rot += dif;
        }
        break;
    }
    case PATargetVelocity:
    case PATargetVelocityD:
    {
        const float scaleFac = a.f[0] * dt;
        for (Particle& m : P)
            m.vel = m.vel + (a.vec[0] - m.vel) * scaleFac;
        break;
    }
    case PAVortex:
    {
        const float magdt = a.f[0] * dt, epsilon = a.f[1], max_radiusSqr = a.f[2] * a.f[2];
        for (Particle& m : P)
        {
            PVec offset = m.pos - a.vec[0];
            const float rSqr = Length2(offset);
            if (max_radiusSqr < P_MAXFLOAT && rSqr > max_radiusSqr)
                continue;
            const float r = std::sqrt(rSqr);
            const PVec offnorm = offset / r;
            const float axisProj = Dot(offnorm, a.vec[1]);
            const PVec w = a.vec[1] * axisProj;
            const PVec u = offnorm - w;
            const PVec v = Cross(a.vec[1], u);
            const float theta = magdt / (rSqr + epsilon);
            const float s = std::sin(theta);
            const float c = std::cos(theta);
            offset = (u * c + v * s + w) * r;
            m.pos = offset + a.vec[0];
        }
        break;
    }
    case PATurbulence:
    {
        a.f[3] += dt; // age
        const float frequency = a.f[0], magnitude = a.f[1], epsilon = a.f[2];
        const int octaves = static_cast<int>(a.u);
        for (Particle& m : P)
        {
            const PVec pV = m.pos + a.vec[0] * a.f[3];
            const PVec vX{pV.x + epsilon, pV.y, pV.z};
            const PVec vY{pV.x, pV.y + epsilon, pV.z};
            const PVec vZ{pV.x, pV.y, pV.z + epsilon};
            const float d = ParticleFractalSum3(pV, frequency, octaves);
            PVec D{ParticleFractalSum3(vX, frequency, octaves), ParticleFractalSum3(vY, frequency, octaves),
                ParticleFractalSum3(vZ, frequency, octaves)};
            D = (D - PVec{d, d, d}) * magnitude;
            // (the game's SSE sums the squares as (x + z) + y)
            const float vmo = std::sqrt((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y);
            m.vel = m.vel + D;
            const float vmn = std::sqrt((m.vel.x * m.vel.x + m.vel.z * m.vel.z) + m.vel.y * m.vel.y);
            m.vel = m.vel * (vmo / vmn);
        }
        break;
    }
    default: break; // CallActionList: not used by effects
    }
}

void ParticleEffect::FrameUV(const Particle& p, float out[4]) const
{
    out[0] = out[1] = 0;
    out[2] = out[3] = 1;
    if (m_def->flags & ParticleEffectDef::Framed)
    {
        // SFrame::CalculateTC(iFloor(frame / 255))
        const int frame = static_cast<int>(std::floor(float(p.frame) / 255.f));
        out[0] = float(frame % m_def->frameDimX) * m_def->frameSize[0];
        out[1] = float(frame / m_def->frameDimX) * m_def->frameSize[1];
        out[2] = out[0] + m_def->frameSize[0];
        out[3] = out[1] + m_def->frameSize[1];
    }
}

// CParticleEffect::ParticleRenderStream (without bXFORM, which Noolith doesn't use)
ParticleSprite ParticleEffect::Sprite(const Particle& m) const
{
    ParticleSprite s;
    s.pos = m.pos;
    s.sina = std::sin(m.rot);
    s.cosa = std::cos(m.rot);
    FrameUV(m, s.uv);
    s.rx = m.size.x * 0.5f;
    s.ry = m.size.y * 0.5f;
    float speed = 0.f;
    bool speedCalculated = false;
    const std::uint32_t flags = m_def->flags;
    if (flags & ParticleEffectDef::VelocityScale)
    {
        speed = Length(m.vel);
        speedCalculated = true;
        s.rx += speed * m_def->velocityScale[0];
        s.ry += speed * m_def->velocityScale[1];
    }
    if (flags & ParticleEffectDef::AlignToPath)
    {
        if (!speedCalculated)
            speed = Length(m.vel);
        const float* ap = m_def->apDefaultRotation;
        if (speed < EPS_S && (flags & ParticleEffectDef::WorldAlign))
        {
            // M.setXYZ(ap) = setHPB(ap.y, ap.x, ap.z): T = M.k, R = M.i
            const float h = ap[1], p = ap[0], b = ap[2];
            const float sh = std::sin(h), ch = std::cos(h), sp = std::sin(p), cp = std::cos(p), sb = std::sin(b), cb = std::cos(b);
            const float cc = ch * cb, cs = ch * sb, sc = sh * cb, ss = sh * sb;
            s.mode = 2;
            s.R = {cc - sp * ss, -cp * sb, sp * cs + sc};
            s.T = {-cp * sh, sp, cp * ch};
        }
        else if (speed >= EPS_S && (flags & ParticleEffectDef::FaceAlign))
        {
            const PVec k = Div(m.vel, speed);
            PVec j{0, 1, 0};
            if (std::fabs(Dot(j, k)) > .99f)
                j = {0, 0, 1};
            const PVec i = Normalize(Cross(j, k));
            j = Normalize(Cross(k, i));
            s.mode = 2;
            s.T = j;
            s.R = i;
        }
        else
        {
            s.mode = 1;
            if (speed >= EPS_S)
                s.dir = Div(m.vel, speed);
            else
            {
                // setHP(-ap.y, -ap.x)
                const float h = -ap[1], p = -ap[0];
                s.dir = {-std::cos(p) * std::sin(h), std::sin(p), std::cos(p) * std::cos(h)};
            }
            s.T = s.dir;
        }
    }
    return s;
}

// ---- Group -------------------------------------------------------------------------------------

ParticleGroup::ParticleGroup(const ParticleLibrary& library, const ParticleGroupDef& def, std::uint32_t seed)
    : m_library(&library), m_def(&def)
{
    // CParticleGroup::Compile
    m_items.resize(def.items.size());
    for (std::size_t i = 0; i < def.items.size(); ++i)
    {
        const ParticleGroupDef::Item& item = def.items[i];
        const ParticleEffectDef* e = library.FindEffect(item.effect);
        if (!e)
            continue;
        m_items[i].effect = std::make_unique<ParticleEffect>(*e, ParticleItemSeed(seed, static_cast<std::uint32_t>(i)));
        ParticleEffect* parent = m_items[i].effect.get();
        // OnGroupParticleBirth / OnGroupParticleDead
        parent->onBirth = [this, i, parent](Particle& m, std::uint32_t idx) {
            const ParticleGroupDef::Item& it = m_def->items[i];
            if ((it.flags & ParticleGroupDef::Item::OnBirthChild) && !it.onBirthChild.empty())
                if (auto c = MakeChild(*parent, it.onBirthChild, m, 0, idx))
                    m_items[i].free.push_back(std::move(c));
            if (it.flags & ParticleGroupDef::Item::OnPlayChild)
                m_items[i].related.push_back(it.onPlayChild.empty() ? nullptr : MakeChild(*parent, it.onPlayChild, m, 1, idx));
        };
        parent->onDead = [this, i, parent](Particle& m, std::uint32_t idx) {
            const ParticleGroupDef::Item& it = m_def->items[i];
            ItemState& s = m_items[i];
            if ((it.flags & ParticleGroupDef::Item::OnPlayChild) && idx < s.related.size())
            {
                // StopRelatedChild: stops it, moves it to the free list, last takes its place
                std::unique_ptr<ParticleEffect> c = std::move(s.related[idx]);
                s.related[idx] = std::move(s.related.back());
                s.related.pop_back();
                if (c)
                {
                    c->Stop(true);
                    s.free.push_back(std::move(c));
                }
            }
            if ((it.flags & ParticleGroupDef::Item::OnDeadChild) && !it.onDeadChild.empty())
                if (auto c = MakeChild(*parent, it.onDeadChild, m, 2, idx))
                    s.free.push_back(std::move(c));
        };
    }
}

// SItem::StartFreeChild / StartRelatedChild: Play, then UpdateParent at the particle (moving with it).
std::unique_ptr<ParticleEffect> ParticleGroup::MakeChild(const ParticleEffect& parent, const std::string& name, const Particle& m,
    std::uint32_t kind, std::uint32_t index)
{
    const ParticleEffectDef* def = m_library->FindEffect(name);
    if (!def)
        return nullptr;
    auto c = std::make_unique<ParticleEffect>(*def, ParticleChildSeed(parent.Seed(), parent.StepCount(), kind, index));
    c->rayPick = m_rayPick;
    const PVec vel = Div(m.pos - m.posB, fDT_STEP);
    const float M[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, m.pos.x, m.pos.y, m.pos.z, 1};
    c->Play();
    c->UpdateParent(M, vel);
    return c;
}

void ParticleGroup::Play()
{
    m_time = 0;
    m_deferredStop = false;
    m_playing = true;
}

void ParticleGroup::Stop(bool deferred)
{
    if (deferred)
        m_deferredStop = true;
    else
        m_playing = false;
    for (std::size_t i = 0; i < m_items.size(); ++i)
        ItemStop(i, deferred);
}

void ParticleGroup::ItemStop(std::size_t i, bool deferred)
{
    ItemState& s = m_items[i];
    if (s.effect)
        s.effect->Stop(deferred);
    for (auto& c : s.related)
        if (c)
            c->Stop(deferred);
    for (auto& c : s.free)
        if (c)
            c->Stop(deferred);
    if (!deferred)
    {
        s.related.clear();
        s.free.clear();
    }
}

void ParticleGroup::UpdateParent(const float m[16], const PVec& velocity)
{
    for (ItemState& s : m_items)
        if (s.effect)
            s.effect->UpdateParent(m, velocity);
}

void ParticleGroup::SetRayPick(const ParticleRayPick& pick)
{
    m_rayPick = pick;
    for (ItemState& s : m_items)
    {
        if (s.effect)
            s.effect->rayPick = pick;
        for (auto& c : s.related)
            if (c)
                c->rayPick = pick;
        for (auto& c : s.free)
            if (c)
                c->rayPick = pick;
    }
}

// CParticleGroup::SItem::OnFrame
void ParticleGroup::ItemOnFrame(std::size_t i, std::uint32_t ms, bool& playing)
{
    ItemState& s = m_items[i];
    const ParticleGroupDef::Item& def = m_def->items[i];
    if (s.effect)
    {
        s.effect->OnFrame(ms);
        if (s.effect->IsPlaying())
        {
            playing = true;
            if ((def.flags & ParticleGroupDef::Item::OnPlayChild) && !def.onPlayChild.empty())
            {
                const auto& P = s.effect->Particles();
                for (std::size_t k = 0; k < P.size() && k < s.related.size(); ++k)
                {
                    if (!s.related[k])
                        continue;
                    const Particle& m = P[k];
                    const float M[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, m.pos.x, m.pos.y, m.pos.z, 1};
                    s.related[k]->UpdateParent(M, Div(m.pos - m.posB, fDT_STEP));
                }
            }
        }
    }
    for (auto& c : s.related)
    {
        if (!c)
            continue;
        c->OnFrame(ms);
        if (c->IsPlaying())
            playing = true;
        else if (def.flags & ParticleGroupDef::Item::OnPlayChildRewind)
            c->Play();
    }
    for (auto& c : s.free)
    {
        if (!c)
            continue;
        c->OnFrame(ms);
        if (c->IsPlaying())
            playing = true;
        else
            c.reset();
    }
    s.free.erase(std::remove(s.free.begin(), s.free.end(), nullptr), s.free.end());
}

// CParticleGroup::OnFrame
void ParticleGroup::OnFrame(std::uint32_t ms)
{
    if (!m_playing)
        return;
    const float ct = m_time;
    const float f_dt = float(ms) / 1000.f;
    for (std::size_t i = 0; i < m_items.size(); ++i)
    {
        const ParticleGroupDef::Item& item = m_def->items[i];
        if (!(item.flags & ParticleGroupDef::Item::Enabled))
            continue;
        ItemState& s = m_items[i];
        if (s.effect && s.effect->IsPlaying())
        {
            if ((ct <= item.time1) && (ct + f_dt >= item.time1))
                ItemStop(i, (item.flags & ParticleGroupDef::Item::DeferredStop) != 0);
        }
        else if (!m_deferredStop)
        {
            if ((ct <= item.time0) && (ct + f_dt >= item.time0) && s.effect)
                s.effect->Play();
        }
    }
    m_time += f_dt;
    if ((m_time > m_def->timeLimit) && (m_def->timeLimit > 0.f))
        if (!m_deferredStop)
            Stop(true);

    bool playing = false;
    for (std::size_t i = 0; i < m_items.size(); ++i)
        ItemOnFrame(i, ms, playing);
    if (m_deferredStop && !playing)
    {
        m_playing = false;
        m_deferredStop = false;
    }
}

// ---- Player ------------------------------------------------------------------------------------

bool ParticlePlayer::Create(const ParticleLibrary& library, const std::string& name, std::uint32_t seed)
{
    m_effect.reset();
    m_group.reset();
    if (const ParticleGroupDef* g = library.FindGroup(name))
        m_group = std::make_unique<ParticleGroup>(library, *g, seed);
    else if (const ParticleEffectDef* e = library.FindEffect(name))
        m_effect = std::make_unique<ParticleEffect>(*e, seed);
    else
        return false;
    return true;
}

void ParticlePlayer::UpdateParent(const float m[16], const PVec& velocity)
{
    if (m_group)
        m_group->UpdateParent(m, velocity);
    else if (m_effect)
        m_effect->UpdateParent(m, velocity);
}

void ParticlePlayer::Play()
{
    if (m_group)
        m_group->Play();
    else if (m_effect)
        m_effect->Play();
    OnFrame(33); // dwLastTime = now - 33; PerformAllTheWork
}

void ParticlePlayer::Stop(bool deferred)
{
    if (m_group)
        m_group->Stop(deferred);
    else if (m_effect)
        m_effect->Stop(deferred);
}

void ParticlePlayer::OnFrame(std::uint32_t ms)
{
    if (m_group)
        m_group->OnFrame(ms);
    else if (m_effect)
        m_effect->OnFrame(ms);
}

bool ParticlePlayer::IsPlaying() const
{
    return m_group ? m_group->IsPlaying() : m_effect ? m_effect->IsPlaying() : false;
}

void ParticlePlayer::SetRayPick(const ParticleRayPick& pick)
{
    if (m_group)
        m_group->SetRayPick(pick);
    else if (m_effect)
        m_effect->rayPick = pick;
}

void ParticlePlayer::ForEachEffect(const std::function<void(const ParticleEffect&, std::size_t)>& fn) const
{
    if (m_effect)
        fn(*m_effect, 0);
    if (m_group)
        for (std::size_t i = 0; i < m_group->Items().size(); ++i)
        {
            const auto& s = m_group->Items()[i];
            if (s.effect)
                fn(*s.effect, i);
            for (const auto& c : s.related)
                if (c)
                    fn(*c, i);
            for (const auto& c : s.free)
                if (c)
                    fn(*c, i);
        }
}
} // namespace noolith
