#pragma once

// X-Ray's Fvector (xrCore/_vector3d.h) as the scripts' "vector": X-Ray space, metres.

#include <cmath>
#include <cstdint>
#include <random>

namespace noolith::script
{
struct Fvector
{
    float x = 0, y = 0, z = 0;

    Fvector& set(float a, float b, float c) { x = a; y = b; z = c; return *this; }
    Fvector& set(const Fvector& v) { return set(v.x, v.y, v.z); }
    Fvector& add(float s) { x += s; y += s; z += s; return *this; }
    Fvector& add(const Fvector& v) { x += v.x; y += v.y; z += v.z; return *this; }
    Fvector& add(const Fvector& a, const Fvector& b) { return set(a.x + b.x, a.y + b.y, a.z + b.z); }
    Fvector& add(const Fvector& a, float s) { return set(a.x + s, a.y + s, a.z + s); }
    Fvector& sub(float s) { x -= s; y -= s; z -= s; return *this; }
    Fvector& sub(const Fvector& v) { x -= v.x; y -= v.y; z -= v.z; return *this; }
    Fvector& sub(const Fvector& a, const Fvector& b) { return set(a.x - b.x, a.y - b.y, a.z - b.z); }
    Fvector& sub(const Fvector& a, float s) { return set(a.x - s, a.y - s, a.z - s); }
    Fvector& mul(float s) { x *= s; y *= s; z *= s; return *this; }
    Fvector& mul(const Fvector& v) { x *= v.x; y *= v.y; z *= v.z; return *this; }
    Fvector& mul(const Fvector& a, const Fvector& b) { return set(a.x * b.x, a.y * b.y, a.z * b.z); }
    Fvector& mul(const Fvector& a, float s) { return set(a.x * s, a.y * s, a.z * s); }
    Fvector& div(float s) { x /= s; y /= s; z /= s; return *this; }
    Fvector& div(const Fvector& v) { x /= v.x; y /= v.y; z /= v.z; return *this; }
    Fvector& div(const Fvector& a, const Fvector& b) { return set(a.x / b.x, a.y / b.y, a.z / b.z); }
    Fvector& div(const Fvector& a, float s) { return set(a.x / s, a.y / s, a.z / s); }
    Fvector& invert() { return set(-x, -y, -z); }
    Fvector& invert(const Fvector& v) { return set(-v.x, -v.y, -v.z); }
    Fvector& min(const Fvector& v) { return set(std::fmin(x, v.x), std::fmin(y, v.y), std::fmin(z, v.z)); }
    Fvector& min(const Fvector& a, const Fvector& b) { return set(std::fmin(a.x, b.x), std::fmin(a.y, b.y), std::fmin(a.z, b.z)); }
    Fvector& max(const Fvector& v) { return set(std::fmax(x, v.x), std::fmax(y, v.y), std::fmax(z, v.z)); }
    Fvector& max(const Fvector& a, const Fvector& b) { return set(std::fmax(a.x, b.x), std::fmax(a.y, b.y), std::fmax(a.z, b.z)); }
    Fvector& abs(const Fvector& v) { return set(std::fabs(v.x), std::fabs(v.y), std::fabs(v.z)); }
    bool similar(const Fvector& v, float e) const
    {
        return std::fabs(x - v.x) < e && std::fabs(y - v.y) < e && std::fabs(z - v.z) < e;
    }
    float square_magnitude() const { return x * x + y * y + z * z; }
    float magnitude() const { return std::sqrt(square_magnitude()); }
    Fvector& set_length(float l) { const float m = magnitude(); return m > 1e-7f ? mul(l / m) : *this; }
    Fvector& normalize()
    {
        const float m = magnitude();
        return m > 1.192092896e-07f ? mul(1.0f / m) : *this;
    }
    Fvector& normalize(const Fvector& v) { set(v); return normalize(); }
    Fvector& normalize_safe()
    {
        const float m = square_magnitude();
        if (m > 1.192092896e-07f)
            return mul(1.0f / std::sqrt(m));
        return *this;
    }
    Fvector& normalize_safe(const Fvector& v) { set(v); return normalize_safe(); }
    float normalize_magnitude()
    {
        const float m = magnitude();
        if (m > 1.192092896e-07f)
            mul(1.0f / m);
        return m;
    }
    Fvector& align()
    {
        // _vector3d.h: the main axis kept, the others zeroed
        const float ax = std::fabs(x), ay = std::fabs(y), az = std::fabs(z);
        if (ax >= ay && ax >= az)
            return set(x > 0 ? 1.0f : -1.0f, 0, 0);
        if (ay >= ax && ay >= az)
            return set(0, y > 0 ? 1.0f : -1.0f, 0);
        return set(0, 0, z > 0 ? 1.0f : -1.0f);
    }
    Fvector& clamp(const Fvector& v)
    {
        x = std::fmax(-v.x, std::fmin(v.x, x));
        y = std::fmax(-v.y, std::fmin(v.y, y));
        z = std::fmax(-v.z, std::fmin(v.z, z));
        return *this;
    }
    Fvector& clamp(const Fvector& lo, const Fvector& hi)
    {
        x = std::fmax(lo.x, std::fmin(hi.x, x));
        y = std::fmax(lo.y, std::fmin(hi.y, y));
        z = std::fmax(lo.z, std::fmin(hi.z, z));
        return *this;
    }
    Fvector& inertion(const Fvector& p, float v)
    {
        const float inv = 1.0f - v;
        return set(v * x + inv * p.x, v * y + inv * p.y, v * z + inv * p.z);
    }
    Fvector& average(const Fvector& v) { return set((x + v.x) * 0.5f, (y + v.y) * 0.5f, (z + v.z) * 0.5f); }
    Fvector& average(const Fvector& a, const Fvector& b) { return set((a.x + b.x) * 0.5f, (a.y + b.y) * 0.5f, (a.z + b.z) * 0.5f); }
    Fvector& lerp(const Fvector& a, const Fvector& b, float t) { return set(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t); }
    Fvector& mad(const Fvector& d, float m) { return set(x + d.x * m, y + d.y * m, z + d.z * m); }
    Fvector& mad(const Fvector& p, const Fvector& d, float m) { return set(p.x + d.x * m, p.y + d.y * m, p.z + d.z * m); }
    Fvector& mad(const Fvector& d, const Fvector& s) { return set(x + d.x * s.x, y + d.y * s.y, z + d.z * s.z); }
    Fvector& mad(const Fvector& p, const Fvector& d, const Fvector& s) { return set(p.x + d.x * s.x, p.y + d.y * s.y, p.z + d.z * s.z); }
    float dotproduct(const Fvector& v) const { return x * v.x + y * v.y + z * v.z; }
    Fvector& crossproduct(const Fvector& a, const Fvector& b)
    {
        return set(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
    }
    float distance_to_xz(const Fvector& v) const { return std::sqrt((x - v.x) * (x - v.x) + (z - v.z) * (z - v.z)); }
    float distance_to_sqr(const Fvector& v) const { return (x - v.x) * (x - v.x) + (y - v.y) * (y - v.y) + (z - v.z) * (z - v.z); }
    float distance_to(const Fvector& v) const { return std::sqrt(distance_to_sqr(v)); }
    float getH() const
    {
        if (std::fabs(x) < 1e-7f && std::fabs(z) < 1e-7f)
            return 0.0f;
        return std::atan2(-x, z) * -1.0f;
    }
    float getP() const
    {
        if (std::fabs(x) < 1e-7f && std::fabs(z) < 1e-7f)
            return y > 0 ? 1.5707963f : -1.5707963f;
        const float hyp = std::sqrt(x * x + z * z);
        return std::atan2(y, hyp);
    }
    Fvector& setHP(float h, float p)
    {
        const float ch = std::cos(h), sh = std::sin(h), cp = std::cos(p), sp = std::sin(p);
        return set(-cp * sh, sp, cp * ch);
    }
    Fvector& reflect(const Fvector& dir, const Fvector& norm)
    {
        const float d = 2.0f * dir.dotproduct(norm);
        return set(dir.x - norm.x * d, dir.y - norm.y * d, dir.z - norm.z * d);
    }
    Fvector& slide(const Fvector& dir, const Fvector& norm)
    {
        const float d = dir.dotproduct(norm);
        return set(dir.x - norm.x * d, dir.y - norm.y * d, dir.z - norm.z * d);
    }
    Fvector& random_dir()
    {
        static std::mt19937 random(0x5eed);
        std::uniform_real_distribution<float> u(-1.0f, 1.0f);
        do
            set(u(random), u(random), u(random));
        while (square_magnitude() > 1.0f || square_magnitude() < 1e-6f);
        return normalize();
    }
};


// Fvector2, Fbox, Frect and Fcolor (xrCore/_vector2.h, _rect.h, _color.h) as the scripts' vector2, Fbox, Frect and fcolor.
struct Fvector2
{
    float x = 0, y = 0;
    Fvector2& set(float a, float b) { x = a; y = b; return *this; }
    Fvector2& set(const Fvector2& v) { return set(v.x, v.y); }
};

struct Fbox
{
    Fvector min, max;
};

struct Frect
{
    float x1 = 0, y1 = 0, x2 = 0, y2 = 0;
    Frect& set(float a, float b, float c, float d) { x1 = a; y1 = b; x2 = c; y2 = d; return *this; }
};

struct Fcolor
{
    float r = 0, g = 0, b = 0, a = 0;
    Fcolor& set(float R, float G, float B, float A) { r = R; g = G; b = B; a = A; return *this; }
    Fcolor& set(const Fcolor& c) { return set(c.r, c.g, c.b, c.a); }
    Fcolor& set(uint32_t argb)
    {
        return set(((argb >> 16) & 0xFF) / 255.0f, ((argb >> 8) & 0xFF) / 255.0f, (argb & 0xFF) / 255.0f, ((argb >> 24) & 0xFF) / 255.0f);
    }
};

// Flags<T> (xrCore/_flags.h), the scripts' flags8/16/32.
template <typename T>
struct Flags
{
    T flags = 0;
    T get() const { return flags; }
    Flags& zero() { flags = 0; return *this; }
    Flags& one() { flags = static_cast<T>(~T(0)); return *this; }
    Flags& invert() { flags = static_cast<T>(~flags); return *this; }
    Flags& invert(const Flags& f) { flags = static_cast<T>(~f.flags); return *this; }
    Flags& invert(T mask) { flags ^= mask; return *this; }
    Flags& assign(const Flags& f) { flags = f.flags; return *this; }
    Flags& assign(T mask) { flags = mask; return *this; }
    Flags& or_(T mask) { flags |= mask; return *this; }
    Flags& or_(const Flags& f, T mask) { flags = static_cast<T>(f.flags | mask); return *this; }
    Flags& and_(T mask) { flags &= mask; return *this; }
    Flags& and_(const Flags& f, T mask) { flags = static_cast<T>(f.flags & mask); return *this; }
    Flags& set(T mask, bool value) { if (value) flags |= mask; else flags &= static_cast<T>(~mask); return *this; }
    bool is(T mask) const { return mask == (flags & mask); }
    bool is_any(T mask) const { return (flags & mask) != 0; }
    bool test(T mask) const { return (flags & mask) != 0; }
    bool equal(const Flags& f) const { return flags == f.flags; }
    bool equal(const Flags& f, T mask) const { return (flags & mask) == (f.flags & mask); }
};

} // namespace noolith::script
