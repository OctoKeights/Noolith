#include "NoolithData/Game/AllSpawn.h"

#include <algorithm>
#include <cstring>
#include <set>
#include <stdexcept>

namespace noolith::game
{
namespace
{
constexpr std::uint16_t kSpawnMessage = 1;  // M_SPAWN
constexpr std::uint16_t kUpdateMessage = 0; // M_UPDATE
constexpr std::uint16_t kSpawnVersionFlag = 1 << 5; // M_SPAWN_VERSION

/** Calls fn(id, reader) for each chunk in r. */
template <typename Fn>
void EachChunk(const ByteReader& r, Fn fn)
{
    const std::uint8_t* data = r.Data();
    const std::size_t size = r.Size();
    std::size_t p = 0;
    while (p + 8 <= size)
    {
        std::uint32_t id, length;
        std::memcpy(&id, data + p, 4);
        std::memcpy(&length, data + p + 4, 4);
        p += 8;
        if (length > size - p)
            break;
        fn(id & 0x7FFFFFFFu, ByteReader(data + p, length));
        p += length;
    }
}

/** A packet kept in a chunk: u16 size, then the packet. */
ByteReader PacketIn(ByteReader chunk)
{
    const std::uint16_t count = chunk.U16();
    return chunk.Sub(std::min<std::size_t>(count, chunk.Remaining()));
}
} // namespace

bool ReadSpawnEntity(const std::uint8_t* data, std::size_t size, SpawnEntity& out)
{
    try
    {
        ByteReader r(data, size);
        if (r.U16() != kSpawnMessage)
            return false;
        out.section = r.StringZ();
        out.name = r.StringZ();
        out.gameId = r.U8();
        out.rp = r.U8();
        r.Read(out.position, 12);
        r.Read(out.angles, 12);
        out.respawnTime = r.U16();
        out.id = r.U16();
        out.parent = r.U16();
        out.phantom = r.U16();
        out.flags = r.U16();
        out.version = (out.flags & kSpawnVersionFlag) ? r.U16() : 0;
        if (out.version == 0)
            return false;
        if (out.version > 120)
            out.gameType = r.U16();
        if (out.version > 69)
            out.scriptVersion = r.U16();
        if (out.version > 70)
        {
            const std::size_t clientSize = out.version > 93 ? r.U16() : r.U8();
            out.clientData = r.Array<std::uint8_t>(clientSize);
        }
        if (out.version > 79)
            out.spawnId = r.U16();
        if (out.version < 112)
        {
            if (out.version > 82)
                r.F32(); // spawn probability
            if (out.version > 83)
            {
                r.U32();      // spawn flags
                r.StringZ();  // spawn control
                r.U32();      // max spawn count
                r.U32();      // spawn count
                r.Skip(8);    // last spawn time
            }
            if (out.version > 84)
                r.Skip(16); // min and max spawn interval
        }
        const std::uint16_t stateSize = r.U16(); // counts itself
        const std::size_t length = std::min<std::size_t>(stateSize >= 2 ? stateSize - 2u : 0u, r.Remaining());
        out.state = r.Array<std::uint8_t>(length);
        return true;
    }
    catch (const std::exception&)
    {
        return false;
    }
}

bool AllSpawn::Read(const Bytes& data)
{
    spawns.clear();
    byId.clear();
    patrols.clear();
    gameGraph.clear();
    artefactSpawns.clear();
    try
    {
        const ByteReader file(data);
        // Chunk 0: CALifeSpawnHeader
        if (auto h = file.Chunk(0))
        {
            header.version = h->U32();
            h->Read(header.guid, 16);
            h->Read(header.graphGuid, 16);
            header.spawnCount = h->U32();
            header.levelCount = h->U32();
        }
        else
            return false;

        // Chunk 1: the spawn graph (CGraphAbstractSerialize: 0 = count, 1 = vertices, 2 = edges).
        const auto graph = file.Chunk(1);
        if (!graph)
            return false;
        if (auto vertices = graph->Chunk(1))
            EachChunk(*vertices, [&](std::uint32_t, ByteReader vertex) {
                const auto idChunk = vertex.Chunk(0);
                const auto wrapper = vertex.Chunk(1);
                if (!idChunk || !wrapper)
                    return;
                Spawn s;
                s.id = ByteReader(*idChunk).U16();
                // CServerEntityWrapper::load: chunk 0 the spawn packet, chunk 1 the update packet.
                const auto spawnChunk = wrapper->Chunk(0);
                if (!spawnChunk)
                    return;
                const ByteReader packet = PacketIn(*spawnChunk);
                if (!ReadSpawnEntity(packet.Data(), packet.Size(), s.entity))
                    return;
                if (const auto updateChunk = wrapper->Chunk(1))
                {
                    ByteReader update = PacketIn(*updateChunk);
                    if (update.Remaining() >= 2 && update.U16() == kUpdateMessage)
                        s.entity.update.assign(update.Pointer(), update.Pointer() + update.Remaining());
                }
                byId[s.id] = spawns.size();
                spawns.push_back(std::move(s));
            });
        if (auto edges = graph->Chunk(2))
        {
            ByteReader e = *edges;
            while (e.Remaining() >= 6)
            {
                const std::uint16_t from = e.U16();
                const std::uint32_t n = e.U32();
                e.NeedItems(n, 6);
                auto it = byId.find(from);
                for (std::uint32_t i = 0; i < n; ++i)
                {
                    const std::uint16_t to = e.U16();
                    const float weight = e.F32();
                    if (it != byId.end())
                        spawns[it->second].children.emplace_back(to, weight);
                }
            }
        }

        // Chunk 2: the artefact spawn positions.
        if (auto artefacts = file.Chunk(2))
            artefactSpawns.assign(artefacts->Data(), artefacts->Data() + artefacts->Size());

        // Chunk 3: the patrol paths (CPatrolPathStorage): chunk 1 holds one chunk per path, each with
        // its name (chunk 0) and its graph of points (chunk 1: 1 = vertices, 2 = links).
        if (auto storage = file.Chunk(3))
            if (auto paths = storage->Chunk(1))
                EachChunk(*paths, [&](std::uint32_t, ByteReader path) {
                    auto nameChunk = path.Chunk(0);
                    const auto points = path.Chunk(1);
                    if (!nameChunk || !points)
                        return;
                    PatrolPath p;
                    p.name = nameChunk->StringZ();
                    std::map<std::uint32_t, std::uint32_t> indexOf;
                    if (auto vertices = points->Chunk(1))
                        EachChunk(*vertices, [&](std::uint32_t, ByteReader vertex) {
                            auto idChunk = vertex.Chunk(0);
                            auto pointChunk = vertex.Chunk(1);
                            if (!idChunk || !pointChunk)
                                return;
                            const std::uint32_t id = idChunk->U32();
                            PatrolPoint point;
                            point.name = pointChunk->StringZ();
                            pointChunk->Read(point.position, 12);
                            point.flags = pointChunk->U32();
                            point.levelVertex = pointChunk->U32();
                            point.gameVertex = pointChunk->U16();
                            indexOf[id] = static_cast<std::uint32_t>(p.points.size());
                            p.points.push_back(point);
                        });
                    if (auto links = points->Chunk(2))
                    {
                        ByteReader l = *links;
                        while (l.Remaining() >= 8)
                        {
                            const std::uint32_t from = l.U32();
                            const std::uint32_t n = l.U32();
                            l.NeedItems(n, 8);
                            for (std::uint32_t i = 0; i < n; ++i)
                            {
                                PatrolPath::Link link;
                                const std::uint32_t to = l.U32();
                                link.weight = l.F32();
                                auto a = indexOf.find(from), b = indexOf.find(to);
                                if (a == indexOf.end() || b == indexOf.end())
                                    continue;
                                link.from = a->second;
                                link.to = b->second;
                                p.links.push_back(link);
                            }
                        }
                    }
                    patrols[p.name] = std::move(p);
                });

        // Chunk 4: Call of Pripyat's game graph.
        if (auto g = file.Chunk(4))
            gameGraph.assign(g->Data(), g->Data() + g->Size());
        return !spawns.empty();
    }
    catch (const std::exception&)
    {
        return false;
    }
}

const AllSpawn::Spawn* AllSpawn::Find(std::uint16_t id) const
{
    const auto it = byId.find(id);
    return it == byId.end() ? nullptr : &spawns[it->second];
}

std::vector<std::uint16_t> AllSpawn::Roots() const
{
    std::set<std::uint16_t> children;
    for (const Spawn& s : spawns)
        for (const auto& c : s.children)
            children.insert(c.first);
    std::vector<std::uint16_t> roots;
    for (const Spawn& s : spawns)
        if (!children.count(s.id))
            roots.push_back(s.id);
    return roots;
}
} // namespace noolith::game
