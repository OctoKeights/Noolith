// Runs the graphics card particle simulation (Shaders/NoolithParticles.usf, compiled as C++ with one
// thread per group) next to the CPU one (NoolithData/Particles.h) for every effect and group of a
// particles.xr, and checks that every particle of every effect and child effect is the same.
//
//   NoolithParticlesGpuTests <particles.xr> [frames]
//
// Without a file it does nothing (the game data isn't part of the repository).

#include "NoolithParticlesSim.h"

#include "NoolithData/Particles.h"
#include "NoolithData/ParticlesGpu.h"

#include <cmath>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iterator>
#include <map>
#include <string>

using namespace noolith;

namespace
{
template <typename T>
void Grow(hlsl::Buffer<T>& b, std::size_t n)
{
    if (b.data.size() < n)
        b.data.resize(n);
}

void Apply(const gpu::ParticleAllocators& alloc, const std::vector<gpu::ParticleWrite>& writes)
{
    for (const gpu::ParticleWrite& w : writes)
    {
        hlsl::Buffer<hlsl::uint>* b = w.buffer == gpu::W_EMITTERS ? &hlsl::Emitters
            : w.buffer == gpu::W_ACTIONSTATES                     ? &hlsl::ActionStates
            : w.buffer == gpu::W_PLAYERS                          ? &hlsl::Players
            : w.buffer == gpu::W_ITEMS                            ? &hlsl::Items
                                                                  : &hlsl::Pools;
        Grow(*b, w.dword + 1);
        (*b)[w.dword] = w.value;
    }
    Grow(hlsl::Emitters, std::size_t(alloc.emitters.Size()) * gpu::EmitterDwords);
    Grow(hlsl::ActionStates, alloc.actionStates.Size());
    Grow(hlsl::Players, std::size_t(alloc.players.Size()) * gpu::PlayerDwords);
    Grow(hlsl::Items, std::size_t(alloc.items.Size()) * gpu::ItemDwords);
    Grow(hlsl::Pools, std::size_t(alloc.pools.Size()) * gpu::PoolDwords);
    Grow(hlsl::Particles, std::size_t(alloc.slots.Size()) * gpu::ParticleVecs);
    Grow(hlsl::Status, alloc.players.Size());
    const std::size_t texels = std::size_t(alloc.slots.Size()) * gpu::RenderTexels;
    const std::size_t want = (texels / gpu::RenderWidth + 1) * gpu::RenderWidth;
    if (hlsl::RenderData.data.size() < want)
        hlsl::RenderData.data.resize(want);
}

// One frame as the Unreal side runs it: the command, the items' effects, the children, the player.
void Frame(const gpu::ParticlePlayerLayout& l, std::uint32_t ops, std::uint32_t ms, const float m[16], const PVec& vel)
{
    const float v[3] = {vel.x, vel.y, vel.z};
    sim::Command(l.player, ops, ms, m, v);
    for (std::uint32_t e = 0; e < l.mainEmitters; ++e)
        sim::Effect(l.emitterFirst + e);
    for (std::uint32_t e = l.mainEmitters; e < l.emitterCount; ++e)
        sim::Effect(l.emitterFirst + e);
    sim::Finish(l.player);
}

bool Same(float a, float b) { return std::memcmp(&a, &b, 4) == 0 || (a != a && b != b); }

std::string Compare(std::uint32_t e, const ParticleEffect& cpu)
{
    const std::uint32_t flags = hlsl::Emitters[e * gpu::EmitterDwords + gpu::E_FLAGS];
    if (((flags & gpu::EF_PLAYING) != 0) != cpu.IsPlaying())
        return "playing";
    const std::uint32_t count = hlsl::Emitters[e * gpu::EmitterDwords + gpu::E_COUNT];
    const auto& P = cpu.Particles();
    if (count != P.size())
        return "count " + std::to_string(count) + " vs " + std::to_string(P.size());
    const std::uint32_t slot = hlsl::Emitters[e * gpu::EmitterDwords + gpu::E_SLOT];
    for (std::uint32_t i = 0; i < count; ++i)
    {
        const sim::Particle g = sim::Load(slot + i);
        const Particle& c = P[i];
        auto v = [](const float* a, PVec b) { return Same(a[0], b.x) && Same(a[1], b.y) && Same(a[2], b.z); };
        if (!v(g.pos, c.pos)) return "pos (particle " + std::to_string(i) + ")";
        if (!v(g.posB, c.posB)) return "posB";
        if (!v(g.vel, c.vel)) return "vel";
        if (!v(g.size, c.size)) return "size";
        if (!Same(g.rot, c.rot)) return "rot";
        if (g.color != c.color) return "color";
        if (!Same(g.age, c.age)) return "age";
        if (g.frame != c.frame) return "frame";
        if (g.flags != c.flags) return "flags";
    }
    return {};
}

// A floor for the effects that collide: two triangles around the origin, y = 0.3 + 0.1 x.
const float kFloor[2][9] = {{-25, 0.3f - 2.5f, -25, -25, 0.3f - 2.5f, 25, 25, 0.3f + 2.5f, 25},
    {-25, 0.3f - 2.5f, -25, 25, 0.3f + 2.5f, 25, 25, 0.3f + 2.5f, -25}};

// The same test as the shader's RayPick (CDB's culled ray-triangle test), on the CPU.
bool FloorPick(const PVec& s, const PVec& d, float range, float& hit, PVec& n)
{
    bool found = false;
    hit = range;
    for (const auto& t : kFloor)
    {
        const PVec p0{t[0], t[1], t[2]}, p1{t[3], t[4], t[5]}, p2{t[6], t[7], t[8]};
        auto sub = [](PVec a, PVec b) { return PVec{a.x - b.x, a.y - b.y, a.z - b.z}; };
        auto cross = [](PVec a, PVec b) { return PVec{a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; };
        auto dot = [](PVec a, PVec b) { return a.x * b.x + a.y * b.y + a.z * b.z; };
        const PVec e1 = sub(p1, p0), e2 = sub(p2, p0);
        const PVec pv = cross(d, e2);
        const float det = dot(e1, pv);
        if (det < 0.0000100f)
            continue;
        const PVec tv = sub(s, p0);
        const float u = dot(tv, pv);
        if (u < 0.f || u > det)
            continue;
        const PVec qv = cross(tv, e1);
        const float v = dot(d, qv);
        if (v < 0.f || u + v > det)
            continue;
        const float r = dot(e2, qv) * (1.0f / det);
        if (r <= 0.0f || r > hit || (found && !(r < hit)))
            continue;
        hit = r;
        PVec c = cross(sub(p1, p0), sub(p2, p1));
        const float m = dot(c, c);
        if (m > 1.175494351e-38f)
        {
            const float k = std::sqrt(1.0f / m);
            c = {c.x * k, c.y * k, c.z * k};
        }
        n = c;
        found = true;
    }
    return found;
}

void Reset()
{
    hlsl::Emitters.data.clear();
    hlsl::ActionStates.data.clear();
    hlsl::Players.data.clear();
    hlsl::Items.data.clear();
    hlsl::Pools.data.clear();
    hlsl::Particles.data.clear();
    hlsl::Status.data.clear();
}
} // namespace

int main(int argc, char** argv)
{
    if (argc < 2)
    {
        std::printf("NoolithParticlesGpuTests <particles.xr> [frames]: nothing to do\n");
        return 0;
    }
    std::ifstream f(argv[1], std::ios::binary);
    const Bytes data((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
    const int frames = argc > 2 ? std::atoi(argv[2]) : 300;
    ParticleLibrary lib;
    lib.Load(data);

    const gpu::ParticleTables tables = gpu::BuildParticleTables(lib);
    hlsl::Defs.data = tables.defs;
    for (const auto& a : tables.actions)
        hlsl::Actions.data.push_back({a[0], a[1], a[2], a[3]});
    hlsl::NoisePerm.data = tables.noisePerm;
    for (const auto& g : tables.noiseGrad)
        hlsl::NoiseGrad.data.push_back({g[0], g[1], g[2], g[3]});
    gpu::ParticleCollisionRegion region;
    region.minX = -25;
    region.minZ = -25;
    region.cellSize = 2;
    region.dimX = region.dimZ = 25;
    for (const auto& t : kFloor)
        region.triangles.push_back({t[0], t[1], t[2], t[3], t[4], t[5], t[6], t[7], t[8]});
    gpu::ParticleCollisionTables collision;
    gpu::AppendCollisionRegion(region, collision);
    hlsl::Regions.data = collision.regions;
    for (const auto& c : collision.cells)
        hlsl::Cells.data.push_back({c[0], c[1]});
    hlsl::CellTris.data = collision.cellTris;
    for (const auto& t : collision.tris)
        hlsl::Tris.data.push_back({t[0], t[1], t[2], t[3]});

    std::vector<std::string> names;
    for (std::size_t i = 0; i < lib.GroupCount(); ++i)
        names.push_back(lib.GroupAt(i).name);
    for (std::size_t i = 0; i < lib.EffectCount(); ++i)
        names.push_back(lib.EffectAt(i).name);

    int failed = 0, poolFull = 0;
    long compared = 0;
    for (std::size_t n = 0; n < names.size(); ++n)
    {
        const std::string& name = names[n];
        const std::uint32_t seed = 1000u + static_cast<std::uint32_t>(n) * 77u;
        Reset();
        gpu::ParticleAllocators alloc;
        gpu::ParticlePlayerLayout layout;
        std::vector<gpu::ParticleWrite> writes;
        if (!gpu::BuildParticlePlayer(lib, name, seed, alloc, layout, writes))
            continue;
        Apply(alloc, writes);
        for (std::uint32_t e = 0; e < layout.mainEmitters; ++e)
            hlsl::Emitters[(layout.emitterFirst + e) * gpu::EmitterDwords + gpu::E_REGION] = 0;
        ParticlePlayer cpu;
        cpu.Create(lib, name, seed);
        cpu.SetRayPick(FloorPick);

        std::string bad;
        int badFrame = -1;
        for (int frame = 0; frame < frames && bad.empty(); ++frame)
        {
            const float t = frame * 0.03f;
            const float c = std::cos(t * 0.7f), s = std::sin(t * 0.7f);
            const float m[16] = {c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 3 * std::sin(t), 1 + 0.2f * t, 2 * std::cos(t * 0.5f), 1};
            const PVec vel{3 * std::cos(t), 0.5f, -std::sin(t * 0.5f)};
            const std::uint32_t ms = frame % 7 == 3 ? 70 : frame % 11 == 5 ? 0 : frame % 5 == 1 ? 16 : 33;
            std::uint32_t ops = gpu::CMD_UPDATE_PARENT | gpu::CMD_ON_FRAME;
            cpu.UpdateParent(m, vel);
            if (frame == 0)
            {
                ops |= gpu::CMD_PLAY;
                cpu.Play(); // includes OnFrame(33)
            }
            else if (frame == frames * 2 / 3)
            {
                ops |= gpu::CMD_STOP | gpu::CMD_STOP_DEFERRED;
                cpu.Stop(true);
                cpu.OnFrame(ms);
            }
            else
                cpu.OnFrame(ms);
            Frame(layout, ops, frame == 0 ? 33 : ms, m, vel);

            if ((hlsl::Status[layout.player] != 0) != cpu.IsPlaying())
                bad = "player playing";
            // the items' effects, in order
            std::uint32_t e = layout.emitterFirst;
            std::vector<const ParticleEffect*> mains;
            std::vector<std::vector<const ParticleEffect*>> children;
            if (cpu.Effect())
            {
                mains.push_back(cpu.Effect());
                children.emplace_back();
            }
            else
                for (const auto& item : cpu.Group()->Items())
                {
                    mains.push_back(item.effect.get());
                    children.emplace_back();
                    for (const auto& r : item.related)
                        if (r)
                            children.back().push_back(r.get());
                    for (const auto& r : item.free)
                        children.back().push_back(r.get());
                }
            for (std::size_t i = 0; i < mains.size() && bad.empty(); ++i)
            {
                if (!mains[i])
                    continue;
                bad = Compare(e++, *mains[i]);
                if (!bad.empty())
                    bad = "item " + std::to_string(i) + ": " + bad;
                compared += static_cast<long>(mains[i]->Particles().size());
            }
            // children, matched by seed
            for (std::uint32_t p = 0; p < layout.poolCount && bad.empty(); ++p)
            {
                const std::uint32_t pb = (layout.poolFirst + p) * gpu::PoolDwords;
                const std::uint32_t item = hlsl::Pools[pb + gpu::PO_ITEM] - layout.itemFirst;
                for (std::uint32_t k = 0; k < hlsl::Pools[pb + gpu::PO_COUNT] && bad.empty(); ++k)
                {
                    const std::uint32_t ce = hlsl::Pools[pb + gpu::PO_FIRST] + k;
                    if (!(hlsl::Emitters[ce * gpu::EmitterDwords + gpu::E_FLAGS] & gpu::EF_INUSE))
                        continue;
                    const std::uint32_t cs = hlsl::Emitters[ce * gpu::EmitterDwords + gpu::E_SEED];
                    const ParticleEffect* match = nullptr;
                    for (const ParticleEffect* x : children[item])
                        if (x->Seed() == cs && &x->Def() == &lib.EffectAt(hlsl::Emitters[ce * gpu::EmitterDwords + gpu::E_DEF]))
                            match = x;
                    if (!match)
                        bad = "child not on the CPU";
                    else
                    {
                        bad = Compare(ce, *match);
                        compared += static_cast<long>(match->Particles().size());
                    }
                }
            }
            if (bad.empty())
            {
                // as many children as on the CPU
                std::vector<std::size_t> gpuChildren(mains.size(), 0), poolSize(mains.size(), 0);
                for (std::uint32_t p = 0; p < layout.poolCount; ++p)
                {
                    const std::uint32_t pb = (layout.poolFirst + p) * gpu::PoolDwords;
                    const std::uint32_t item = hlsl::Pools[pb + gpu::PO_ITEM] - layout.itemFirst;
                    poolSize[item] += hlsl::Pools[pb + gpu::PO_COUNT];
                    for (std::uint32_t k = 0; k < hlsl::Pools[pb + gpu::PO_COUNT]; ++k)
                        gpuChildren[item] += (hlsl::Emitters[(hlsl::Pools[pb + gpu::PO_FIRST] + k) * gpu::EmitterDwords + gpu::E_FLAGS] & gpu::EF_INUSE) != 0;
                }
                for (std::size_t i = 0; i < mains.size() && bad.empty(); ++i)
                    if (gpuChildren[i] != children[i].size())
                    {
                        if (children[i].size() > poolSize[i])
                        {
                            ++poolFull;
                            break;
                        }
                        bad = "item " + std::to_string(i) + ": " + std::to_string(gpuChildren[i]) + " children vs " +
                            std::to_string(children[i].size());
                    }
            }
            if (!bad.empty())
                badFrame = frame;
        }
        if (!bad.empty())
        {
            if (++failed <= 20)
                std::printf("MISMATCH %s frame %d: %s\n", name.c_str(), badFrame, bad.c_str());
        }
    }
    std::printf("%zu effects and groups, %d mismatched, %d with a full child pool, %ld particle-frames compared\n", names.size(),
        failed, poolFull, compared);
    return failed == 0 ? 0 : 1;
}
