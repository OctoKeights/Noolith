#include "NoolithData/ParticlesGpu.h"

#include <algorithm>
#include <cmath>
#include <cstring>

namespace noolith::gpu
{
namespace
{
std::uint32_t Bits(float f)
{
    std::uint32_t u;
    std::memcpy(&u, &f, 4);
    return u;
}

void PackDomain(const PDomain& d, std::array<std::uint32_t, 4>* out)
{
    out[0] = {Bits(d.p1.x), Bits(d.p1.y), Bits(d.p1.z), d.type};
    out[1] = {Bits(d.p2.x), Bits(d.p2.y), Bits(d.p2.z), Bits(d.radius1)};
    out[2] = {Bits(d.u.x), Bits(d.u.y), Bits(d.u.z), Bits(d.radius2)};
    out[3] = {Bits(d.v.x), Bits(d.v.y), Bits(d.v.z), Bits(d.radius1Sqr)};
    out[4] = {Bits(d.radius2Sqr), 0, 0, 0};
}

std::uint32_t MaxOf(const ParticleEffectDef& d) { return std::min(d.maxParticles, MaxParticlesPerEffect); }

// Initial action states of a new effect (CParticleEffect::Compile: the actions as loaded).
void InitActionStates(const ParticleEffectDef& d, std::uint32_t first, std::vector<ParticleWrite>& w)
{
    const std::uint32_t n = std::min<std::uint32_t>(static_cast<std::uint32_t>(d.actions.size()), MaxActions);
    for (std::uint32_t a = 0; a < n; ++a)
    {
        const PAction& x = d.actions[a];
        const float state = x.type == PARestore ? x.f[0] : x.type == PAExplosion ? x.f[3] : 0.0f;
        w.push_back({W_ACTIONSTATES, first + a * 2, Bits(state)});
        w.push_back({W_ACTIONSTATES, first + a * 2 + 1, (x.flags >> 30) & 1u});
    }
}

void InitEmitter(std::uint32_t e, std::uint32_t def, std::uint32_t flags, std::uint32_t seed, std::uint32_t slot,
    std::uint32_t actionState, std::uint32_t player, std::uint32_t item, float elapsed, std::vector<ParticleWrite>& w)
{
    std::uint32_t r[EmitterDwords] = {};
    r[E_DEF] = def;
    r[E_FLAGS] = flags;
    r[E_ELAPSED] = Bits(elapsed);
    r[E_SEED] = seed;
    r[E_SLOT] = slot;
    r[E_ACTIONSTATE] = actionState;
    r[E_PLAYER] = player;
    r[E_ITEM] = item;
    r[E_M + 0] = r[E_M + 5] = r[E_M + 10] = Bits(1.0f);
    r[E_M + 15] = Bits(1.0f);
    r[E_REGION] = None;
    for (std::uint32_t k = 0; k < EmitterDwords; ++k)
        w.push_back({W_EMITTERS, e * EmitterDwords + k, r[k]});
}

std::uint32_t ActionsOf(const ParticleEffectDef& d) { return std::min<std::uint32_t>(static_cast<std::uint32_t>(d.actions.size()), MaxActions); }
} // namespace

ParticleTables BuildParticleTables(const ParticleLibrary& library)
{
    ParticleTables t;
    t.defs.resize(library.EffectCount() * DefDwords);
    for (std::size_t i = 0; i < library.EffectCount(); ++i)
    {
        const ParticleEffectDef& d = library.EffectAt(i);
        std::uint32_t* r = &t.defs[i * DefDwords];
        r[0] = d.flags;
        r[1] = MaxOf(d);
        r[2] = static_cast<std::uint32_t>(t.actions.size() / ActionVecs);
        r[3] = ActionsOf(d);
        r[4] = Bits(d.frameSize[0]);
        r[5] = Bits(d.frameSize[1]);
        r[6] = static_cast<std::uint32_t>(std::max(1, d.frameDimX));
        r[7] = static_cast<std::uint32_t>(std::max(1, d.frameCount));
        r[8] = Bits(d.frameSpeed);
        r[9] = Bits(d.timeLimit);
        r[10] = Bits(d.collideOneMinusFriction);
        r[11] = Bits(d.collideResilience);
        r[12] = Bits(d.collideSqrCutoff);
        for (int k = 0; k < 3; ++k)
        {
            r[13 + k] = Bits(d.velocityScale[k]);
            r[16 + k] = Bits(d.apDefaultRotation[k]);
        }
        for (std::uint32_t a = 0; a < ActionsOf(d); ++a)
        {
            const PAction& x = d.actions[a];
            std::array<std::uint32_t, 4> v[ActionVecs] = {};
            v[0] = {x.type, x.flags, x.u, 0};
            v[1] = {Bits(x.f[0]), Bits(x.f[1]), Bits(x.f[2]), Bits(x.f[3])};
            v[2] = {Bits(x.f[4]), Bits(x.f[5]), Bits(x.f[6]), Bits(x.f[7])};
            for (int k = 0; k < 3; ++k)
                v[3 + k] = {Bits(x.vec[k].x), Bits(x.vec[k].y), Bits(x.vec[k].z), 0};
            for (int k = 0; k < 5; ++k)
                PackDomain(x.domain[k], &v[6 + k * 5]);
            t.actions.insert(t.actions.end(), v, v + ActionVecs);
        }
    }
    const int* perm = ParticleNoisePermutation();
    const float* grad = ParticleNoiseGradients();
    t.noisePerm.assign(perm, perm + 514);
    t.noiseGrad.resize(514);
    for (int i = 0; i < 514; ++i)
        t.noiseGrad[i] = {grad[i * 3], grad[i * 3 + 1], grad[i * 3 + 2], 0.0f};
    return t;
}

std::uint32_t RangeAllocator::Allocate(std::uint32_t count)
{
    if (count == 0)
        return 0;
    for (std::size_t i = 0; i < m_free.size(); ++i)
    {
        auto& [first, n] = m_free[i];
        if (n >= count)
        {
            const std::uint32_t at = first;
            first += count;
            n -= count;
            if (n == 0)
                m_free.erase(m_free.begin() + static_cast<std::ptrdiff_t>(i));
            return at;
        }
    }
    const std::uint32_t at = m_size;
    m_size += count;
    return at;
}

void RangeAllocator::Free(std::uint32_t first, std::uint32_t count)
{
    if (count == 0)
        return;
    auto it = std::lower_bound(m_free.begin(), m_free.end(), std::make_pair(first, 0u));
    it = m_free.insert(it, {first, count});
    // merge with the neighbours
    if (it + 1 != m_free.end() && it->first + it->second == (it + 1)->first)
    {
        it->second += (it + 1)->second;
        m_free.erase(it + 1);
    }
    if (it != m_free.begin() && (it - 1)->first + (it - 1)->second == it->first)
    {
        (it - 1)->second += it->second;
        m_free.erase(it);
    }
}

std::uint32_t ParticlePoolSize(std::uint32_t parentMax, std::uint32_t childMax)
{
    // Children outlive their particles (on-death ones start as they die), so a pool holds several
    // per particle: the games' groups peak at about 4 per particle (measured over every group).
    std::uint32_t n = std::clamp<std::uint32_t>(parentMax * 4 + 16, 16, 512);
    if (childMax > 0)
        n = std::min(n, std::max<std::uint32_t>(1, 65536 / childMax));
    return n;
}

bool BuildParticlePlayer(const ParticleLibrary& library, const std::string& name, std::uint32_t seed, ParticleAllocators& alloc,
    ParticlePlayerLayout& out, std::vector<ParticleWrite>& w)
{
    out = ParticlePlayerLayout{};
    const ParticleGroupDef* group = library.FindGroup(name);
    const ParticleEffectDef* effect = group ? nullptr : library.FindEffect(name);
    if (!group && !effect)
        return false;

    // What it needs: main emitters (one per item with an effect), and child pools.
    struct Pool
    {
        std::uint32_t item, kind, def, count;
    };
    std::vector<const ParticleEffectDef*> mains; // per item (nullptr: none)
    std::vector<Pool> pools;
    if (effect)
        mains.push_back(effect);
    else
        for (std::size_t i = 0; i < group->items.size(); ++i)
        {
            const ParticleGroupDef::Item& it = group->items[i];
            const ParticleEffectDef* e = library.FindEffect(it.effect);
            mains.push_back(e);
            if (!e)
                continue;
            auto pool = [&](std::uint32_t flag, const std::string& child, std::uint32_t kind) {
                if (!(it.flags & flag) || child.empty())
                    return;
                if (const ParticleEffectDef* c = library.FindEffect(child))
                    pools.push_back({static_cast<std::uint32_t>(i), kind, static_cast<std::uint32_t>(library.IndexOf(*c)),
                        ParticlePoolSize(MaxOf(*e), MaxOf(*c))});
            };
            pool(ParticleGroupDef::Item::OnPlayChild, it.onPlayChild, 1);
            pool(ParticleGroupDef::Item::OnBirthChild, it.onBirthChild, 2);
            pool(ParticleGroupDef::Item::OnDeadChild, it.onDeadChild, 3);
        }

    std::uint32_t mainCount = 0, emitterCount = 0, slotCount = 0, stateCount = 0;
    for (const ParticleEffectDef* e : mains)
        if (e)
        {
            ++mainCount;
            slotCount += MaxOf(*e);
            stateCount += 2 * ActionsOf(*e);
            out.collides |= (e->flags & ParticleEffectDef::Collision) != 0;
        }
    emitterCount = mainCount;
    for (const Pool& p : pools)
    {
        const ParticleEffectDef& c = library.EffectAt(p.def);
        emitterCount += p.count;
        slotCount += p.count * MaxOf(c);
        stateCount += p.count * 2 * ActionsOf(c);
        out.collides |= (c.flags & ParticleEffectDef::Collision) != 0;
    }

    out.player = alloc.players.Allocate(1);
    out.emitterFirst = alloc.emitters.Allocate(emitterCount);
    out.emitterCount = emitterCount;
    out.mainEmitters = mainCount;
    out.slotFirst = alloc.slots.Allocate(slotCount);
    out.slotCount = slotCount;
    out.actionStateFirst = alloc.actionStates.Allocate(stateCount);
    out.actionStateCount = stateCount;
    out.itemCount = group ? static_cast<std::uint32_t>(group->items.size()) : 0;
    out.itemFirst = alloc.items.Allocate(out.itemCount);
    out.poolCount = static_cast<std::uint32_t>(pools.size());
    out.poolFirst = alloc.pools.Allocate(out.poolCount);

    std::uint32_t e = out.emitterFirst, slot = out.slotFirst, state = out.actionStateFirst;
    std::vector<std::uint32_t> itemEmitter(mains.size(), None);
    for (std::size_t i = 0; i < mains.size(); ++i)
    {
        const ParticleEffectDef* d = mains[i];
        if (!d)
            continue;
        const std::uint32_t def = static_cast<std::uint32_t>(library.IndexOf(*d));
        const std::uint32_t itemSeed = group ? ParticleItemSeed(seed, static_cast<std::uint32_t>(i)) : seed;
        InitEmitter(e, def, EF_INUSE | EF_DIRTY, itemSeed, slot, state, out.player,
            group ? out.itemFirst + static_cast<std::uint32_t>(i) : None,
            (d->flags & ParticleEffectDef::TimeLimit) ? d->timeLimit : 0.0f, w);
        InitActionStates(*d, state, w);
        out.batches.push_back({def, slot, MaxOf(*d), static_cast<std::uint32_t>(i), 0});
        itemEmitter[i] = e;
        ++e;
        slot += MaxOf(*d);
        state += 2 * ActionsOf(*d);
    }
    std::vector<std::array<std::uint32_t, 3>> itemPools(mains.size(), {None, None, None});
    for (std::uint32_t p = 0; p < pools.size(); ++p)
    {
        const Pool& pool = pools[p];
        const ParticleEffectDef& c = library.EffectAt(pool.def);
        const std::uint32_t poolIndex = out.poolFirst + p;
        const std::uint32_t pr[PoolDwords] = {e, pool.count, pool.def, pool.kind, out.itemFirst + pool.item, 0, 0, 0};
        for (std::uint32_t k = 0; k < PoolDwords; ++k)
            w.push_back({W_POOLS, poolIndex * PoolDwords + k, pr[k]});
        itemPools[pool.item][pool.kind - 1] = poolIndex;
        out.batches.push_back({pool.def, slot, pool.count * MaxOf(c), pool.item, pool.kind});
        for (std::uint32_t k = 0; k < pool.count; ++k)
        {
            InitEmitter(e, pool.def, EF_CHILD, 0, slot, state, out.player, None, 0.0f, w);
            ++e;
            slot += MaxOf(c);
            state += 2 * ActionsOf(c);
        }
    }
    for (std::uint32_t i = 0; i < out.itemCount; ++i)
    {
        const ParticleGroupDef::Item& it = group->items[i];
        const std::uint32_t r[ItemDwords] = {itemEmitter[i], it.flags, Bits(it.time0), Bits(it.time1), itemPools[i][0],
            itemPools[i][1], itemPools[i][2], out.player, 0, 0, 0, 0, 0, 0, 0, 0};
        for (std::uint32_t k = 0; k < ItemDwords; ++k)
            w.push_back({W_ITEMS, (out.itemFirst + i) * ItemDwords + k, r[k]});
    }
    const std::uint32_t pr[PlayerDwords] = {group ? 1u : 0u, 0, out.itemFirst, out.itemCount, Bits(0.0f),
        Bits(group ? group->timeLimit : 0.0f), group ? None : out.emitterFirst, None, 0, 0, 0, 0, 0, 0, 0, 0};
    for (std::uint32_t k = 0; k < PlayerDwords; ++k)
        w.push_back({W_PLAYERS, out.player * PlayerDwords + k, pr[k]});
    return true;
}

void FreeParticlePlayer(ParticleAllocators& alloc, const ParticlePlayerLayout& l)
{
    if (l.player == None)
        return;
    alloc.players.Free(l.player, 1);
    alloc.emitters.Free(l.emitterFirst, l.emitterCount);
    alloc.slots.Free(l.slotFirst, l.slotCount);
    alloc.actionStates.Free(l.actionStateFirst, l.actionStateCount);
    alloc.items.Free(l.itemFirst, l.itemCount);
    alloc.pools.Free(l.poolFirst, l.poolCount);
}

void PackParticleCommand(std::uint32_t player, std::uint32_t ops, std::uint32_t ms, const float m[16], const PVec& v,
    std::vector<std::array<std::uint32_t, 4>>& out)
{
    out.push_back({player, ops, ms, 0});
    for (int r = 0; r < 4; ++r)
        out.push_back({Bits(m[r * 4]), Bits(m[r * 4 + 1]), Bits(m[r * 4 + 2]), 0});
    out.push_back({Bits(v.x), Bits(v.y), Bits(v.z), 0});
}

void AppendCollisionRegion(const ParticleCollisionRegion& region, ParticleCollisionTables& out)
{
    const std::uint32_t cellFirst = static_cast<std::uint32_t>(out.cells.size());
    const std::uint32_t triFirst = static_cast<std::uint32_t>(out.tris.size() / 3);
    std::vector<std::vector<std::uint32_t>> cells(static_cast<std::size_t>(region.dimX) * region.dimZ);
    for (std::size_t t = 0; t < region.triangles.size(); ++t)
    {
        const auto& v = region.triangles[t];
        out.tris.push_back({v[0], v[1], v[2], 0});
        out.tris.push_back({v[3], v[4], v[5], 0});
        out.tris.push_back({v[6], v[7], v[8], 0});
        const float x0 = std::min({v[0], v[3], v[6]}), x1 = std::max({v[0], v[3], v[6]});
        const float z0 = std::min({v[2], v[5], v[8]}), z1 = std::max({v[2], v[5], v[8]});
        const int cx0 = std::max(0, static_cast<int>(std::floor((x0 - region.minX) / region.cellSize)));
        const int cx1 = std::min(static_cast<int>(region.dimX) - 1, static_cast<int>(std::floor((x1 - region.minX) / region.cellSize)));
        const int cz0 = std::max(0, static_cast<int>(std::floor((z0 - region.minZ) / region.cellSize)));
        const int cz1 = std::min(static_cast<int>(region.dimZ) - 1, static_cast<int>(std::floor((z1 - region.minZ) / region.cellSize)));
        for (int z = cz0; z <= cz1; ++z)
            for (int x = cx0; x <= cx1; ++x)
                cells[static_cast<std::size_t>(z) * region.dimX + x].push_back(triFirst + static_cast<std::uint32_t>(t));
    }
    for (const auto& c : cells)
    {
        out.cells.push_back({static_cast<std::uint32_t>(out.cellTris.size()), static_cast<std::uint32_t>(c.size())});
        out.cellTris.insert(out.cellTris.end(), c.begin(), c.end());
    }
    const std::uint32_t r[8] = {Bits(region.minX), Bits(region.minZ), Bits(region.cellSize), region.dimX, region.dimZ, cellFirst, 0, 0};
    out.regions.insert(out.regions.end(), r, r + 8);
}
bool RegionRayPick(const ParticleCollisionRegion& region, const PVec& s, const PVec& d, float range, float& hit, PVec& n)
{
    auto sub = [](PVec a, PVec b) { return PVec{a.x - b.x, a.y - b.y, a.z - b.z}; };
    auto cross = [](PVec a, PVec b) { return PVec{a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; };
    auto dot = [](PVec a, PVec b) { return a.x * b.x + a.y * b.y + a.z * b.z; };
    bool found = false;
    hit = range;
    PVec h0, h1, h2;
    for (const auto& t : region.triangles)
    {
        const PVec p0{t[0], t[1], t[2]}, p1{t[3], t[4], t[5]}, p2{t[6], t[7], t[8]};
        // CDB ray_collider::_tri with OPT_CULL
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
        h0 = p0;
        h1 = p1;
        h2 = p2;
        found = true;
    }
    if (found)
    {
        PVec c = cross(sub(h1, h0), sub(h2, h1)); // mknormal
        const float m = dot(c, c);
        if (m > 1.175494351e-38f)
        {
            const float k = std::sqrt(1.0f / m);
            c = {c.x * k, c.y * k, c.z * k};
        }
        n = c;
    }
    return found;
}
} // namespace noolith::gpu
