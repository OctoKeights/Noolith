#include "NoolithData/AllSpawn.h"

#include "NoolithData/Chunks.h"
#include "NoolithData/Paths.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <fstream>

namespace noolith
{
namespace
{
// Every chunk of a reader's data, in order (compressed ones are never written into all.spawn).
template <typename Fn>
void ForEachChunk(const ByteReader& data, Fn fn)
{
    std::size_t p = 0;
    while (p + 8 <= data.Size())
    {
        std::uint32_t id, size;
        std::memcpy(&id, data.Data() + p, 4);
        std::memcpy(&size, data.Data() + p + 4, 4);
        p += 8;
        if (size > data.Size() - p)
            break;
        if (!(id & 0x80000000u))
            fn(id, ByteReader(data.Data() + p, size));
        p += size;
    }
}

// A packet as CServerEntityWrapper writes it: u16 length, then the bytes.
Bytes Packet(ByteReader r)
{
    Bytes out;
    if (r.Size() < 2)
        return out;
    const std::uint16_t length = r.U16();
    const std::size_t n = std::min<std::size_t>(length, r.Remaining());
    out.assign(r.Pointer(), r.Pointer() + n);
    return out;
}

// CPatrolPoint::load: name, position, flags, level vertex, game vertex.
bool ReadPatrolPoint(ByteReader r, PatrolPoint& out)
{
    try
    {
        out.name = r.StringZ();
        for (float& c : out.position)
            c = r.F32();
        out.flags = r.U32();
        out.levelVertexId = r.U32();
        out.gameVertexId = r.U16();
        return true;
    }
    catch (const std::exception&)
    {
        return false;
    }
}

// CPatrolPath::load (CGraphAbstractSerialize): chunk 1 the vertices (each: chunk 0 its id, chunk 1
// its point), chunk 2 the edges (each vertex: chunk 0 its id, chunk 1 its edges: vertex, weight).
void ReadPatrolGraph(const ByteReader& graph, PatrolPath& path)
{
    if (const std::optional<ByteReader> vertices = graph.Chunk(1))
    {
        std::map<std::uint32_t, std::uint32_t> indexOfId; // the file's vertex ids -> points
        ForEachChunk(*vertices, [&](std::uint32_t, ByteReader vertex) {
            std::uint32_t id = static_cast<std::uint32_t>(path.points.size());
            if (const std::optional<ByteReader> idChunk = vertex.Chunk(0); idChunk && idChunk->Size() >= 4)
                id = ByteReader(*idChunk).U32();
            PatrolPoint point;
            if (const std::optional<ByteReader> data = vertex.Chunk(1); data && ReadPatrolPoint(*data, point))
            {
                indexOfId[id] = static_cast<std::uint32_t>(path.points.size());
                path.points.push_back(std::move(point));
            }
        });
        if (const std::optional<ByteReader> edges = graph.Chunk(2))
            ForEachChunk(*edges, [&](std::uint32_t, ByteReader vertex) {
                const std::optional<ByteReader> idChunk = vertex.Chunk(0);
                const std::optional<ByteReader> list = vertex.Chunk(1);
                if (!idChunk || idChunk->Size() < 4 || !list)
                    return;
                const auto from = indexOfId.find(ByteReader(*idChunk).U32());
                if (from == indexOfId.end())
                    return;
                ForEachChunk(*list, [&](std::uint32_t, ByteReader edge) {
                    if (edge.Size() < 8)
                        return;
                    PatrolLink link;
                    link.from = from->second;
                    const auto to = indexOfId.find(edge.U32());
                    if (to == indexOfId.end())
                        return;
                    link.to = to->second;
                    link.probability = edge.F32();
                    path.links.push_back(link);
                });
            });
    }
}
} // namespace

int PatrolPath::Index(const std::string& pointName) const
{
    for (std::size_t i = 0; i < points.size(); ++i)
        if (points[i].name == pointName)
            return static_cast<int>(i);
    return -1;
}

bool PatrolPath::Terminal(std::uint32_t point) const
{
    for (const PatrolLink& link : links)
        if (link.from == point)
            return false;
    return true;
}

int PatrolPath::Nearest(const float position[3]) const
{
    int best = -1;
    float bestDistance = 0.0f;
    for (std::size_t i = 0; i < points.size(); ++i)
    {
        const float* p = points[i].position;
        const float d = (p[0] - position[0]) * (p[0] - position[0]) + (p[1] - position[1]) * (p[1] - position[1]) +
            (p[2] - position[2]) * (p[2] - position[2]);
        if (best < 0 || d < bestDistance)
        {
            best = static_cast<int>(i);
            bestDistance = d;
        }
    }
    return best;
}

const PatrolPath* AllSpawn::Patrol(const std::string& name) const
{
    const auto it = patrolIndex.find(name);
    return it == patrolIndex.end() ? nullptr : &patrols[it->second];
}

bool ReadAllSpawn(const Bytes& data, AllSpawn& out, std::string* error)
{
    out = AllSpawn();
    const ByteReader file(data);

    // Chunk 0: CALifeSpawnHeader (version, the spawn's guid, the graph's guid, object count, level count).
    const std::optional<ByteReader> header = file.Chunk(0);
    if (!header || header->Size() < 44)
    {
        if (error)
            *error = "no spawn header (chunk 0)";
        return false;
    }
    {
        ByteReader h(*header);
        out.version = h.U32();
        h.Skip(32);
        out.objectCount = h.U32();
        out.levelCount = h.U32();
    }

    // Chunk 1: the spawn graph; its chunk 1 the vertices, each with chunk 0 its id and chunk 1 its
    // data (chunk 0 the spawn packet, chunk 1 the update packet).
    const std::optional<ByteReader> spawnGraph = file.Chunk(1);
    const std::optional<ByteReader> vertices = spawnGraph ? spawnGraph->Chunk(1) : std::nullopt;
    if (!vertices)
    {
        if (error)
            *error = "no spawn graph (chunk 1)";
        return false;
    }
    out.vertices.reserve(out.objectCount);
    ForEachChunk(*vertices, [&](std::uint32_t index, ByteReader vertex) {
        SpawnVertex v;
        v.vertexId = index;
        if (const std::optional<ByteReader> idChunk = vertex.Chunk(0); idChunk && idChunk->Size() >= 4)
            v.vertexId = ByteReader(*idChunk).U32();
        const std::optional<ByteReader> objectData = vertex.Chunk(1);
        if (!objectData)
            return;
        if (const std::optional<ByteReader> spawn = objectData->Chunk(0))
            v.spawnPacket = Packet(*spawn);
        if (const std::optional<ByteReader> update = objectData->Chunk(1))
            v.updatePacket = Packet(*update);
        if (!v.spawnPacket.empty())
            out.vertices.push_back(std::move(v));
    });

    // Chunk 3: CPatrolPathStorage (chunk 0 the count, chunk 1 the paths: each chunk 0 its name, chunk 1 its graph).
    if (const std::optional<ByteReader> storage = file.Chunk(3))
        if (const std::optional<ByteReader> paths = storage->Chunk(1))
            ForEachChunk(*paths, [&](std::uint32_t, ByteReader entry) {
                const std::optional<ByteReader> nameChunk = entry.Chunk(0);
                const std::optional<ByteReader> graph = entry.Chunk(1);
                if (!nameChunk || !graph)
                    return;
                PatrolPath path;
                path.name = ByteReader(*nameChunk).StringZ();
                ReadPatrolGraph(*graph, path);
                out.patrolIndex[path.name] = static_cast<std::uint32_t>(out.patrols.size());
                out.patrols.push_back(std::move(path));
            });
    return true;
}

bool ReadAllSpawnFile(const std::string& path, AllSpawn& out, std::string* error)
{
    std::ifstream f(PathFromUtf8(path), std::ios::binary);
    if (!f)
    {
        if (error)
            *error = "cannot open " + path;
        return false;
    }
    f.seekg(0, std::ios::end);
    const std::streamoff n = f.tellg();
    if (n < 0)
    {
        if (error)
            *error = "cannot read " + path;
        return false;
    }
    Bytes bytes(static_cast<std::size_t>(n));
    f.seekg(0);
    if (n > 0)
        f.read(reinterpret_cast<char*>(bytes.data()), n);
    if (!f)
    {
        if (error)
            *error = "cannot read " + path;
        return false;
    }
    return ReadAllSpawn(bytes, out, error);
}
} // namespace noolith
