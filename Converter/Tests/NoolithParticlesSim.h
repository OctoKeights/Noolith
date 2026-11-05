#pragma once

// The graphics card particle simulation compiled as C++ (NoolithParticlesSim.cpp), with plain C++
// signatures so the shader's macros stay in that file.

#include "NoolithParticlesShim.h"

namespace sim
{
struct Particle
{
    float rot, pos[3], posB[3], vel[3], size[3], age;
    std::uint32_t color, frame, flags, child;
};
void Command(std::uint32_t player, std::uint32_t ops, std::uint32_t ms, const float m[16], const float vel[3]);
void Effect(std::uint32_t emitter);
void Finish(std::uint32_t player);
Particle Load(std::uint32_t slot);
} // namespace sim
