#include "NoolithData/Level.h"
#include "NoolithData/Paths.h"

#include "NoolithData/Chunks.h"
#include "NoolithData/Ogf.h"
#include "NoolithData/Text.h"
#include "NoolithData/TextureConversion.h"

#include <algorithm>
#include <atomic>
#include <thread>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <map>
#include <set>
#include <sstream>
#include <stdexcept>
#include <unordered_map>

namespace fs = std::filesystem;

namespace noolith
{
namespace
{
// Level file chunks (Common/LevelStructure.hpp)
enum : std::uint32_t
{
    fsL_HEADER = 1,
    fsL_SHADERS = 2,
    fsL_VISUALS = 3,
    fsL_LIGHT_DYNAMIC = 6,
    fsL_VB = 9,
    fsL_IB = 10,
    fsL_SWIS = 11,
};

// OGF chunks used by level visuals
enum : std::uint32_t
{
    OGF_HEADER = 1,
    OGF_SWIDATA = 6,
    OGF_TREEDEF2 = 12,
    OGF_SWICONTAINER = 20,
    OGF_GCONTAINER = 21,
};

// D3DDECLTYPE / D3DDECLUSAGE
enum : std::uint8_t
{
    T_FLOAT1 = 0, T_FLOAT2, T_FLOAT3, T_FLOAT4, T_D3DCOLOR, T_UBYTE4, T_SHORT2, T_SHORT4, T_UBYTE4N, T_SHORT2N,
    T_SHORT4N, T_USHORT2N, T_USHORT4N, T_UDEC3, T_DEC3N, T_FLOAT16_2, T_FLOAT16_4, T_UNUSED,
};
enum : std::uint8_t
{
    U_POSITION = 0, U_NORMAL = 3, U_TEXCOORD = 5, U_TANGENT = 6, U_BINORMAL = 7, U_COLOR = 10,
};

constexpr float kTreeTcScale = 1.0f / 2048.0f;  // FTreeVisual_quant = 32768 / 16
constexpr float kBaseTcScale = 32.0f / 32768.0f; // unpack_tc_base
constexpr float kLmapTcScale = 1.0f / 32768.0f;  // unpack_tc_lmap

struct Element
{
    std::uint16_t stream, offset;
    std::uint8_t type, method, usage, usageIndex;
};

struct VertexBuffer
{
    std::vector<Element> decl;
    std::uint32_t count = 0;
    std::uint32_t stride = 0;
    const std::uint8_t* data = nullptr;
};

struct IndexBuffer
{
    std::uint32_t count = 0;
    const std::uint16_t* data = nullptr; // may be unaligned: read with memcpy
};

struct SlideWindow
{
    std::uint32_t offset;
    std::uint16_t tris;
    std::uint16_t verts;
};

std::uint32_t TypeSize(std::uint8_t t)
{
    switch (t)
    {
    case T_FLOAT1: return 4;
    case T_FLOAT2: return 8;
    case T_FLOAT3: return 12;
    case T_FLOAT4: return 16;
    case T_SHORT4: case T_SHORT4N: case T_USHORT4N: case T_FLOAT16_4: return 8;
    case T_UNUSED: return 0;
    default: return 4;
    }
}

float Half(std::uint16_t h)
{
    const std::uint32_t s = (h >> 15) & 1, e = (h >> 10) & 31, m = h & 1023;
    float v;
    if (e == 0)
        v = std::ldexp(static_cast<float>(m), -24);
    else if (e == 31)
        v = m ? NAN : INFINITY;
    else
        v = std::ldexp(static_cast<float>(m | 1024), static_cast<int>(e) - 25);
    return s ? -v : v;
}

// Reads one element as D3D would hand it to a vertex shader.
void ReadElement(const std::uint8_t* p, std::uint8_t type, float out[4])
{
    out[0] = out[1] = out[2] = 0.0f;
    out[3] = 1.0f;
    auto s16 = [&](int i) { std::int16_t v; std::memcpy(&v, p + i * 2, 2); return v; };
    auto u16 = [&](int i) { std::uint16_t v; std::memcpy(&v, p + i * 2, 2); return v; };
    switch (type)
    {
    case T_FLOAT1: case T_FLOAT2: case T_FLOAT3: case T_FLOAT4:
        std::memcpy(out, p, TypeSize(type));
        break;
    case T_D3DCOLOR: // ARGB dword -> (R, G, B, A)
        out[0] = p[2] / 255.0f; out[1] = p[1] / 255.0f; out[2] = p[0] / 255.0f; out[3] = p[3] / 255.0f;
        break;
    case T_UBYTE4:
        for (int i = 0; i < 4; ++i) out[i] = p[i];
        break;
    case T_UBYTE4N:
        for (int i = 0; i < 4; ++i) out[i] = p[i] / 255.0f;
        break;
    case T_SHORT2: out[0] = s16(0); out[1] = s16(1); break;
    case T_SHORT4: for (int i = 0; i < 4; ++i) out[i] = s16(i); break;
    case T_SHORT2N: out[0] = s16(0) / 32767.0f; out[1] = s16(1) / 32767.0f; break;
    case T_SHORT4N: for (int i = 0; i < 4; ++i) out[i] = s16(i) / 32767.0f; break;
    case T_USHORT2N: out[0] = u16(0) / 65535.0f; out[1] = u16(1) / 65535.0f; break;
    case T_USHORT4N: for (int i = 0; i < 4; ++i) out[i] = u16(i) / 65535.0f; break;
    case T_FLOAT16_2: out[0] = Half(u16(0)); out[1] = Half(u16(1)); break;
    case T_FLOAT16_4: for (int i = 0; i < 4; ++i) out[i] = Half(u16(i)); break;
    default: break;
    }
}

void Normalize3(float* v)
{
    const float l = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    if (l > 1e-12f)
        for (int i = 0; i < 3; ++i)
            v[i] /= l;
}

NmeshVertex DecodeVertex(const VertexBuffer& vb, std::uint32_t index, bool tree)
{
    const std::uint8_t* base = vb.data + static_cast<std::size_t>(index) * vb.stride;
    float pos[4] = {0, 0, 0, 1}, nrm[4] = {0.5f, 1, 0.5f, 1}, tan[4] = {1, 0.5f, 0.5f, 0}, bin[4] = {0.5f, 0.5f, 1, 0};
    float tc0[4] = {}, tc1[4] = {}, col[4] = {1, 1, 1, 1};
    std::uint8_t tc0Type = T_UNUSED, tc1Type = T_UNUSED, nType = T_UNUSED, tType = T_UNUSED;
    bool hasTc1 = false, hasColor = false;
    for (const Element& e : vb.decl)
    {
        const std::uint8_t* p = base + e.offset;
        switch (e.usage)
        {
        case U_POSITION: ReadElement(p, e.type, pos); break;
        case U_NORMAL: ReadElement(p, e.type, nrm); nType = e.type; break;
        case U_TANGENT: ReadElement(p, e.type, tan); tType = e.type; break;
        case U_BINORMAL: ReadElement(p, e.type, bin); break;
        case U_TEXCOORD:
            if (e.usageIndex == 0) { ReadElement(p, e.type, tc0); tc0Type = e.type; }
            else if (e.usageIndex == 1) { ReadElement(p, e.type, tc1); tc1Type = e.type; hasTc1 = true; }
            break;
        case U_COLOR:
            if (e.usageIndex == 0) { ReadElement(p, e.type, col); hasColor = true; }
            break;
        default: break;
        }
    }

    auto unpackDir = [](const float* v, std::uint8_t type, float out[3]) {
        if (type == T_D3DCOLOR || type == T_UBYTE4N)
            for (int i = 0; i < 3; ++i) out[i] = v[i] * 2.0f - 1.0f;
        else
            for (int i = 0; i < 3; ++i) out[i] = v[i];
        Normalize3(out);
    };
    float n[3], t[3], b[3];
    unpackDir(nrm, nType == T_UNUSED ? std::uint8_t(T_D3DCOLOR) : nType, n);
    unpackDir(tan, tType == T_UNUSED ? std::uint8_t(T_D3DCOLOR) : tType, t);
    unpackDir(bin, tType == T_UNUSED ? std::uint8_t(T_D3DCOLOR) : tType, b);

    float u = 0, v = 0;
    if (tree && (tc0Type == T_SHORT4 || tc0Type == T_SHORT2))
    {
        u = tc0[0] * kTreeTcScale;
        v = tc0[1] * kTreeTcScale;
    }
    else if (tc0Type == T_SHORT2 || tc0Type == T_SHORT4)
    {
        // (tc + (T.w, B.w)) * 32/32768: the tangent/binormal alpha hold the fractional part
        const float du = tType == T_D3DCOLOR ? tan[3] : 0.0f;
        const float dv = tType == T_D3DCOLOR ? bin[3] : 0.0f;
        u = (tc0[0] + du) * kBaseTcScale;
        v = (tc0[1] + dv) * kBaseTcScale;
    }
    else
    {
        u = tc0[0];
        v = tc0[1];
    }

    float lu = u, lv = v;
    if (hasTc1)
    {
        if (tc1Type == T_SHORT2 || tc1Type == T_SHORT4)
        {
            lu = tc1[0] * kLmapTcScale;
            lv = tc1[1] * kLmapTcScale;
        }
        else
        {
            lu = tc1[0];
            lv = tc1[1];
        }
    }

    NmeshVertex out{};
    const Vec3 P = ToUnreal(pos[0], pos[1], pos[2]);
    const Vec3 N = ToUnrealDir(n[0], n[1], n[2]);
    const Vec3 T = ToUnrealDir(t[0], t[1], t[2]);
    const Vec3 B = ToUnrealDir(b[0], b[1], b[2]);
    out.position[0] = P.x; out.position[1] = P.y; out.position[2] = P.z;
    out.normal[0] = N.x; out.normal[1] = N.y; out.normal[2] = N.z;
    out.tangent[0] = T.x; out.tangent[1] = T.y; out.tangent[2] = T.z;
    const float c[3] = {N.y * T.z - N.z * T.y, N.z * T.x - N.x * T.z, N.x * T.y - N.y * T.x};
    out.tangent[3] = (c[0] * B.x + c[1] * B.y + c[2] * B.z) < 0.0f ? -1.0f : 1.0f;
    out.uv0[0] = u; out.uv0[1] = v;
    out.uv1[0] = lu; out.uv1[1] = lv;
    auto byte = [](float f) { return static_cast<std::uint8_t>(std::clamp(std::lround(f * 255.0f), 0L, 255L)); };
    out.color[0] = hasColor ? byte(col[0]) : 255;
    out.color[1] = hasColor ? byte(col[1]) : 255;
    out.color[2] = hasColor ? byte(col[2]) : 255;
    out.color[3] = nType == T_D3DCOLOR ? byte(nrm[3]) : 255; // hemi occlusion
    return out;
}

struct Geometry
{
    Bytes file;
    std::vector<VertexBuffer> vbs;
    std::vector<IndexBuffer> ibs;
    std::vector<std::vector<SlideWindow>> swis;
};

void LoadGeometry(Geometry& g)
{
    const ByteReader root(g.file);
    {
        ByteReader r = root.RequireChunk(fsL_VB, "level.geom VB");
        const std::uint32_t count = r.U32();
        g.vbs.resize(count);
        for (VertexBuffer& vb : g.vbs)
        {
            for (int guard = 0; guard < 64; ++guard)
            {
                Element e;
                e.stream = r.U16();
                e.offset = r.U16();
                e.type = r.U8();
                e.method = r.U8();
                e.usage = r.U8();
                e.usageIndex = r.U8();
                if (e.stream == 0xFF || e.type == T_UNUSED)
                    break;
                vb.decl.push_back(e);
                vb.stride = std::max<std::uint32_t>(vb.stride, e.offset + TypeSize(e.type));
            }
            vb.count = r.U32();
            vb.data = r.Pointer();
            r.Skip(static_cast<std::size_t>(vb.count) * vb.stride);
        }
    }
    {
        ByteReader r = root.RequireChunk(fsL_IB, "level.geom IB");
        const std::uint32_t count = r.U32();
        g.ibs.resize(count);
        for (IndexBuffer& ib : g.ibs)
        {
            ib.count = r.U32();
            ib.data = reinterpret_cast<const std::uint16_t*>(r.Pointer());
            r.Skip(static_cast<std::size_t>(ib.count) * 2);
        }
    }
    if (auto r = root.Chunk(fsL_SWIS))
    {
        const std::uint32_t count = r->U32();
        g.swis.resize(count);
        for (auto& swi : g.swis)
        {
            r->Skip(16);
            const std::uint32_t n = r->U32();
            swi.resize(n);
            for (SlideWindow& w : swi)
            {
                w.offset = r->U32();
                w.tris = r->U16();
                w.verts = r->U16();
            }
        }
    }
}

std::uint16_t IndexAt(const IndexBuffer& ib, std::uint32_t i)
{
    std::uint16_t v;
    std::memcpy(&v, ib.data + i, 2);
    return v;
}

// Extracts vertices [vBase, vBase + vCount) and triangles [iStart, iStart + triCount * 3) as a mesh.
Mesh ExtractMesh(const Geometry& g, std::uint32_t vbId, std::uint32_t vBase, std::uint32_t vCount, std::uint32_t ibId,
    std::uint32_t iStart, std::uint32_t triCount, bool tree, const MeshMaterial& material)
{
    if (vbId >= g.vbs.size() || ibId >= g.ibs.size())
        throw std::runtime_error("geometry container out of range");
    const VertexBuffer& vb = g.vbs[vbId];
    const IndexBuffer& ib = g.ibs[ibId];
    if (static_cast<std::uint64_t>(vBase) + vCount > vb.count || static_cast<std::uint64_t>(iStart) + triCount * 3ull > ib.count)
        throw std::runtime_error("geometry range out of bounds");

    Mesh m;
    m.vertices.reserve(vCount);
    for (std::uint32_t i = 0; i < vCount; ++i)
        m.vertices.push_back(DecodeVertex(vb, vBase + i, tree));
    m.indices.reserve(triCount * 3);
    for (std::uint32_t i = 0; i < triCount * 3; ++i)
    {
        const std::uint16_t idx = IndexAt(ib, iStart + i);
        if (idx >= vCount)
            throw std::runtime_error("index outside the visual's vertices");
        m.indices.push_back(idx);
    }
    m.sections.push_back({0, static_cast<std::uint32_t>(m.indices.size()), 0});
    m.materials.push_back(material);
    m.flags = NmeshFlagLightmapUv | NmeshFlagVertexColor;
    return m;
}

std::pair<int, int> CellOf(float x, float y, float cellSize)
{
    return {static_cast<int>(std::floor(x / cellSize)), static_cast<int>(std::floor(y / cellSize))};
}

std::string FloatList(const float* v, int n)
{
    std::string s;
    char buf[32];
    for (int i = 0; i < n; ++i)
    {
        std::snprintf(buf, sizeof buf, "%s%.6g", i ? "," : "", static_cast<double>(v[i]));
        s += buf;
    }
    return s;
}

// Runs fn(i) for i in [0, count) on all cores.
template <typename Fn>
void ParallelFor(std::size_t count, Fn fn)
{
    std::atomic<std::size_t> next{0};
    auto worker = [&]() {
        for (std::size_t i = next++; i < count; i = next++)
            fn(i);
    };
    const unsigned n = std::max(1u, std::min<unsigned>(std::thread::hardware_concurrency(), static_cast<unsigned>(count)));
    std::vector<std::thread> pool;
    for (unsigned t = 1; t < n; ++t)
        pool.emplace_back(worker);
    worker();
    for (auto& t : pool)
        t.join();
}

bool WriteFile(const fs::path& path, const Bytes& data, LevelWriteReport& report)
{
    fs::create_directories(path.parent_path());
    std::ofstream f(path, std::ios::binary);
    f.write(reinterpret_cast<const char*>(data.data()), static_cast<std::streamsize>(data.size()));
    report.files++;
    report.bytes += data.size();
    return static_cast<bool>(f);
}
} // namespace

std::vector<std::string> ListLevels(const VirtualFileSystem& vfs)
{
    std::set<std::string> names;
    for (const auto& [path, file] : vfs.Files())
        if (WildcardMatch("levels\\*\\level", path))
        {
            const std::string rest = path.substr(7);
            if (rest.find('\\') == rest.rfind('\\'))
                names.insert(rest.substr(0, rest.find('\\')));
        }
    return {names.begin(), names.end()};
}

LevelData ReadLevel(const VirtualFileSystem& vfs, const std::string& levelNameIn, float cellSize)
{
    LevelData level;
    level.name = NormalizeGamePath(levelNameIn);
    const std::string dir = "levels\\" + level.name + "\\";

    const VfsFile* levelFile = vfs.Find(dir + "level");
    const VfsFile* geomFile = vfs.Find(dir + "level.geom");
    if (!levelFile || !geomFile)
        throw std::runtime_error("level " + level.name + " is missing its level or level.geom file");

    const Bytes levelBytes = vfs.Read(*levelFile);
    const ByteReader root(levelBytes);
    if (auto h = root.Chunk(fsL_HEADER))
        level.xrlcVersion = h->U16();

    // Shaders: "shader/texture1,texture2"; entry 0 is reserved.
    std::vector<MeshMaterial> shaders;
    {
        ByteReader r = root.RequireChunk(fsL_SHADERS, "shaders");
        const std::uint32_t count = r.U32();
        for (std::uint32_t i = 0; i < count; ++i)
        {
            const std::string entry = r.StringZ();
            const auto slash = entry.find('/');
            if (entry.empty() || slash == std::string::npos)
            {
                shaders.push_back(MeshMaterial{});
                continue;
            }
            // Lightmap names ("lmap#1_1") live in the level folder.
            std::string textures;
            std::size_t start = slash + 1;
            while (start <= entry.size())
            {
                std::size_t comma = entry.find(',', start);
                if (comma == std::string::npos)
                    comma = entry.size();
                std::string t = entry.substr(start, comma - start);
                if (!t.empty())
                {
                    const std::string lower = NormalizeGamePath(t);
                    if (vfs.Find(dir + lower + ".dds") || lower.rfind("lmap#", 0) == 0)
                        t = dir + lower;
                    textures += (textures.empty() ? "" : ",") + t;
                }
                start = comma + 1;
            }
            shaders.push_back(MakeMaterial(entry.substr(0, slash), textures));
        }
    }

    Geometry geom;
    geom.file = vfs.Read(*geomFile);
    LoadGeometry(geom);

    // Visuals
    std::map<std::pair<int, int>, Mesh> cells;
    std::map<std::string, std::size_t> treeIndex;
    ByteReader visuals = root.RequireChunk(fsL_VISUALS, "visuals");
    for (std::uint32_t id = 0;; ++id)
    {
        auto v = visuals.Chunk(id);
        if (!v)
            break;
        ++level.visualsTotal;
        try
        {
            ByteReader h = v->RequireChunk(OGF_HEADER, "OGF_HEADER");
            h.U8();
            const OgfType type = static_cast<OgfType>(h.U8());
            const std::uint16_t shaderId = h.U16();
            if (type != OgfType::Normal && type != OgfType::Progressive && type != OgfType::TreeSt && type != OgfType::TreePm)
            {
                if (type != OgfType::Hierarchy && type != OgfType::Lod)
                    ++level.visualsSkipped;
                continue; // hierarchies and LOD billboards only group other visuals
            }
            auto gc = v->Chunk(OGF_GCONTAINER);
            if (!gc)
            {
                ++level.visualsSkipped;
                continue;
            }
            const std::uint32_t vbId = gc->U32(), vBase = gc->U32(), vCount = gc->U32();
            const std::uint32_t ibId = gc->U32(), iBase = gc->U32(), iCount = gc->U32();
            std::uint32_t iStart = iBase, tris = iCount / 3;

            if (type == OgfType::Progressive)
            {
                if (auto swi = v->Chunk(OGF_SWIDATA))
                {
                    swi->Skip(16);
                    if (swi->U32() > 0)
                    {
                        iStart = iBase + swi->U32();
                        tris = swi->U16();
                    }
                }
            }
            else if (type == OgfType::TreePm)
            {
                if (auto sc = v->Chunk(OGF_SWICONTAINER))
                {
                    const std::uint32_t swiId = sc->U32();
                    if (swiId < geom.swis.size() && !geom.swis[swiId].empty())
                    {
                        iStart = iBase + geom.swis[swiId][0].offset;
                        tris = geom.swis[swiId][0].tris;
                    }
                }
            }

            const MeshMaterial& material = shaderId < shaders.size() ? shaders[shaderId] : MeshMaterial{};
            const bool tree = type == OgfType::TreeSt || type == OgfType::TreePm;

            if (tree)
            {
                ByteReader td = v->RequireChunk(OGF_TREEDEF2, "OGF_TREEDEF2");
                float m[16];
                td.Read(m, sizeof m);
                char key[160];
                std::snprintf(key, sizeof key, "%u:%u:%u:%u:%u:%u:%u", vbId, vBase, vCount, ibId, iStart, tris, shaderId);
                auto it = treeIndex.find(key);
                if (it == treeIndex.end())
                {
                    LevelTreeGroup group;
                    group.mesh = ExtractMesh(geom, vbId, vBase, vCount, ibId, iStart, tris, true, material);
                    group.mesh.flags &= ~static_cast<std::uint32_t>(NmeshFlagLightmapUv);
                    it = treeIndex.emplace(key, level.trees.size()).first;
                    level.trees.push_back(std::move(group));
                }
                // X-Ray rows i (0-2), j (4-6), k (8-10), c (12-14); Unreal rows X = perm(k), Y = perm(i), Z = perm(j)
                auto perm = [&](int o, float s) { return std::array<float, 3>{m[o + 2] * s, m[o] * s, m[o + 1] * s}; };
                const auto X = perm(8, 1), Y = perm(0, 1), Z = perm(4, 1), T = perm(12, 100.0f);
                level.trees[it->second].instances.push_back(
                    {X[0], X[1], X[2], Y[0], Y[1], Y[2], Z[0], Z[1], Z[2], T[0], T[1], T[2]});
            }
            else
            {
                Mesh part = ExtractMesh(geom, vbId, vBase, vCount, ibId, iStart, tris, false, material);
                float mn[3], mx[3];
                ComputeBounds(part, mn, mx);
                cells[CellOf((mn[0] + mx[0]) * 0.5f, (mn[1] + mx[1]) * 0.5f, cellSize)].Append(part);
            }
        }
        catch (const std::exception& e)
        {
            ++level.visualsSkipped;
            if (level.warnings.size() < 50)
                level.warnings.push_back("visual " + std::to_string(id) + ": " + e.what());
        }
    }
    for (auto& [xy, mesh] : cells)
        level.cells.push_back({xy.first, xy.second, std::move(mesh)});
    ParallelFor(level.cells.size(), [&](std::size_t i) { level.cells[i].mesh.MergeSections(); });

    // Collision (level.cform): header {version, vertcount, facecount, aabb}, Fvector[], TRI{u32 v[3], u32 data}[]
    if (const VfsFile* cformFile = vfs.Find(dir + "level.cform"))
    {
        const Bytes cform = vfs.Read(*cformFile);
        ByteReader r(cform);
        r.U32();
        const std::uint32_t vcount = r.U32();
        const std::uint32_t fcount = r.U32();
        r.Skip(24);
        std::vector<Vec3> verts(vcount);
        for (Vec3& v : verts)
        {
            float p[3];
            r.Read(p, 12);
            v = ToUnreal(p[0], p[1], p[2]);
        }
        struct CellBuild
        {
            Mesh mesh;
            std::unordered_map<std::uint32_t, std::uint32_t> remap;
            std::map<std::uint32_t, std::vector<std::uint32_t>> byMaterial; // game material index -> indices
        };
        std::map<std::pair<int, int>, CellBuild> collisionCells;
        for (std::uint32_t f = 0; f < fcount; ++f)
        {
            std::uint32_t tri[4];
            r.Read(tri, 16);
            if (tri[0] >= vcount || tri[1] >= vcount || tri[2] >= vcount)
                continue;
            const float cx = (verts[tri[0]].x + verts[tri[1]].x + verts[tri[2]].x) / 3.0f;
            const float cy = (verts[tri[0]].y + verts[tri[1]].y + verts[tri[2]].y) / 3.0f;
            CellBuild& cell = collisionCells[CellOf(cx, cy, cellSize)];
            for (int k = 0; k < 3; ++k)
            {
                auto [it, inserted] = cell.remap.emplace(tri[k], static_cast<std::uint32_t>(cell.mesh.vertices.size()));
                if (inserted)
                {
                    NmeshVertex vx{};
                    vx.position[0] = verts[tri[k]].x;
                    vx.position[1] = verts[tri[k]].y;
                    vx.position[2] = verts[tri[k]].z;
                    vx.normal[2] = 1.0f;
                    vx.tangent[0] = vx.tangent[3] = 1.0f;
                    cell.mesh.vertices.push_back(vx);
                }
                // CDB::TRI: material:14 (the game material id; the game turns it into an index on load,
                // CLevel::Load_GameSpecific_CFORM), suppress_shadows:1, suppress_wm:1, sector:16
                cell.byMaterial[tri[3] & 0x3FFFu].push_back(it->second);
            }
        }
        // One section per game material ("gamemtl:<id>"), so footsteps and detail placement can
        // tell what a triangle is made of.
        for (auto& [xy, cell] : collisionCells)
        {
            cell.mesh.flags = NmeshFlagCollisionOnly;
            for (auto& [mtl, indices] : cell.byMaterial)
            {
                MeshMaterial m;
                m.shader = "gamemtl:" + std::to_string(mtl);
                const std::uint32_t first = static_cast<std::uint32_t>(cell.mesh.indices.size());
                cell.mesh.indices.insert(cell.mesh.indices.end(), indices.begin(), indices.end());
                cell.mesh.sections.push_back({first, static_cast<std::uint32_t>(indices.size()),
                    static_cast<std::uint32_t>(cell.mesh.materials.size())});
                cell.mesh.materials.push_back(m);
            }
            level.collision.push_back({xy.first, xy.second, std::move(cell.mesh)});
        }
    }

    // Static lights: u32 controller + Flight {type, diffuse, specular, ambient, position, direction, range, ...}
    if (auto lights = root.Chunk(fsL_LIGHT_DYNAMIC))
    {
        constexpr std::size_t kElement = 4 + 104;
        const std::size_t count = lights->Size() / kElement;
        for (std::size_t i = 0; i < count; ++i)
        {
            ByteReader e = lights->Sub(kElement);
            LevelLight l;
            l.controller = e.U32();
            l.type = e.U32();
            float diffuse[4];
            e.Read(diffuse, 16);
            e.Skip(32); // specular, ambient
            float pos[3], direction[3];
            e.Read(pos, 12);
            e.Read(direction, 12);
            l.range = e.F32() * 100.0f;
            l.color[0] = diffuse[0];
            l.color[1] = diffuse[1];
            l.color[2] = diffuse[2];
            const Vec3 P = ToUnreal(pos[0], pos[1], pos[2]);
            const Vec3 D = ToUnrealDir(direction[0], direction[1], direction[2]);
            l.position[0] = P.x; l.position[1] = P.y; l.position[2] = P.z;
            l.direction[0] = D.x; l.direction[1] = D.y; l.direction[2] = D.z;
            level.lights.push_back(l);
        }
    }
    return level;
}

LevelWriteReport WriteLevel(const LevelData& level, const fs::path& outRoot, bool writeGlb)
{
    LevelWriteReport report;
    const fs::path dir = outRoot / "levels" / PathFromUtf8(level.name);
    fs::create_directories(dir);

    // Encode every file on all cores; the writing below stays in order.
    std::vector<Bytes> cellFiles(level.cells.size()), cellGlbs(writeGlb ? level.cells.size() : 0);
    std::vector<Bytes> treeFiles(level.trees.size()), treeGlbs(writeGlb ? level.trees.size() : 0);
    std::vector<Bytes> collisionFiles(level.collision.size());
    const std::size_t nCells = level.cells.size(), nTrees = level.trees.size();
    ParallelFor(nCells + nTrees + level.collision.size(), [&](std::size_t i) {
        if (i < nCells)
        {
            cellFiles[i] = WriteNmesh(level.cells[i].mesh);
            if (writeGlb)
                cellGlbs[i] = WriteGlb(level.cells[i].mesh);
        }
        else if (i < nCells + nTrees)
        {
            treeFiles[i - nCells] = WriteNmesh(level.trees[i - nCells].mesh);
            if (writeGlb)
                treeGlbs[i - nCells] = WriteGlb(level.trees[i - nCells].mesh);
        }
        else
            collisionFiles[i - nCells - nTrees] = WriteNmesh(level.collision[i - nCells - nTrees].mesh);
    });

    std::ostringstream json;
    json << "{\n  \"format\": \"noolith-level\",\n  \"version\": 1,\n  \"name\": \"" << JsonEscape(level.name)
         << "\",\n  \"xrlcVersion\": " << level.xrlcVersion << ",\n  \"cells\": [";
    bool first = true;
    for (std::size_t ci = 0; ci < level.cells.size(); ++ci)
    {
        const LevelCell& c = level.cells[ci];
        const std::string name = "cell_" + std::to_string(c.x) + "_" + std::to_string(c.y);
        WriteFile(dir / (name + ".nmesh"), cellFiles[ci], report);
        if (writeGlb)
            WriteFile(dir / (name + ".glb"), cellGlbs[ci], report);
        float mn[3], mx[3];
        ComputeBounds(c.mesh, mn, mx);
        json << (first ? "\n" : ",\n") << "    {\"mesh\": \"" << name << ".nmesh\", \"triangles\": " << c.mesh.TriangleCount()
             << ", \"min\": [" << FloatList(mn, 3) << "], \"max\": [" << FloatList(mx, 3) << "]}";
        report.triangles += c.mesh.TriangleCount();
        first = false;
    }
    json << "\n  ],\n  \"trees\": [";
    first = true;
    for (std::size_t i = 0; i < level.trees.size(); ++i)
    {
        const LevelTreeGroup& t = level.trees[i];
        const std::string name = "tree_" + std::to_string(i);
        WriteFile(dir / (name + ".nmesh"), treeFiles[i], report);
        if (writeGlb)
            WriteFile(dir / (name + ".glb"), treeGlbs[i], report);
        json << (first ? "\n" : ",\n") << "    {\"mesh\": \"" << name << ".nmesh\", \"instances\": [";
        for (std::size_t k = 0; k < t.instances.size(); ++k)
            json << (k ? "," : "") << "[" << FloatList(t.instances[k].data(), 12) << "]";
        json << "]}";
        report.triangles += t.mesh.TriangleCount() * t.instances.size();
        report.treeInstances += t.instances.size();
        first = false;
    }
    json << "\n  ],\n  \"collision\": [";
    first = true;
    for (std::size_t ci = 0; ci < level.collision.size(); ++ci)
    {
        const LevelCell& c = level.collision[ci];
        const std::string name = "collision_" + std::to_string(c.x) + "_" + std::to_string(c.y);
        WriteFile(dir / (name + ".nmesh"), collisionFiles[ci], report);
        json << (first ? "" : ",") << "\n    \"" << name << ".nmesh\"";
        report.collisionTriangles += c.mesh.TriangleCount();
        first = false;
    }
    json << "\n  ],\n  \"lights\": [";
    first = true;
    for (const LevelLight& l : level.lights)
    {
        json << (first ? "\n" : ",\n") << "    {\"type\": " << l.type << ", \"color\": [" << FloatList(l.color, 3)
             << "], \"position\": [" << FloatList(l.position, 3) << "], \"direction\": [" << FloatList(l.direction, 3)
             << "], \"range\": " << l.range << ", \"controller\": " << l.controller << "}";
        first = false;
    }
    json << "\n  ]\n}\n";
    const std::string text = json.str();
    WriteFile(dir / "level.json", Bytes(text.begin(), text.end()), report);
    return report;
}
} // namespace noolith
