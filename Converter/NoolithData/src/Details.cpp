#include "NoolithData/Details.h"
#include "NoolithData/Mesh.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace noolith
{
namespace
{
constexpr float kSlotSize = 2.0f; // metres (DETAIL_SLOT_SIZE)
constexpr std::uint8_t kEmpty = 0x3F;

// xrCore CRandom (MSVC rand())
struct XrRandom
{
    std::int32_t hold;
    explicit XrRandom(std::int32_t seed) : hold(seed) {}
    std::int32_t I() { return (hold = hold * 214013 + 2531011) >> 16 & 0x7fff; }
    std::int32_t I(std::int32_t max) { return I() % max; }
    float F() { return float(I()) / 32767.0f; }
    float F(float min, float max) { return min + F() * (max - min); }
    float Fs(float range) { return F(-range, range); }
};

// DetailManager.cpp bwdithermap(2, ...)
void BwDitherMap(int magic[16][16])
{
    static const int magic4x4[4][4] = {{0, 14, 3, 13}, {11, 5, 8, 6}, {12, 2, 15, 1}, {7, 9, 4, 10}};
    const float N = 255.0f / (2 - 1);
    const float magicfact = (N - 1) / 16;
    for (int i = 0; i < 4; i++)
        for (int j = 0; j < 4; j++)
            for (int k = 0; k < 4; k++)
                for (int l = 0; l < 4; l++)
                    magic[4 * k + i][4 * l + j] =
                        (int)(0.5 + magic4x4[i][j] * magicfact + (magic4x4[k][l] / 16.) * magicfact);
}

float Interpolate(const float* base, std::uint32_t x, std::uint32_t y, std::uint32_t size)
{
    const float f = float(size);
    const float fx = float(x) / f, ifx = 1.f - fx;
    const float fy = float(y) / f, ify = 1.f - fy;
    const float c01 = base[0] * ifx + base[1] * fx;
    const float c23 = base[2] * ifx + base[3] * fx;
    const float c02 = base[0] * ify + base[2] * fy;
    const float c13 = base[1] * ify + base[3] * fy;
    const float cx = ify * c01 + fy * c23;
    const float cy = ifx * c02 + fx * c13;
    return (cx + cy) / 2;
}

bool InterpolateAndDither(const float* alpha255, std::uint32_t x, std::uint32_t y, std::uint32_t sx, std::uint32_t sy,
    std::uint32_t size, const int dither[16][16])
{
    x = std::min(x, size - 1);
    y = std::min(y, size - 1);
    int c = static_cast<int>(std::floor(Interpolate(alpha255, x, y, size) + .5f));
    c = std::clamp(c, 0, 255);
    const std::uint32_t row = (y + sy) % 16;
    const std::uint32_t col = (x + sx) % 16;
    return c > dither[col][row];
}
} // namespace

void DetailData::Load(const Bytes& data)
{
    m_objects.clear();
    m_slots.clear();
    const ByteReader root(data);

    ByteReader header = root.RequireChunk(0, "details header");
    const std::uint32_t version = header.U32();
    if (version != 3)
        throw std::runtime_error("unsupported level.details version " + std::to_string(version));
    const std::uint32_t objectCount = header.U32();
    m_offsX = static_cast<std::int32_t>(header.U32());
    m_offsZ = static_cast<std::int32_t>(header.U32());
    m_sizeX = header.U32();
    m_sizeZ = header.U32();

    ByteReader objects = root.RequireChunk(1, "details objects");
    // Slots name objects with 6 bits, 0x3F meaning none, so only the first 63 can be used.
    for (std::uint32_t i = 0; i < std::min<std::uint32_t>(objectCount, kEmpty); ++i)
    {
        auto c = objects.Chunk(i);
        if (!c)
        {
            m_objects.emplace_back();
            continue;
        }
        DetailObject o;
        o.shader = c->StringZ();
        o.texture = c->StringZ();
        o.flags = c->U32();
        o.minScale = c->F32();
        o.maxScale = c->F32();
        const std::uint32_t nv = c->U32();
        const std::uint32_t ni = c->U32();
        c->NeedItems(nv, 20); // fvfVertexIn
        o.vertices.resize(nv);
        for (auto& v : o.vertices)
        {
            float p[5];
            c->Read(p, sizeof p); // fvfVertexIn: Fvector P, float u, v
            const Vec3 u = ToUnreal(p[0], p[1], p[2]);
            v = {u.x, u.y, u.z, p[3], p[4]};
        }
        o.indices = c->Array<std::uint16_t>(ni);
        for (std::uint16_t& idx : o.indices)
            if (idx >= nv)
                idx = 0;
        m_objects.push_back(std::move(o));
    }

    ByteReader slots = root.RequireChunk(2, "details slots");
    const std::size_t count = static_cast<std::size_t>(m_sizeX) * m_sizeZ;
    if (m_sizeX != 0 && count / m_sizeX != m_sizeZ)
        throw std::runtime_error("level.details: bad slot grid");
    slots.NeedItems(count, 16); // DetailSlot
    m_slots.resize(count);
    for (Slot& s : m_slots)
    {
        const std::uint32_t lo = slots.U32(), hi = slots.U32();
        std::uint16_t pal[4];
        slots.Read(pal, 8);
        s.yBase = float(lo & 0xFFF) * 0.2f - 200.0f;
        s.yHeight = float((lo >> 12) & 0xFF) * 0.1f;
        s.id[0] = (lo >> 20) & 0x3F;
        s.id[1] = (lo >> 26) & 0x3F;
        s.id[2] = hi & 0x3F;
        s.id[3] = (hi >> 6) & 0x3F;
        s.sun = float((hi >> 12) & 0xF) / 15.0f;
        s.hemi = float((hi >> 16) & 0xF) / 15.0f;
        for (int p = 0; p < 4; ++p)
        {
            for (int k = 0; k < 4; ++k)
                s.alpha[p][k] = 255.0f * float((pal[p] >> (4 * k)) & 0xF) / 15.0f;
            // process_pallete: an all-zero density map empties the part
            if (pal[p] == 0)
                s.id[p] = kEmpty;
            if (s.id[p] != kEmpty && s.id[p] >= m_objects.size())
                s.id[p] = kEmpty;
        }
    }
    BwDitherMap(m_dither);
}

// Our slot (sx, sy) is X-Ray slot (x = sy, z = sx): Unreal X is X-Ray z, Unreal Y is X-Ray x.
const DetailData::Slot* DetailData::At(int sx, int sy) const
{
    const int dbX = sy + m_offsX;
    const int dbZ = sx + m_offsZ;
    if (dbX < 0 || dbZ < 0 || dbX >= static_cast<int>(m_sizeX) || dbZ >= static_cast<int>(m_sizeZ))
        return nullptr;
    return &m_slots[static_cast<std::size_t>(dbZ) * m_sizeX + dbX];
}

bool DetailData::GetSlot(int sx, int sy, SlotData& out) const
{
    const Slot* s = At(sx, sy);
    if (!s)
        return false;
    out.xrX = sy;
    out.xrZ = sx;
    out.yBase = s->yBase;
    out.yHeight = s->yHeight;
    for (int p = 0; p < 4; ++p)
    {
        out.id[p] = s->id[p];
        for (int k = 0; k < 4; ++k)
            out.alpha[p][k] = s->alpha[p][k];
    }
    out.sun = s->sun;
    out.hemi = s->hemi;
    return true;
}

bool DetailData::SlotRange(int& minX, int& minY, int& maxX, int& maxY) const
{
    if (m_slots.empty())
        return false;
    minX = -m_offsZ;
    maxX = static_cast<int>(m_sizeZ) - m_offsZ - 1;
    minY = -m_offsX;
    maxY = static_cast<int>(m_sizeX) - m_offsX - 1;
    return true;
}

bool DetailData::SlotEmpty(int sx, int sy) const
{
    const Slot* s = At(sx, sy);
    return !s || (s->id[0] == kEmpty && s->id[1] == kEmpty && s->id[2] == kEmpty && s->id[3] == kEmpty);
}

void DetailData::SlotHeight(int sx, int sy, float& bottom, float& top) const
{
    const Slot* s = At(sx, sy);
    bottom = s ? s->yBase * 100.0f : 0.0f;
    top = s ? (s->yBase + s->yHeight) * 100.0f : 0.0f;
}

void DetailData::GenerateSlot(int sx, int sy, float density, float heightScale, const GroundFn& ground,
    std::vector<DetailInstance>& out) const
{
    const Slot* S = At(sx, sy);
    if (!S || SlotEmpty(sx, sy) || density <= 0.0f)
        return;
    // X-Ray slot coordinates and box (metres)
    const int xrX = sy, xrZ = sx;
    const float minX = xrX * kSlotSize, minZ = xrZ * kSlotSize;
    const float minY = S->yBase, maxY = S->yBase + S->yHeight;

    const float jitter = density / 1.7f;
    const std::uint32_t dSize = static_cast<std::uint32_t>(std::ceil(kSlotSize / density));
    const std::int32_t pRnd = xrX * xrZ;
    XrRandom rSelection(0x12071980 ^ pRnd), rJitter(0x12071980 ^ pRnd), rYaw(0x12071980 ^ pRnd), rScale(0x12071980 ^ pRnd);

    for (std::uint32_t z = 0; z <= dSize; z++)
    {
        for (std::uint32_t x = 0; x <= dSize; x++)
        {
            const std::uint32_t shiftX = rJitter.I(16);
            const std::uint32_t shiftZ = rJitter.I(16);
            int selected[4];
            int n = 0;
            for (int p = 0; p < 4; ++p)
                if (S->id[p] != kEmpty && InterpolateAndDither(S->alpha[p], x, z, shiftX, shiftZ, dSize, m_dither))
                    selected[n++] = p;
            if (n == 0)
                continue;
            const int part = n == 1 ? selected[0] : selected[rSelection.I(n)];
            const DetailObject& obj = m_objects[S->id[part]];

            const float rx = (float(x) / float(dSize)) * kSlotSize + minX;
            const float rz = (float(z) / float(dSize)) * kSlotSize + minZ;
            // Fvector::set(a, b, c) with the jitter calls as arguments: MSVC evaluates them right to left.
            const float jz = rJitter.Fs(jitter);
            const float jx = rJitter.Fs(jitter);
            const float px = rx + jx, pz = rz + jz;

            // Unreal: X = X-Ray z, Y = X-Ray x
            float groundZ = 0;
            if (!ground(pz * 100.0f, px * 100.0f, maxY * 100.0f, (minY - 0.05f) * 100.0f, groundZ) || groundZ < minY * 100.0f)
                continue;

            DetailInstance inst;
            inst.object = S->id[part];
            inst.scale = rScale.F(obj.minScale * 0.5f, obj.maxScale * 0.9f) * heightScale;
            inst.yaw = rYaw.F(0.0f, 2.0f * 3.14159265f);
            inst.position[0] = pz * 100.0f;
            inst.position[1] = px * 100.0f;
            inst.position[2] = groundZ;
            inst.sun = S->sun;
            inst.hemi = S->hemi;
            out.push_back(inst);
        }
    }
}

Bytes DetailData::ObjectNmesh(std::size_t object, const std::string& textureKey) const
{
    Mesh mesh;
    if (object >= m_objects.size())
        return WriteNmesh(mesh);
    const DetailObject& o = m_objects[object];
    mesh.vertices.reserve(o.vertices.size());
    for (const auto& v : o.vertices)
    {
        NmeshVertex x{};
        x.position[0] = v[0];
        x.position[1] = v[1];
        x.position[2] = v[2];
        x.normal[2] = 1.0f; // grass is lit like the ground under it
        x.tangent[0] = 1.0f;
        x.tangent[3] = 1.0f;
        x.uv0[0] = x.uv1[0] = v[3];
        x.uv0[1] = x.uv1[1] = v[4];
        x.color[0] = x.color[1] = x.color[2] = x.color[3] = 255;
        mesh.vertices.push_back(x);
    }
    mesh.indices.assign(o.indices.begin(), o.indices.end());
    MeshMaterial m;
    m.shader = o.shader;
    m.textures = textureKey;
    m.blend = BlendMode::Masked;
    m.flags = MaterialTwoSided;
    mesh.materials.push_back(m);
    mesh.sections.push_back({0, static_cast<std::uint32_t>(mesh.indices.size()), 0});
    return WriteNmesh(mesh);
}
} // namespace noolith
