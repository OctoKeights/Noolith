#pragma once

// Just enough HLSL to compile Shaders/NoolithParticles.usf as C++ (one thread per group), so the
// tests can run the graphics card simulation on the CPU and compare it with Particles.h.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <vector>

#define NOOLITH_CPP 1
#ifndef THREADS
#define THREADS 1 // more: each group's threads run as real threads (C++20, for the race test)
#endif
#define INOUT(T) T&
#define OUT(T) T&
#if THREADS > 1
#include <barrier>
#define BARRIER() hlsl::GroupBarrier->arrive_and_wait()
#else
#define BARRIER()
#endif
#define GROUPSHARED static
#define LOOP

namespace hlsl
{
typedef std::uint32_t uint;

struct float2
{
    float x = 0, y = 0;
    float2() = default;
    float2(float a, float b) : x(a), y(b) {}
};
inline float2 operator+(float2 a, float2 b) { return {a.x + b.x, a.y + b.y}; }

struct float3
{
    float x = 0, y = 0, z = 0;
    float3() = default;
    float3(float a, float b, float c) : x(a), y(b), z(c) {}
};
inline float3 operator+(float3 a, float3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
inline float3 operator-(float3 a, float3 b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
inline float3 operator*(float3 a, float s) { return {a.x * s, a.y * s, a.z * s}; }
inline float3 operator*(float3 a, float3 b) { return {a.x * b.x, a.y * b.y, a.z * b.z}; }

struct float4
{
    float x = 0, y = 0, z = 0, w = 0;
    float4() = default;
    float4(float a, float b, float c, float d) : x(a), y(b), z(c), w(d) {}
};

struct uint2
{
    uint x = 0, y = 0;
    uint2() = default;
    uint2(uint a, uint b) : x(a), y(b) {}
};
struct uint4
{
    uint x = 0, y = 0, z = 0, w = 0;
    uint4() = default;
    uint4(uint a, uint b, uint c, uint d) : x(a), y(b), z(c), w(d) {}
};

inline float asfloat(uint u)
{
    float f;
    std::memcpy(&f, &u, 4);
    return f;
}
inline uint asuint(float f)
{
    uint u;
    std::memcpy(&u, &f, 4);
    return u;
}
using std::abs;
using std::cos;
using std::exp;
using std::floor;
using std::log;
using std::sin;
using std::sqrt;
inline uint min(uint a, uint b) { return a < b ? a : b; }
inline int min(int a, int b) { return a < b ? a : b; }
inline float min(float a, float b) { return a < b ? a : b; }
inline uint max(uint a, uint b) { return a > b ? a : b; }
inline int max(int a, int b) { return a > b ? a : b; }
inline float max(float a, float b) { return a > b ? a : b; }
inline int clamp(int v, int a, int b) { return v < a ? a : v > b ? b : v; }

template <typename T>
struct Buffer
{
    std::vector<T> data;
    T& operator[](uint i) { return data.at(i); }
};
struct Texture
{
    uint width = 4096;
    std::vector<float4> data;
    float4& operator[](uint2 p) { return data.at(static_cast<std::size_t>(p.y) * width + p.x); }
};

inline Buffer<uint> Defs;
inline Buffer<uint4> Actions;
inline Buffer<int> NoisePerm;
inline Buffer<float4> NoiseGrad;
inline Buffer<uint> Emitters;
inline Buffer<uint> ActionStates;
inline Buffer<uint4> Particles;
inline Buffer<uint> Players;
inline Buffer<uint> Items;
inline Buffer<uint> Pools;
inline Buffer<uint> Regions;
inline Buffer<uint2> Cells;
inline Buffer<uint> CellTris;
inline Buffer<float4> Tris;
inline Texture RenderData;
inline Buffer<uint> Status;
inline uint ForceRender = 0;
#if THREADS > 1
inline std::barrier<>* GroupBarrier = nullptr;
#endif
} // namespace hlsl
