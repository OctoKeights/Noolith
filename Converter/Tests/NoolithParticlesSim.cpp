#include "NoolithParticlesSim.h"

namespace hlsl
{
#include "../../Shaders/NoolithParticles.usf"
}

namespace sim
{
void Command(std::uint32_t player, std::uint32_t ops, std::uint32_t ms, const float m[16], const float vel[3])
{
    hlsl::FMatrix M;
    M.I = {m[0], m[1], m[2]};
    M.J = {m[4], m[5], m[6]};
    M.K = {m[8], m[9], m[10]};
    M.C = {m[12], m[13], m[14]};
    hlsl::PlayerCommand(player, ops, ms, M, {vel[0], vel[1], vel[2]});
}
#if THREADS > 1
} // namespace sim
#include <atomic>
#include <thread>
namespace sim
{
namespace
{
// THREADS worker threads, started once: each frame of an emitter runs on all of them.
struct Workers
{
    std::barrier<> start{THREADS + 1}, done{THREADS + 1};
    std::barrier<> group{THREADS};
    std::vector<std::thread> threads;
    std::uint32_t emitter = 0;
    std::atomic<bool> quit{false};
    Workers()
    {
        hlsl::GroupBarrier = &group;
        for (std::uint32_t t = 0; t < THREADS; ++t)
            threads.emplace_back([this, t]() {
                for (;;)
                {
                    start.arrive_and_wait();
                    if (quit)
                        return;
                    hlsl::EffectMain(emitter, t);
                    done.arrive_and_wait();
                }
            });
    }
    ~Workers()
    {
        quit = true;
        start.arrive_and_wait();
        for (auto& t : threads)
            t.join();
    }
};
} // namespace

void Effect(std::uint32_t emitter)
{
    // (an idle emitter returns at once)
    const std::uint32_t flags = hlsl::Emitters[emitter * EMITTER_DWORDS + E_FLAGS];
    const bool idle = (flags & EF_INUSE) ? (hlsl::Emitters[emitter * EMITTER_DWORDS + E_FRAMEMS] == 0u && !(flags & (EF_DIRTY | EF_CLEARED)))
                                         : (flags & EF_CLEARED) != 0u;
    if (idle)
        return;
    static Workers workers;
    workers.emitter = emitter;
    workers.start.arrive_and_wait();
    workers.done.arrive_and_wait();
}
#else
void Effect(std::uint32_t emitter) { hlsl::EffectMain(emitter, 0); }
#endif
void Finish(std::uint32_t player) { hlsl::PlayerFinish(player); }
Particle Load(std::uint32_t slot)
{
    const hlsl::FParticle p = hlsl::LoadParticle(slot);
    return {p.Rot, {p.Pos.x, p.Pos.y, p.Pos.z}, {p.PosB.x, p.PosB.y, p.PosB.z}, {p.Vel.x, p.Vel.y, p.Vel.z},
        {p.Size.x, p.Size.y, p.Size.z}, p.Age, p.Color, p.Frame, p.Flags, p.Child};
}
} // namespace sim
