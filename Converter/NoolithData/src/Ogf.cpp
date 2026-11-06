#include "NoolithData/Ogf.h"

#include "NoolithData/Chunks.h"
#include "NoolithData/TextureConversion.h"

#include <algorithm>
#include <cmath>
#include <map>
#include <stdexcept>

namespace noolith
{
namespace
{
enum OgfChunk : std::uint32_t
{
    OGF_HEADER = 1,
    OGF_TEXTURE = 2,
    OGF_VERTICES = 3,
    OGF_INDICES = 4,
    OGF_SWIDATA = 6,
    OGF_CHILDREN = 9,
    OGF_S_BONE_NAMES = 13,
    OGF_S_IKDATA = 16,
    OGF_S_USERDATA = 17,
    OGF_S_MOTION_REFS = 19,
    OGF_S_MOTION_REFS2 = 24,
};

constexpr std::uint32_t kFvf1L = 0x12071980u;
constexpr std::uint32_t kFvf2L = 2u * 0x12071980u;
constexpr std::uint32_t kFvf3L = 4u * 0x12071980u;
constexpr std::uint32_t kFvf4L = 5u * 0x12071980u;

// D3D FVF bits used by static OGF vertices.
constexpr std::uint32_t D3DFVF_XYZ = 0x002;
constexpr std::uint32_t D3DFVF_NORMAL = 0x010;
constexpr std::uint32_t D3DFVF_PSIZE = 0x020;
constexpr std::uint32_t D3DFVF_DIFFUSE = 0x040;
constexpr std::uint32_t D3DFVF_SPECULAR = 0x080;

struct Header
{
    std::uint8_t version = 0;
    OgfType type = OgfType::Normal;
    std::uint16_t shaderId = 0;
};

Header ReadHeader(const ByteReader& r)
{
    ByteReader h = r.RequireChunk(OGF_HEADER, "OGF_HEADER");
    Header hdr;
    hdr.version = h.U8();
    hdr.type = static_cast<OgfType>(h.U8());
    hdr.shaderId = h.U16();
    if (hdr.version != 4 && hdr.version != 3)
        throw std::runtime_error("unsupported OGF version " + std::to_string(hdr.version));
    return hdr;
}

bool IsSkinnedFormat(std::uint32_t t)
{
    return t == kFvf1L || t == kFvf2L || t == kFvf3L || t == kFvf4L;
}

void SetVertex(NmeshVertex& v, const float p[3], const float n[3], const float t[3], const float b[3], float u, float vv)
{
    const Vec3 P = ToUnreal(p[0], p[1], p[2]);
    const Vec3 N = ToUnrealDir(n[0], n[1], n[2]);
    v.position[0] = P.x; v.position[1] = P.y; v.position[2] = P.z;
    v.normal[0] = N.x; v.normal[1] = N.y; v.normal[2] = N.z;
    if (t)
    {
        const Vec3 T = ToUnrealDir(t[0], t[1], t[2]);
        const Vec3 B = ToUnrealDir(b[0], b[1], b[2]);
        v.tangent[0] = T.x; v.tangent[1] = T.y; v.tangent[2] = T.z;
        // sign: is B on the same side as cross(N, T)?
        const float c[3] = {N.y * T.z - N.z * T.y, N.z * T.x - N.x * T.z, N.x * T.y - N.y * T.x};
        v.tangent[3] = (c[0] * B.x + c[1] * B.y + c[2] * B.z) < 0.0f ? -1.0f : 1.0f;
    }
    else
    {
        v.tangent[0] = v.tangent[1] = v.tangent[2] = 0.0f;
        v.tangent[3] = 1.0f;
    }
    v.uv0[0] = v.uv1[0] = u;
    v.uv0[1] = v.uv1[1] = vv;
    v.color[0] = v.color[1] = v.color[2] = v.color[3] = 255;
}

std::uint8_t ToWeight(float w) { return static_cast<std::uint8_t>(std::clamp(std::lround(w * 255.0f), 0L, 255L)); }

NmeshSkin MakeSkin(const std::uint16_t* bones, const float* weights, int count)
{
    NmeshSkin s{{0, 0, 0, 0}, {0, 0, 0, 0}};
    int sum = 0;
    for (int i = 0; i < count; ++i)
    {
        s.bones[i] = bones[i];
        s.weights[i] = ToWeight(weights[i]);
        sum += s.weights[i];
    }
    // Make the weights add up to exactly 255, adjusting the largest.
    int largest = 0;
    for (int i = 1; i < count; ++i)
        if (s.weights[i] > s.weights[largest])
            largest = i;
    s.weights[largest] = static_cast<std::uint8_t>(std::clamp(s.weights[largest] + (255 - sum), 0, 255));
    return s;
}

// Geometry leaf: vertices, indices and the first sliding window (highest detail) if present.
void ReadLeaf(const ByteReader& r, const Header& hdr, Mesh& out, const MeshMaterial& material)
{
    ByteReader vr = r.RequireChunk(OGF_VERTICES, "OGF_VERTICES");
    const std::uint32_t format = vr.U32();
    const std::uint32_t count = vr.U32();

    Mesh part;
    const bool skinned = IsSkinnedFormat(format) || (format >= 1 && format <= 4 &&
        (hdr.type == OgfType::SkeletonGeomPm || hdr.type == OgfType::SkeletonGeomSt));

    if (skinned)
    {
        int links = 1;
        if (format == kFvf2L || format == 2) links = 2;
        else if (format == kFvf3L || format == 3) links = 3;
        else if (format == kFvf4L || format == 4) links = 4;
        // vertBoned1W..4W (SkeletonX.cpp): bone indices, P, N, T, B, weights, uv
        const std::size_t stride = links == 1 ? 60u : 2u * links + 48u + 4u * (links - 1) + 8u;
        vr.NeedItems(count, stride);
        part.vertices.resize(count);
        part.skin.resize(count);

        for (std::uint32_t i = 0; i < count; ++i)
        {
            std::uint16_t bones[4] = {0, 0, 0, 0};
            float weights[4] = {1, 0, 0, 0};
            float p[3], n[3], t[3], b[3], uv[2];
            if (links == 1)
            {
                vr.Read(p, 12); vr.Read(n, 12); vr.Read(t, 12); vr.Read(b, 12); vr.Read(uv, 8);
                bones[0] = static_cast<std::uint16_t>(vr.U32());
            }
            else if (links == 2)
            {
                bones[0] = vr.U16(); bones[1] = vr.U16();
                vr.Read(p, 12); vr.Read(n, 12); vr.Read(t, 12); vr.Read(b, 12);
                const float w = vr.F32();
                vr.Read(uv, 8);
                weights[0] = 1.0f - w;
                weights[1] = w;
            }
            else
            {
                for (int k = 0; k < links; ++k)
                    bones[k] = vr.U16();
                vr.Read(p, 12); vr.Read(n, 12); vr.Read(t, 12); vr.Read(b, 12);
                float last = 1.0f;
                for (int k = 0; k < links - 1; ++k)
                {
                    weights[k] = vr.F32();
                    last -= weights[k];
                }
                weights[links - 1] = last;
                vr.Read(uv, 8);
            }
            SetVertex(part.vertices[i], p, n, t, b, uv[0], uv[1]);
            part.skin[i] = MakeSkin(bones, weights, links);
        }
    }
    else
    {
        // Static D3D FVF vertex
        if (!(format & D3DFVF_XYZ))
            throw std::runtime_error("unsupported OGF vertex format " + std::to_string(format));
        const std::uint32_t texCount = (format >> 8) & 0xF;
        const std::size_t stride = 12u + ((format & D3DFVF_NORMAL) ? 12u : 0u) + ((format & D3DFVF_PSIZE) ? 4u : 0u) +
            ((format & D3DFVF_DIFFUSE) ? 4u : 0u) + ((format & D3DFVF_SPECULAR) ? 4u : 0u) + 8u * texCount;
        vr.NeedItems(count, stride);
        part.vertices.resize(count);
        for (std::uint32_t i = 0; i < count; ++i)
        {
            float p[3], n[3] = {0, 1, 0}, uv[2] = {0, 0};
            vr.Read(p, 12);
            if (format & D3DFVF_NORMAL) vr.Read(n, 12);
            if (format & D3DFVF_PSIZE) vr.Skip(4);
            if (format & D3DFVF_DIFFUSE) vr.Skip(4);
            if (format & D3DFVF_SPECULAR) vr.Skip(4);
            for (std::uint32_t k = 0; k < texCount; ++k)
            {
                float tc[2];
                vr.Read(tc, 8);
                if (k == 0) { uv[0] = tc[0]; uv[1] = tc[1]; }
            }
            SetVertex(part.vertices[i], p, n, nullptr, nullptr, uv[0], uv[1]);
        }
    }

    ByteReader ir = r.RequireChunk(OGF_INDICES, "OGF_INDICES");
    const std::uint32_t indexCount = ir.U32();
    const std::vector<std::uint16_t> idx = ir.Array<std::uint16_t>(indexCount);

    std::uint32_t first = 0, used = indexCount;
    if (auto swi = r.Chunk(OGF_SWIDATA))
    {
        swi->Skip(16);
        const std::uint32_t windows = swi->U32();
        if (windows > 0)
        {
            first = swi->U32();
            used = static_cast<std::uint32_t>(swi->U16()) * 3u;
        }
    }
    if (static_cast<std::uint64_t>(first) + used > indexCount)
        throw std::runtime_error("OGF sliding window outside the index buffer");
    for (std::uint32_t i = first; i < first + used; ++i)
    {
        if (idx[i] >= count)
            throw std::runtime_error("OGF index out of range");
        part.indices.push_back(idx[i]);
    }

    part.sections.push_back({0, static_cast<std::uint32_t>(part.indices.size()), 0});
    part.materials.push_back(material);
    if (!skinned)
        ComputeTangents(part);
    out.Append(part);
}

void ReadSkeleton(const ByteReader& r, Mesh& out)
{
    auto names = r.Chunk(OGF_S_BONE_NAMES);
    if (!names)
        return;
    const std::uint32_t count = names->U32();
    std::vector<std::string> parents;
    for (std::uint32_t i = 0; i < count; ++i)
    {
        MeshBone b;
        b.name = names->StringZ();
        std::transform(b.name.begin(), b.name.end(), b.name.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        std::string parent = names->StringZ();
        std::transform(parent.begin(), parent.end(), parent.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        parents.push_back(parent);
        names->Skip(60); // Fobb
        out.bones.push_back(b);
    }
    for (std::size_t i = 0; i < out.bones.size(); ++i)
        for (std::size_t j = 0; j < out.bones.size(); ++j)
            if (!parents[i].empty() && out.bones[j].name == parents[i])
                out.bones[i].parent = static_cast<std::int32_t>(j);

    // Bind pose from the IK data: XYZ rotation (inverse) + translation, relative to the parent.
    if (auto ik = r.Chunk(OGF_S_IKDATA))
    {
        for (MeshBone& b : out.bones)
        {
            const std::uint32_t version = ik->U32();
            ik->StringZ();     // game material
            ik->Skip(112);     // SBoneShape
            ik->Skip(4 + 48 + 4 + 4 + 4 + 4 + 4); // joint type, limits, spring, damping, flags, break force/torque
            if (version > 0)
                ik->Skip(4);   // friction
            float xyz[3], pos[3];
            ik->Read(xyz, 12);
            ik->Read(pos, 12);
            ik->Skip(4 + 12);  // mass, centre of mass

            // setXYZi(x, y, z) == setHPB(-y, -x, -z) (OpenXRay xrCore/_matrix.h, xrMiscMath/matrix.cpp)
            const float h = -xyz[1], p = -xyz[0], bb = -xyz[2];
            const float sh = std::sin(h), ch = std::cos(h), sp = std::sin(p), cp = std::cos(p), sb = std::sin(bb), cb = std::cos(bb);
            const float cc = ch * cb, cs = ch * sb, sc = sh * cb, ss = sh * sb;
            const float rows[3][3] = {
                {cc - sp * ss, -cp * sb, sp * cs + sc},
                {sp * sc + cs, cp * cb, ss - sp * cc},
                {-cp * sh, sp, cp * ch},
            };
            const auto q = XrayRotationToUnrealQuat(rows);
            std::copy(q.begin(), q.end(), b.rotation);
            const Vec3 t = ToUnreal(pos[0], pos[1], pos[2]);
            b.position[0] = t.x;
            b.position[1] = t.y;
            b.position[2] = t.z;
        }
    }
}

void ReadVisual(const ByteReader& r, Mesh& out, OgfModelInfo& info, int depth)
{
    if (depth > 8)
        throw std::runtime_error("OGF nesting too deep");
    const Header hdr = ReadHeader(r);
    if (depth == 0)
        info.type = hdr.type;

    MeshMaterial material;
    if (auto tex = r.Chunk(OGF_TEXTURE))
    {
        const std::string texture = tex->StringZ();
        const std::string shader = tex->StringZ();
        material = MakeMaterial(shader, texture);
    }

    switch (hdr.type)
    {
    case OgfType::Normal:
    case OgfType::Progressive:
    case OgfType::SkeletonGeomPm:
    case OgfType::SkeletonGeomSt:
        ReadLeaf(r, hdr, out, material);
        ++info.parts;
        break;
    case OgfType::Hierarchy:
    case OgfType::SkeletonAnim:
    case OgfType::SkeletonRigid:
    case OgfType::Lod:
    {
        if (hdr.type == OgfType::SkeletonAnim || hdr.type == OgfType::SkeletonRigid)
        {
            info.skeleton = true;
            ReadSkeleton(r, out);
            if (auto ud = r.Chunk(OGF_S_USERDATA))
                info.userData.assign(reinterpret_cast<const char*>(ud->Data()), ud->Size());
            if (auto refs = r.Chunk(OGF_S_MOTION_REFS2))
            {
                const std::uint32_t n = refs->U32();
                for (std::uint32_t i = 0; i < n; ++i)
                    info.motionRefs += (i ? "," : "") + refs->StringZ();
            }
            else if (auto refs1 = r.Chunk(OGF_S_MOTION_REFS))
                info.motionRefs = refs1->StringZ();
        }
        auto children = r.Chunk(OGF_CHILDREN);
        if (!children)
            break;
        for (std::uint32_t id = 0;; ++id)
        {
            auto child = children->Chunk(id);
            if (!child)
                break;
            ReadVisual(*child, out, info, depth + 1);
        }
        break;
    }
    default:
        throw std::runtime_error("unsupported OGF model type " + std::to_string(static_cast<int>(hdr.type)));
    }
}
} // namespace

MeshMaterial MakeMaterial(const std::string& shader, const std::string& textureList)
{
    MeshMaterial m;
    m.shader = NormalizeGamePath(shader);
    // "tex1,tex2" -> texture keys; level textures already include the level folder.
    std::string keys;
    std::size_t start = 0;
    while (start <= textureList.size())
    {
        std::size_t comma = textureList.find(',', start);
        if (comma == std::string::npos)
            comma = textureList.size();
        std::string name = NormalizeGamePath(textureList.substr(start, comma - start));
        if (!name.empty())
        {
            if (name.rfind("levels\\", 0) != 0 && name.rfind("textures\\", 0) != 0)
                name = "textures\\" + name;
            keys += (keys.empty() ? "" : ",") + TextureKey(name);
        }
        start = comma + 1;
    }
    m.textures = keys;
    const ShaderBlend blend = ShaderBlendFromShader(m.shader);
    m.blend = blend.blend;
    m.flags |= blend.flags;
    if (m.blend == BlendMode::Masked)
        m.flags |= MaterialTwoSided;
    return m;
}

std::array<float, 4> XrayRotationToUnrealQuat(const float r[3][3])
{
    // Unreal rows: X axis = perm(row k), Y = perm(row i), Z = perm(row j); perm(v) = (v.z, v.x, v.y).
    auto perm = [](const float* v) { return std::array<float, 3>{v[2], v[0], v[1]}; };
    const auto X = perm(r[2]), Y = perm(r[0]), Z = perm(r[1]);
    const float M[3][3] = {{X[0], X[1], X[2]}, {Y[0], Y[1], Y[2]}, {Z[0], Z[1], Z[2]}};

    // FQuat(const FMatrix&) from Unreal (rows are axes).
    std::array<float, 4> q{};
    const float tr = M[0][0] + M[1][1] + M[2][2];
    if (tr > 0.0f)
    {
        const float invS = 1.0f / std::sqrt(tr + 1.0f);
        q[3] = 0.5f * (1.0f / invS);
        const float s = 0.5f * invS;
        q[0] = (M[1][2] - M[2][1]) * s;
        q[1] = (M[2][0] - M[0][2]) * s;
        q[2] = (M[0][1] - M[1][0]) * s;
    }
    else
    {
        int i = 0;
        if (M[1][1] > M[0][0]) i = 1;
        if (M[2][2] > M[i][i]) i = 2;
        static const int nxt[3] = {1, 2, 0};
        const int j = nxt[i], k = nxt[j];
        float s = M[i][i] - M[j][j] - M[k][k] + 1.0f;
        const float invS = 1.0f / std::sqrt(s);
        float qt[4];
        qt[i] = 0.5f * (1.0f / invS);
        s = 0.5f * invS;
        qt[3] = (M[j][k] - M[k][j]) * s;
        qt[j] = (M[i][j] + M[j][i]) * s;
        qt[k] = (M[i][k] + M[k][i]) * s;
        q = {qt[0], qt[1], qt[2], qt[3]};
    }
    const float len = std::sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    for (float& c : q)
        c /= len;
    return q;
}

Mesh ReadOgf(const Bytes& file, OgfModelInfo* infoOut)
{
    OgfModelInfo info;
    Mesh mesh;
    ReadVisual(ByteReader(file), mesh, info, 0);
    mesh.MergeSections();
    if (infoOut)
        *infoOut = info;
    return mesh;
}

std::vector<BonePhysics> ReadOgfPhysics(const Bytes& file)
{
    std::vector<BonePhysics> out;
    const ByteReader r(file);
    const Header hdr = ReadHeader(r);
    if (hdr.type != OgfType::SkeletonAnim && hdr.type != OgfType::SkeletonRigid)
        return out;
    auto names = r.Chunk(OGF_S_BONE_NAMES);
    auto ik = r.Chunk(OGF_S_IKDATA);
    if (!names || !ik)
        return out;
    auto lower = [](std::string s) {
        std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
        return s;
    };
    const std::uint32_t count = names->U32();
    for (std::uint32_t i = 0; i < count; ++i)
    {
        BonePhysics b;
        b.name = lower(names->StringZ());
        b.parent = lower(names->StringZ());
        names->Skip(60); // Fobb
        out.push_back(std::move(b));
    }
    auto f3 = [](ByteReader& in, float v[3]) { in.Read(v, 12); };
    auto put = [](const Vec3& p, float v[3]) { v[0] = p.x; v[1] = p.y; v[2] = p.z; };
    for (BonePhysics& b : out)
    {
        // CBoneData::Load_1 (OpenXRay Layers/xrRender/SkeletonCustom.cpp)
        const std::uint32_t version = ik->U32();
        b.material = ik->StringZ();

        // SBoneShape (xrCore/Animation/Bone.hpp): type, flags, Fobb box, Fsphere, Fcylinder; bone space.
        b.shapeType = ik->U16();
        b.shapeFlags = ik->U16();
        float rotate[3][3], translate[3], half[3];
        ik->Read(rotate, 36);
        f3(*ik, translate);
        f3(*ik, half);
        const auto q = XrayRotationToUnrealQuat(rotate);
        std::copy(q.begin(), q.end(), b.boxRotation);
        put(ToUnreal(translate[0], translate[1], translate[2]), b.boxCenter);
        put(ToUnreal(half[0], half[1], half[2]), b.boxHalf); // the box's own axes, permuted the same way
        float sphere[3];
        f3(*ik, sphere);
        put(ToUnreal(sphere[0], sphere[1], sphere[2]), b.sphereCenter);
        b.sphereRadius = ik->F32() * 100.0f;
        float center[3], direction[3];
        f3(*ik, center);
        f3(*ik, direction);
        put(ToUnreal(center[0], center[1], center[2]), b.cylinderCenter);
        put(ToUnrealDir(direction[0], direction[1], direction[2]), b.cylinderDirection);
        b.cylinderHeight = ik->F32() * 100.0f;
        b.cylinderRadius = ik->F32() * 100.0f;

        // SJointIKData::Import
        b.jointType = ik->U32();
        for (auto& limit : b.limits)
            ik->Read(limit, 16); // Fvector2 limit, spring factor, damping factor
        b.spring = ik->F32();
        b.damping = ik->F32();
        b.ikFlags = ik->U32();
        b.breakForce = ik->F32();
        b.breakTorque = ik->F32();
        if (version > 0)
            b.friction = ik->F32();

        ik->Skip(24); // bind rotation and position (read with the skeleton)
        b.mass = ik->F32();
        float com[3];
        f3(*ik, com);
        put(ToUnreal(com[0], com[1], com[2]), b.centerOfMass);
    }
    return out;
}
} // namespace noolith
