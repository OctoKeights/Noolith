#include "NoolithData/GameMaterials.h"

#include <algorithm>
#include <cctype>
#include <stdexcept>

namespace noolith
{
namespace
{
enum : std::uint32_t
{
    GAMEMTLS_CHUNK_VERSION = 0x1000,
    GAMEMTLS_CHUNK_MTLS = 0x1002,
    GAMEMTLS_CHUNK_MTLS_PAIR = 0x1003,

    GAMEMTL_CHUNK_MAIN = 0x1000,
    GAMEMTL_CHUNK_FLAGS = 0x1001,
    GAMEMTL_CHUNK_PHYSICS = 0x1002,
    GAMEMTL_CHUNK_FACTORS = 0x1003,
    GAMEMTL_CHUNK_FLOTATION = 0x1004,
    GAMEMTL_CHUNK_INJURIOUS = 0x1006,
    GAMEMTL_CHUNK_DENSITY = 0x1007,

    GAMEMTLPAIR_CHUNK_PAIR = 0x1000,
    GAMEMTLPAIR_CHUNK_BREAKING = 0x1002,
    GAMEMTLPAIR_CHUNK_STEP = 0x1003,
    GAMEMTLPAIR_CHUNK_COLLIDE = 0x1005,
};

std::string Lower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

// Comma-separated list, as X-Ray's _GetItem splits it (spaces around items trimmed).
std::vector<std::string> SplitList(const std::string& s)
{
    std::vector<std::string> out;
    std::size_t start = 0;
    while (start <= s.size())
    {
        std::size_t end = s.find(',', start);
        if (end == std::string::npos)
            end = s.size();
        std::string item = s.substr(start, end - start);
        const auto first = item.find_first_not_of(" \t");
        const auto last = item.find_last_not_of(" \t");
        if (first != std::string::npos)
            out.push_back(item.substr(first, last - first + 1));
        start = end + 1;
    }
    return out;
}

// Calls fn(ByteReader) for each sub-chunk of r (X-Ray open_chunk_iterator: ids 0, 1, 2, ...).
template <typename Fn>
void ForEachChunk(const ByteReader& r, Fn fn)
{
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
}
} // namespace

void GameMaterialLibrary::Load(const Bytes& data)
{
    m_materials.clear();
    m_pairs.clear();
    const ByteReader root(data);

    if (auto mtls = root.Chunk(GAMEMTLS_CHUNK_MTLS))
    {
        ForEachChunk(*mtls, [&](const ByteReader& c) {
            GameMaterial m;
            ByteReader main = c.RequireChunk(GAMEMTL_CHUNK_MAIN, "game material main");
            m.id = main.U32();
            m.name = main.StringZ();
            if (auto f = c.Chunk(GAMEMTL_CHUNK_FLAGS))
                m.flags = f->U32();
            if (auto p = c.Chunk(GAMEMTL_CHUNK_PHYSICS); p && p->Size() >= 8)
            {
                m.friction = p->F32();
                m.damping = p->F32();
            }
            if (auto f = c.Chunk(GAMEMTL_CHUNK_FACTORS); f && f->Size() >= 16)
            {
                m.shootFactor = f->F32();
                m.bounceDamageFactor = f->F32();
                m.visTransparency = f->F32();
                m.soundOcclusion = f->F32();
            }
            if (auto f = c.Chunk(GAMEMTL_CHUNK_FLOTATION); f && f->Size() >= 4)
                m.flotation = f->F32();
            if (auto f = c.Chunk(GAMEMTL_CHUNK_INJURIOUS); f && f->Size() >= 4)
                m.injuriousSpeed = f->F32();
            if (auto f = c.Chunk(GAMEMTL_CHUNK_DENSITY); f && f->Size() >= 4)
                m.densityFactor = f->F32();
            m_materials.push_back(std::move(m));
        });
    }
    if (auto pairs = root.Chunk(GAMEMTLS_CHUNK_MTLS_PAIR))
    {
        ForEachChunk(*pairs, [&](const ByteReader& c) {
            GameMaterialPair p;
            ByteReader head = c.RequireChunk(GAMEMTLPAIR_CHUNK_PAIR, "material pair");
            p.mtl0 = head.U32();
            p.mtl1 = head.U32();
            // (pair id, parent id and own-property mask follow; the game uses the stored lists as they are)
            if (auto b = c.Chunk(GAMEMTLPAIR_CHUNK_BREAKING))
                p.breakingSounds = SplitList(b->StringZ());
            if (auto s = c.Chunk(GAMEMTLPAIR_CHUNK_STEP))
                p.stepSounds = SplitList(s->StringZ());
            if (auto col = c.Chunk(GAMEMTLPAIR_CHUNK_COLLIDE))
            {
                p.collideSounds = SplitList(col->StringZ());
                p.collideParticles = SplitList(col->StringZ());
                p.collideMarks = SplitList(col->StringZ());
            }
            m_pairs.push_back(std::move(p));
        });
    }

    const std::size_t n = m_materials.size();
    m_pairTable.assign(n * n, -1);
    for (std::size_t i = 0; i < m_pairs.size(); ++i)
    {
        const int a = IndexOfId(m_pairs[i].mtl0), b = IndexOfId(m_pairs[i].mtl1);
        if (a < 0 || b < 0)
            continue;
        m_pairTable[a * n + b] = static_cast<int>(i);
        m_pairTable[b * n + a] = static_cast<int>(i);
    }
}

int GameMaterialLibrary::IndexOf(const std::string& name) const
{
    const std::string key = Lower(name);
    for (std::size_t i = 0; i < m_materials.size(); ++i)
        if (Lower(m_materials[i].name) == key)
            return static_cast<int>(i);
    return -1;
}

int GameMaterialLibrary::IndexOfId(std::uint32_t id) const
{
    for (std::size_t i = 0; i < m_materials.size(); ++i)
        if (m_materials[i].id == id)
            return static_cast<int>(i);
    return -1;
}

const GameMaterialPair* GameMaterialLibrary::Pair(int index0, int index1) const
{
    const int n = static_cast<int>(m_materials.size());
    if (index0 < 0 || index1 < 0 || index0 >= n || index1 >= n)
        return nullptr;
    const int p = m_pairTable[index0 * n + index1];
    return p >= 0 ? &m_pairs[p] : nullptr;
}
} // namespace noolith
