#include "NoolithData/AiGraph.h"

#include "NoolithData/Paths.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <fstream>
#include <limits>
#include <queue>

namespace noolith::ai
{
namespace
{
constexpr std::uint32_t kLinkMask23 = (1u << 23) - 1u;
constexpr std::uint32_t kLinkMask25 = (1u << 25) - 1u;
constexpr std::uint32_t kLinkMask26 = (1u << 26) - 1u;

std::uint32_t ReadU32(const std::uint8_t* p)
{
    std::uint32_t v;
    std::memcpy(&v, p, 4);
    return v;
}

std::uint16_t ReadU16(const std::uint8_t* p)
{
    std::uint16_t v;
    std::memcpy(&v, p, 2);
    return v;
}

float ReadF32(const std::uint8_t* p)
{
    float v;
    std::memcpy(&v, p, 4);
    return v;
}

std::string Lower(std::string s)
{
    for (char& c : s)
        c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
}

bool ReadWholeFile(const std::string& path, Bytes& out)
{
    std::ifstream f(PathFromUtf8(path), std::ios::binary);
    if (!f)
        return false;
    f.seekg(0, std::ios::end);
    const std::streamoff n = f.tellg();
    if (n < 0)
        return false;
    out.resize(static_cast<std::size_t>(n));
    f.seekg(0);
    if (n > 0)
        f.read(reinterpret_cast<char*>(out.data()), n);
    return static_cast<bool>(f);
}
} // namespace

// --- Compressed normals (xrCore/_compressed_normal.cpp) ------------------------------------------

void DecompressNormal(std::uint16_t m, float out[3])
{
    int xbits = (m & 0x1f80) >> 7;
    int ybits = m & 0x007f;
    if (xbits + ybits >= 127)
    {
        xbits = 127 - xbits;
        ybits = 127 - ybits;
    }
    const float x = static_cast<float>(xbits), y = static_cast<float>(ybits), z = static_cast<float>(126 - xbits - ybits);
    const float len = std::sqrt(x * x + y * y + z * z);
    const float adj = len > 0.0f ? 1.0f / len : 0.0f;
    out[0] = adj * x * ((m & 0x8000) ? -1.0f : 1.0f);
    out[1] = adj * y * ((m & 0x4000) ? -1.0f : 1.0f);
    out[2] = adj * z * ((m & 0x2000) ? -1.0f : 1.0f);
}

// --- LevelGraph ----------------------------------------------------------------------------------

bool LevelGraph::Read(const std::uint8_t* data, std::size_t size, std::string* error)
{
    auto fail = [&](const char* why) {
        if (error)
            *error = why;
        return false;
    };
    // hdrNODES8: version, count, size, size_y, aabb, guid (56 bytes, packed 8).
    if (size < 56)
        return fail("too short for a level graph");
    version = ReadU32(data);
    const std::uint32_t count = ReadU32(data + 4);
    cellSize = ReadF32(data + 8);
    factorY = ReadF32(data + 12);
    for (int i = 0; i < 3; ++i)
    {
        boxMin[i] = ReadF32(data + 16 + i * 4);
        boxMax[i] = ReadF32(data + 28 + i * 4);
    }
    if (version < 8 || version > 13)
        return fail("unsupported level graph version");
    if (cellSize <= 0.0f)
        return fail("bad cell size");
    std::size_t nodeSize = 0;
    switch (version)
    {
    case 8:
    case 9: nodeSize = 21; break;  // NodeCompressed7: links 12, cover 2, plane 2, position 5
    case 10: nodeSize = 23; break; // NodeCompressed10: links 12, high 2, low 2, plane 2, position 5
    case 11: nodeSize = 24; break; // NodeCompressed11: links 13 (25-bit), high, low, plane, position 5
    case 12: nodeSize = 25; break; // NodeCompressed12: links 13, high, low, plane, position 6
    case 13: nodeSize = 25; break; // NodeCompressed13: links 13 (26-bit), high, low, plane, position 6
    }
    const std::uint8_t* p = data + 56;
    if (count > (size - 56) / nodeSize)
        return fail("vertex count larger than the file");
    rowLength = static_cast<std::uint32_t>(std::floor((boxMax[2] - boxMin[2]) / cellSize + 0.0001f + 1.5f));
    columnLength = static_cast<std::uint32_t>(std::floor((boxMax[0] - boxMin[0]) / cellSize + 0.0001f + 1.5f));
    if (rowLength == 0 || columnLength == 0)
        return fail("bad bounding box"); // (a box turned inside out: a cell's place is divided by these)
    vertices.resize(count);
    for (std::uint32_t i = 0; i < count; ++i, p += nodeSize)
    {
        Vertex& v = vertices[i];
        const std::uint8_t* q = p;
        if (version <= 10)
        {
            v.links[0] = ReadU32(q) & kLinkMask23;
            v.links[1] = (ReadU32(q + 2) >> 7) & kLinkMask23;
            v.links[2] = (ReadU32(q + 5) >> 6) & kLinkMask23;
            v.links[3] = (ReadU32(q + 8) >> 5) & kLinkMask23;
            q += 12;
        }
        else if (version <= 12)
        {
            v.links[0] = ReadU32(q) & kLinkMask25;
            v.links[1] = (ReadU32(q + 3) >> 1) & kLinkMask25;
            v.links[2] = (ReadU32(q + 6) >> 2) & kLinkMask25;
            v.links[3] = (ReadU32(q + 9) >> 3) & kLinkMask25;
            q += 13;
        }
        else
        {
            v.links[0] = ReadU32(q) & kLinkMask26;
            v.links[1] = (ReadU32(q + 3) >> 2) & kLinkMask26;
            v.links[2] = (ReadU32(q + 6) >> 4) & kLinkMask26;
            v.links[3] = (ReadU32(q + 9) >> 6) & kLinkMask26;
            q += 13;
        }
        v.highCover = ReadU16(q);
        q += 2;
        if (version >= 10)
        {
            v.lowCover = ReadU16(q);
            q += 2;
        }
        else
            v.lowCover = v.highCover;
        v.plane = ReadU16(q);
        q += 2;
        if (version >= 12)
        {
            v.xz = ReadU32(q);
            v.y = ReadU16(q + 4);
        }
        else
        {
            v.xz = ReadU32(q) & 0x00ffffffu; // three bytes, then y
            v.y = ReadU16(q + 3);
        }
        for (std::uint32_t& link : v.links)
            if (link >= count)
                link = kInvalidVertex; // the compiler's "no link" is all bits set
    }
    return true;
}

void LevelGraph::UnpackXz(std::uint32_t xz, float& x, float& z) const
{
    x = static_cast<float>(xz / rowLength) * cellSize + boxMin[0];
    z = static_cast<float>(xz % rowLength) * cellSize + boxMin[2];
}

bool LevelGraph::PackXz(const float position[3], std::uint32_t& xz) const
{
    const int cx = static_cast<int>(std::floor((position[0] - boxMin[0]) / cellSize + 0.5f));
    const int cz = static_cast<int>(std::floor((position[2] - boxMin[2]) / cellSize + 0.5f));
    if (cx < 0 || cz < 0 || cz >= static_cast<int>(rowLength) || cx >= static_cast<int>(columnLength))
        return false;
    xz = static_cast<std::uint32_t>(cx) * rowLength + static_cast<std::uint32_t>(cz);
    return true;
}

void LevelGraph::Position(std::uint32_t id, float out[3]) const
{
    if (!ValidVertexId(id))
    {
        out[0] = out[1] = out[2] = 0.0f;
        return;
    }
    const Vertex& v = vertices[id];
    UnpackXz(v.xz, out[0], out[2]);
    out[1] = (static_cast<float>(v.y) / 65535.0f) * factorY + boxMin[1];
}

void LevelGraph::Normal(std::uint32_t id, float out[3]) const
{
    if (!ValidVertexId(id))
    {
        out[0] = out[2] = 0.0f;
        out[1] = 1.0f;
        return;
    }
    DecompressNormal(vertices[id].plane, out);
}

float LevelGraph::PlaneY(std::uint32_t id, float x, float z) const
{
    // The plane through the vertex's position with its normal, met by a vertical line at (x, z).
    float p[3], n[3];
    Position(id, p);
    Normal(id, n);
    if (std::fabs(n[1]) < 1e-6f)
        return p[1];
    // n . (q - p) = 0 with q = (x, y, z): y = p.y - (n.x (x - p.x) + n.z (z - p.z)) / n.y
    return p[1] - (n[0] * (x - p[0]) + n[2] * (z - p[2])) / n[1];
}

bool LevelGraph::InsideBox(const float position[3]) const
{
    return position[0] >= boxMin[0] && position[0] <= boxMax[0] && position[2] >= boxMin[2] && position[2] <= boxMax[2];
}

std::uint32_t LevelGraph::VertexId(const float position[3]) const
{
    std::uint32_t xz;
    if (vertices.empty() || !PackXz(position, xz))
        return kInvalidVertex;
    auto it = std::lower_bound(vertices.begin(), vertices.end(), xz, [](const Vertex& v, std::uint32_t key) { return v.xz < key; });
    if (it == vertices.end() || it->xz != xz)
        return kInvalidVertex;
    // Several vertices in one cell (floors): the one whose ground is nearest below the position (CLevelGraph::vertex_id).
    std::uint32_t best = static_cast<std::uint32_t>(it - vertices.begin());
    float y = PlaneY(best, position[0], position[2]);
    for (++it; it != vertices.end() && it->xz == xz; ++it)
    {
        const std::uint32_t id = static_cast<std::uint32_t>(it - vertices.begin());
        const float ny = PlaneY(id, position[0], position[2]);
        if (y <= position[1])
        {
            if (ny <= position[1] && position[1] - ny < position[1] - y)
            {
                y = ny;
                best = id;
            }
        }
        else if (ny <= position[1] || ny - position[1] < y - position[1])
        {
            y = ny;
            best = id;
        }
    }
    return best;
}

float LevelGraph::Distance(std::uint32_t a, std::uint32_t b) const
{
    float pa[3], pb[3];
    Position(a, pa);
    Position(b, pb);
    const float dx = pa[0] - pb[0], dy = pa[1] - pb[1], dz = pa[2] - pb[2];
    return std::sqrt(dx * dx + dy * dy + dz * dz);
}

std::uint32_t LevelGraph::NearestVertex(const float position[3]) const
{
    std::uint32_t best = kInvalidVertex;
    float bestDist = std::numeric_limits<float>::max();
    for (std::uint32_t i = 0; i < vertices.size(); ++i)
    {
        float p[3];
        Position(i, p);
        const float dx = p[0] - position[0], dy = p[1] - position[1], dz = p[2] - position[2];
        const float d = dx * dx + dy * dy + dz * dz;
        if (d < bestDist)
        {
            bestDist = d;
            best = i;
        }
    }
    return best;
}

std::uint32_t LevelGraph::VertexNear(const float position[3]) const
{
    if (vertices.empty())
        return kInvalidVertex;
    if (const std::uint32_t id = VertexId(position); id != kInvalidVertex)
        return id;
    // The cells around, widening up to a few metres (as CLevelGraph::vertex does with its neighbourhood).
    std::uint32_t best = kInvalidVertex;
    float bestDist = std::numeric_limits<float>::max();
    for (int radius = 1; radius <= 8 && best == kInvalidVertex; ++radius)
        for (int dx = -radius; dx <= radius; ++dx)
            for (int dz = -radius; dz <= radius; ++dz)
            {
                if (std::max(std::abs(dx), std::abs(dz)) != radius)
                    continue;
                const float probe[3] = {position[0] + dx * cellSize, position[1], position[2] + dz * cellSize};
                std::uint32_t xz;
                if (!PackXz(probe, xz))
                    continue;
                auto it = std::lower_bound(vertices.begin(), vertices.end(), xz, [](const Vertex& v, std::uint32_t key) { return v.xz < key; });
                for (; it != vertices.end() && it->xz == xz; ++it)
                {
                    const std::uint32_t id = static_cast<std::uint32_t>(it - vertices.begin());
                    float p[3];
                    Position(id, p);
                    const float ex = p[0] - position[0], ey = p[1] - position[1], ez = p[2] - position[2];
                    const float d = ex * ex + ey * ey + ez * ez;
                    if (d < bestDist)
                    {
                        bestDist = d;
                        best = id;
                    }
                }
            }
    return best != kInvalidVertex ? best : NearestVertex(position);
}

namespace
{
// The search's per-vertex costs and links back, kept between searches (one set a thread) and
// marked with the search they belong to instead of being cleared, as X-Ray's graph engine keeps
// its data storage: a level graph has hundreds of thousands of cells, and clearing them for each
// search cost more than the search.
struct LevelSearchStorage
{
    std::vector<float> g;
    std::vector<std::uint32_t> came;
    std::vector<std::uint32_t> mark;
    std::uint32_t search = 0;

    void Begin(std::size_t vertices)
    {
        if (mark.size() != vertices)
        {
            g.assign(vertices, 0.0f);
            came.assign(vertices, kInvalidVertex);
            mark.assign(vertices, 0);
            search = 0;
        }
        if (++search == 0)
        {
            std::fill(mark.begin(), mark.end(), 0u);
            search = 1;
        }
    }
    float G(std::uint32_t v) const { return mark[v] == search ? g[v] : std::numeric_limits<float>::max(); }
    void Set(std::uint32_t v, float cost, std::uint32_t from)
    {
        mark[v] = search;
        g[v] = cost;
        came[v] = from;
    }
};
} // namespace

std::vector<std::uint32_t> LevelGraph::FindPath(std::uint32_t from, std::uint32_t to, std::uint32_t maxVisited) const
{
    std::vector<std::uint32_t> path;
    if (!ValidVertexId(from) || !ValidVertexId(to))
        return path;
    if (from == to)
        return {from};
    struct Node
    {
        float f;
        std::uint32_t id;
        bool operator>(const Node& o) const { return f > o.f; }
    };
    thread_local LevelSearchStorage storage;
    storage.Begin(vertices.size());
    std::vector<Node> heap;
    heap.reserve(256);
    std::priority_queue<Node, std::vector<Node>, std::greater<Node>> open(std::greater<Node>(), std::move(heap));
    storage.Set(from, 0.0f, kInvalidVertex);
    open.push({Distance(from, to), from});
    std::uint32_t visited = 0;
    while (!open.empty())
    {
        const Node n = open.top();
        open.pop();
        if (n.id == to)
        {
            for (std::uint32_t v = to; v != kInvalidVertex; v = storage.came[v])
                path.push_back(v);
            std::reverse(path.begin(), path.end());
            return path;
        }
        const float gn = storage.G(n.id);
        if (n.f > gn + Distance(n.id, to) + 1e-4f)
            continue; // a stale entry
        if (maxVisited && ++visited > maxVisited)
            break;
        for (const std::uint32_t link : vertices[n.id].links)
        {
            if (link == kInvalidVertex)
                continue;
            const float ng = gn + Distance(n.id, link);
            if (ng < storage.G(link))
            {
                storage.Set(link, ng, n.id);
                open.push({ng + Distance(link, to), link});
            }
        }
    }
    return path;
}

// --- CrossTable ----------------------------------------------------------------------------------

bool CrossTable::Read(const std::uint8_t* data, std::size_t size, bool chunked, std::string* error)
{
    auto fail = [&](const char* why) {
        if (error)
            *error = why;
        return false;
    };
    const std::uint8_t* header = data;
    const std::uint8_t* cellData = nullptr;
    std::size_t cellBytes = 0;
    if (chunked)
    {
        ByteReader r(data, size);
        const std::optional<ByteReader> h = r.Chunk(0), c = r.Chunk(1);
        if (!h || h->Size() < 44 || !c)
            return fail("not a cross table");
        header = h->Data();
        cellData = c->Data();
        cellBytes = c->Size();
    }
    else
    {
        if (size < 44)
            return fail("too short for a cross table");
        cellData = data + 44;
        cellBytes = size - 44;
    }
    // CHeader (packed 2): version u32, node count u32, graph point count u32, level guid, game guid.
    version = ReadU32(header);
    const std::uint32_t count = ReadU32(header + 4);
    gameVertexCount = ReadU32(header + 8);
    if (version < 8 || version > 13)
        return fail("unsupported cross table version");
    if (count > cellBytes / 6)
        return fail("cross table shorter than its count");
    cells.resize(count);
    for (std::uint32_t i = 0; i < count; ++i)
    {
        cells[i].gameVertex = ReadU16(cellData + i * 6);
        cells[i].distance = ReadF32(cellData + i * 6 + 2);
    }
    return true;
}

CrossTable::Cell CrossTable::Vertex(std::uint32_t levelVertex) const
{
    if (levelVertex < cells.size())
        return cells[levelVertex];
    return Cell{kInvalidGameVertex, 0.0f};
}

// --- GameGraph -----------------------------------------------------------------------------------

bool GameGraph::Read(const std::uint8_t* data, std::size_t size, std::string* error)
{
    auto fail = [&](const char* why) {
        if (error)
            *error = why;
        return false;
    };
    try
    {
        ByteReader r(data, size);
        std::uint32_t vertexCount, edgeCount, deathPointCount, levelCount;
        // Shadow of Chernobyl's patched game.graph (version 8) already has the short header; only a
        // version stored as a u32 (its next three bytes zero) means the long one.
        if (size > 4 && data[0] <= 8 && data[1] == 0 && data[2] == 0 && data[3] == 0)
        {
            // The long header: u32 version, u32 levels, u32 vertices, u32 edges, u32 death points, guid.
            version = r.U32();
            levelCount = r.U32();
            vertexCount = r.U32();
            edgeCount = r.U32();
            deathPointCount = r.U32();
            r.Read(guid, 16);
        }
        else
        {
            // Clear Sky and Call of Pripyat (9, 10): u8 version, u16 vertices, u32 edges, u32 death points, guid, u8 levels.
            version = r.U8();
            vertexCount = r.U16();
            edgeCount = r.U32();
            deathPointCount = r.U32();
            r.Read(guid, 16);
            levelCount = r.U8();
        }
        if (version < 8 || version > 13)
            return fail("unsupported game graph version");
        levels.clear();
        for (std::uint32_t i = 0; i < levelCount; ++i)
        {
            Level l;
            l.name = r.StringZ();
            r.Read(l.offset, 12);
            l.id = r.U8();
            l.section = r.StringZ();
            r.Read(l.guid, 16);
            levels[l.id] = l;
        }
        // CGameVertex (packed 1): 12 + 12 + 4 + 4 + 4 + 4 + 1 + 1 = 42 bytes.
        r.NeedItems(vertexCount, 42);
        vertices.resize(vertexCount);
        for (std::uint32_t i = 0; i < vertexCount; ++i)
        {
            Vertex& v = vertices[i];
            r.Read(v.levelPoint, 12);
            r.Read(v.gamePoint, 12);
            const std::uint32_t levelAndNode = r.U32();
            v.levelId = static_cast<std::uint8_t>(levelAndNode & 0xFF);
            v.levelVertexId = levelAndNode >> 8;
            r.Read(v.vertexTypes, 4);
            v.edgeOffset = r.U32();
            v.deathPointOffset = r.U32();
            v.edgeCount = r.U8();
            v.deathPointCount = r.U8();
        }
        // The edges and death points follow the vertices; the offsets count bytes from the vertices' start.
        const std::size_t vertexStart = r.Position() - static_cast<std::size_t>(vertexCount) * 42;
        r.NeedItems(edgeCount, 6);
        edges.resize(edgeCount);
        for (std::uint32_t i = 0; i < edgeCount; ++i)
        {
            edges[i].vertex = r.U16();
            edges[i].distance = r.F32();
        }
        r.NeedItems(deathPointCount, 20);
        deathPoints.resize(deathPointCount);
        for (std::uint32_t i = 0; i < deathPointCount; ++i)
        {
            r.Read(deathPoints[i].point, 12);
            deathPoints[i].levelVertexId = r.U32();
            deathPoints[i].distance = r.F32();
        }
        // Offsets to indexes.
        const std::size_t edgesStart = vertexStart + static_cast<std::size_t>(vertexCount) * 42;
        const std::size_t pointsStart = edgesStart + static_cast<std::size_t>(edgeCount) * 6;
        for (Vertex& v : vertices)
        {
            v.edgeOffset = v.edgeOffset >= edgesStart - vertexStart ? static_cast<std::uint32_t>((v.edgeOffset - (edgesStart - vertexStart)) / 6) : 0;
            v.deathPointOffset =
                v.deathPointOffset >= pointsStart - vertexStart ? static_cast<std::uint32_t>((v.deathPointOffset - (pointsStart - vertexStart)) / 20) : 0;
            if (v.edgeOffset + v.edgeCount > edgeCount)
                v.edgeCount = 0;
            if (v.deathPointOffset + v.deathPointCount > deathPointCount)
                v.deathPointCount = 0;
        }
        // Versions 9 and up carry every level's cross table: {u32 size (itself included), header, cells} per level, in the levels' order.
        crossTables.clear();
        if (version >= 9)
            for (const auto& [id, level] : levels)
            {
                if (r.Remaining() < 4)
                    break;
                const std::uint32_t block = r.U32();
                if (block < 4 || block - 4 > r.Remaining())
                    break;
                auto table = std::make_unique<CrossTable>();
                if (table->Read(r.Pointer(), block - 4, false))
                    crossTables[id] = std::move(table);
                r.Skip(block - 4);
            }
        return true;
    }
    catch (const std::exception& e)
    {
        if (error)
            *error = e.what();
        return false;
    }
}

const GameGraph::Edge* GameGraph::Edges(std::uint32_t vertex, std::uint32_t& count) const
{
    if (!ValidVertexId(vertex))
    {
        count = 0;
        return nullptr;
    }
    const Vertex& v = vertices[vertex];
    count = v.edgeCount;
    return count ? edges.data() + v.edgeOffset : nullptr;
}

const GameGraph::DeathPoint* GameGraph::DeathPoints(std::uint32_t vertex, std::uint32_t& count) const
{
    if (!ValidVertexId(vertex))
    {
        count = 0;
        return nullptr;
    }
    const Vertex& v = vertices[vertex];
    count = v.deathPointCount;
    return count ? deathPoints.data() + v.deathPointOffset : nullptr;
}

float GameGraph::EdgeDistance(std::uint32_t from, std::uint32_t to) const
{
    std::uint32_t count;
    const Edge* e = Edges(from, count);
    for (std::uint32_t i = 0; i < count; ++i)
        if (e[i].vertex == to)
            return e[i].distance;
    return -1.0f;
}

const GameGraph::Level* GameGraph::FindLevel(const std::string& name) const
{
    const std::string lower = Lower(name);
    for (const auto& [id, level] : levels)
        if (Lower(level.name) == lower)
            return &level;
    return nullptr;
}

const GameGraph::Level* GameGraph::LevelById(std::uint8_t id) const
{
    auto it = levels.find(id);
    return it == levels.end() ? nullptr : &it->second;
}

std::uint32_t GameGraph::SomeVertexOfLevel(std::uint8_t levelId) const
{
    for (std::uint32_t i = 0; i < vertices.size(); ++i)
        if (vertices[i].levelId == levelId)
            return i;
    return kInvalidVertex;
}

std::uint32_t GameGraph::NearestVertexOnLevel(std::uint8_t levelId, const float p[3]) const
{
    std::uint32_t best = kInvalidVertex;
    float bestDist = std::numeric_limits<float>::max();
    for (std::uint32_t i = 0; i < vertices.size(); ++i)
    {
        const Vertex& v = vertices[i];
        if (v.levelId != levelId)
            continue;
        const float dx = v.levelPoint[0] - p[0], dy = v.levelPoint[1] - p[1], dz = v.levelPoint[2] - p[2];
        const float d = dx * dx + dy * dy + dz * dz;
        if (d < bestDist)
        {
            bestDist = d;
            best = i;
        }
    }
    return best;
}

const CrossTable* GameGraph::CrossTableOf(std::uint8_t levelId) const
{
    auto it = crossTables.find(levelId);
    return it == crossTables.end() ? nullptr : it->second.get();
}

std::vector<std::uint32_t> GameGraph::FindPath(std::uint32_t from, std::uint32_t to) const { return FindPath(from, to, nullptr); }

std::vector<std::uint32_t> GameGraph::FindPath(std::uint32_t from, std::uint32_t to, const std::function<bool(std::uint32_t)>& accessible) const
{
    std::vector<std::uint32_t> path;
    if (!ValidVertexId(from) || !ValidVertexId(to))
        return path;
    if (from == to)
        return {from};
    struct Node
    {
        float d;
        std::uint32_t id;
        bool operator>(const Node& o) const { return d > o.d; }
    };
    std::vector<float> dist(vertices.size(), std::numeric_limits<float>::max());
    std::vector<std::uint32_t> came(vertices.size(), kInvalidVertex);
    std::priority_queue<Node, std::vector<Node>, std::greater<Node>> open;
    dist[from] = 0.0f;
    open.push({0.0f, from});
    while (!open.empty())
    {
        const Node n = open.top();
        open.pop();
        if (n.d > dist[n.id])
            continue;
        if (n.id == to)
        {
            for (std::uint32_t v = to; v != kInvalidVertex; v = came[v])
                path.push_back(v);
            std::reverse(path.begin(), path.end());
            return path;
        }
        std::uint32_t count;
        const Edge* e = Edges(n.id, count);
        for (std::uint32_t i = 0; i < count; ++i)
        {
            if (!ValidVertexId(e[i].vertex) || (accessible && !accessible(e[i].vertex)))
                continue;
            const float nd = n.d + e[i].distance;
            if (nd < dist[e[i].vertex])
            {
                dist[e[i].vertex] = nd;
                came[e[i].vertex] = n.id;
                open.push({nd, e[i].vertex});
            }
        }
    }
    return path;
}

// --- AiGraphs ------------------------------------------------------------------------------------

AiGraphs::AiGraphs(std::string dir) : dataDir(std::move(dir))
{
    while (!dataDir.empty() && (dataDir.back() == '/' || dataDir.back() == '\\'))
        dataDir.pop_back();
}

AiGraphs::~AiGraphs() = default;

const GameGraph* AiGraphs::Game()
{
    if (gameTried)
        return game.get();
    gameTried = true;
    Bytes bytes;
    std::string error;
    // Call of Pripyat: chunk 4 of all.spawn; Shadow of Chernobyl and Clear Sky: game.graph.
    if (ReadWholeFile(dataDir + "/spawns/all.spawn", bytes))
    {
        ByteReader r(bytes);
        if (const std::optional<ByteReader> chunk = r.Chunk(4))
        {
            auto g = std::make_unique<GameGraph>();
            if (g->Read(chunk->Data(), chunk->Size(), &error))
            {
                game = std::move(g);
                return game.get();
            }
            warnings.push_back("all.spawn's game graph: " + error);
        }
    }
    for (const char* file : {"/game.graph", "/ai/game.graph"})
        if (ReadWholeFile(dataDir + file, bytes))
        {
            auto g = std::make_unique<GameGraph>();
            if (g->Read(bytes.data(), bytes.size(), &error))
            {
                game = std::move(g);
                return game.get();
            }
            warnings.push_back(std::string(file + 1) + ": " + error);
        }
    warnings.push_back("no game graph (all.spawn chunk 4 or game.graph)");
    return nullptr;
}

const LevelGraph* AiGraphs::Level(const std::string& name)
{
    const std::string key = Lower(name);
    auto it = levelGraphs.find(key);
    if (it != levelGraphs.end())
        return it->second.get();
    std::unique_ptr<LevelGraph> graph;
    Bytes bytes;
    std::string error;
    if (ReadWholeFile(dataDir + "/levels/" + key + "/level.ai", bytes))
    {
        graph = std::make_unique<LevelGraph>();
        if (!graph->Read(bytes, &error))
        {
            warnings.push_back(key + "/level.ai: " + error);
            graph.reset();
        }
    }
    else
        warnings.push_back(key + "/level.ai: not found");
    return levelGraphs.emplace(key, std::move(graph)).first->second.get();
}

std::uint8_t AiGraphs::LevelId(const std::string& name)
{
    const GameGraph* g = Game();
    const GameGraph::Level* level = g ? g->FindLevel(name) : nullptr;
    return level ? level->id : 0xFF;
}

const CrossTable* AiGraphs::Cross(const std::string& name)
{
    const std::string key = Lower(name);
    if (const GameGraph* g = Game())
        if (const GameGraph::Level* level = g->FindLevel(key))
            if (const CrossTable* table = g->CrossTableOf(level->id))
                return table;
    auto it = crossTables.find(key);
    if (it != crossTables.end())
        return it->second.get();
    std::unique_ptr<CrossTable> table;
    Bytes bytes;
    std::string error;
    if (ReadWholeFile(dataDir + "/levels/" + key + "/level.gct", bytes))
    {
        table = std::make_unique<CrossTable>();
        if (!table->Read(bytes.data(), bytes.size(), true, &error))
        {
            warnings.push_back(key + "/level.gct: " + error);
            table.reset();
        }
    }
    return crossTables.emplace(key, std::move(table)).first->second.get();
}

std::uint16_t AiGraphs::GameVertexAt(const std::string& level, const float position[3])
{
    const LevelGraph* graph = Level(level);
    const CrossTable* table = Cross(level);
    if (!graph || !table)
        return kInvalidGameVertex;
    const std::uint32_t id = graph->VertexNear(position);
    return id == kInvalidVertex ? kInvalidGameVertex : table->Vertex(id).gameVertex;
}
} // namespace noolith::ai
