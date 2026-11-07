#include "NoolithData/Mesh.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstring>
#include <limits>
#include <map>
#include <string>

namespace noolith
{
namespace
{
void PutBytes(Bytes& out, const void* p, std::size_t n)
{
    const auto* b = static_cast<const std::uint8_t*>(p);
    out.insert(out.end(), b, b + n);
}
template <typename T>
void Put(Bytes& out, const T& v)
{
    PutBytes(out, &v, sizeof v);
}
void PutString(Bytes& out, const std::string& s)
{
    const std::uint16_t n = static_cast<std::uint16_t>(std::min<std::size_t>(s.size(), 65535));
    Put(out, n);
    PutBytes(out, s.data(), n);
}

std::string ToLower(std::string s)
{
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

void Normalize(float* v)
{
    const float len = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    if (len > 1e-12f)
    {
        v[0] /= len;
        v[1] /= len;
        v[2] /= len;
    }
}
} // namespace

std::uint32_t Mesh::AddMaterial(const MeshMaterial& material)
{
    for (std::size_t i = 0; i < materials.size(); ++i)
        if (materials[i].shader == material.shader && materials[i].textures == material.textures &&
            materials[i].blend == material.blend && materials[i].flags == material.flags)
            return static_cast<std::uint32_t>(i);
    materials.push_back(material);
    return static_cast<std::uint32_t>(materials.size() - 1);
}

void Mesh::Append(const Mesh& other)
{
    const std::uint32_t vertexBase = static_cast<std::uint32_t>(vertices.size());
    const std::uint32_t indexBase = static_cast<std::uint32_t>(indices.size());
    vertices.insert(vertices.end(), other.vertices.begin(), other.vertices.end());
    if (!other.skin.empty() || !skin.empty())
    {
        skin.resize(vertexBase, NmeshSkin{{0, 0, 0, 0}, {255, 0, 0, 0}});
        if (other.skin.empty())
            skin.resize(vertices.size(), NmeshSkin{{0, 0, 0, 0}, {255, 0, 0, 0}});
        else
            skin.insert(skin.end(), other.skin.begin(), other.skin.end());
    }
    for (std::uint32_t i : other.indices)
        indices.push_back(i + vertexBase);
    for (const NmeshSection& s : other.sections)
    {
        NmeshSection n = s;
        n.firstIndex += indexBase;
        n.materialIndex = AddMaterial(other.materials[s.materialIndex]);
        sections.push_back(n);
    }
    flags |= other.flags;
}

void Mesh::MergeSections()
{
    std::map<std::uint32_t, std::vector<std::uint32_t>> byMaterial;
    for (const NmeshSection& s : sections)
    {
        auto& dst = byMaterial[s.materialIndex];
        dst.insert(dst.end(), indices.begin() + s.firstIndex, indices.begin() + s.firstIndex + s.indexCount);
    }
    indices.clear();
    sections.clear();
    for (auto& [material, idx] : byMaterial)
    {
        NmeshSection s{static_cast<std::uint32_t>(indices.size()), static_cast<std::uint32_t>(idx.size()), material};
        indices.insert(indices.end(), idx.begin(), idx.end());
        sections.push_back(s);
    }
}

void ComputeTangents(Mesh& mesh)
{
    std::vector<float> tan(mesh.vertices.size() * 3, 0.0f), bit(mesh.vertices.size() * 3, 0.0f);
    for (std::size_t t = 0; t + 2 < mesh.indices.size(); t += 3)
    {
        const std::uint32_t i[3] = {mesh.indices[t], mesh.indices[t + 1], mesh.indices[t + 2]};
        const NmeshVertex& a = mesh.vertices[i[0]];
        const NmeshVertex& b = mesh.vertices[i[1]];
        const NmeshVertex& c = mesh.vertices[i[2]];
        const float e1[3] = {b.position[0] - a.position[0], b.position[1] - a.position[1], b.position[2] - a.position[2]};
        const float e2[3] = {c.position[0] - a.position[0], c.position[1] - a.position[1], c.position[2] - a.position[2]};
        const float du1 = b.uv0[0] - a.uv0[0], dv1 = b.uv0[1] - a.uv0[1];
        const float du2 = c.uv0[0] - a.uv0[0], dv2 = c.uv0[1] - a.uv0[1];
        const float det = du1 * dv2 - du2 * dv1;
        if (std::fabs(det) < 1e-12f)
            continue;
        const float r = 1.0f / det;
        for (int k = 0; k < 3; ++k)
        {
            const float tk = (e1[k] * dv2 - e2[k] * dv1) * r;
            const float bk = (e2[k] * du1 - e1[k] * du2) * r;
            for (std::uint32_t v : i)
            {
                tan[v * 3 + k] += tk;
                bit[v * 3 + k] += bk;
            }
        }
    }
    for (std::size_t v = 0; v < mesh.vertices.size(); ++v)
    {
        NmeshVertex& vx = mesh.vertices[v];
        const float* n = vx.normal;
        float t[3] = {tan[v * 3], tan[v * 3 + 1], tan[v * 3 + 2]};
        // Gram-Schmidt against the normal
        const float d = n[0] * t[0] + n[1] * t[1] + n[2] * t[2];
        for (int k = 0; k < 3; ++k)
            t[k] -= n[k] * d;
        if (t[0] * t[0] + t[1] * t[1] + t[2] * t[2] < 1e-12f)
        {
            // Any vector perpendicular to the normal
            const float up[3] = {std::fabs(n[2]) < 0.9f ? 0.0f : 1.0f, 0.0f, std::fabs(n[2]) < 0.9f ? 1.0f : 0.0f};
            t[0] = up[1] * n[2] - up[2] * n[1];
            t[1] = up[2] * n[0] - up[0] * n[2];
            t[2] = up[0] * n[1] - up[1] * n[0];
        }
        Normalize(t);
        const float c[3] = {n[1] * t[2] - n[2] * t[1], n[2] * t[0] - n[0] * t[2], n[0] * t[1] - n[1] * t[0]};
        const float sign = (c[0] * bit[v * 3] + c[1] * bit[v * 3 + 1] + c[2] * bit[v * 3 + 2]) < 0.0f ? -1.0f : 1.0f;
        vx.tangent[0] = t[0];
        vx.tangent[1] = t[1];
        vx.tangent[2] = t[2];
        vx.tangent[3] = sign;
    }
}

void ComputeBounds(const Mesh& mesh, float outMin[3], float outMax[3])
{
    for (int k = 0; k < 3; ++k)
    {
        outMin[k] = mesh.vertices.empty() ? 0.0f : std::numeric_limits<float>::max();
        outMax[k] = mesh.vertices.empty() ? 0.0f : std::numeric_limits<float>::lowest();
    }
    for (const NmeshVertex& v : mesh.vertices)
        for (int k = 0; k < 3; ++k)
        {
            outMin[k] = std::min(outMin[k], v.position[k]);
            outMax[k] = std::max(outMax[k], v.position[k]);
        }
}

Bytes WriteNmesh(const Mesh& mesh)
{
    NmeshHeader h;
    h.flags = mesh.flags | (mesh.skin.empty() ? 0u : static_cast<std::uint32_t>(NmeshFlagSkinned));
    h.vertexCount = static_cast<std::uint32_t>(mesh.vertices.size());
    h.indexCount = static_cast<std::uint32_t>(mesh.indices.size());
    h.sectionCount = static_cast<std::uint32_t>(mesh.sections.size());
    h.materialCount = static_cast<std::uint32_t>(mesh.materials.size());
    h.boneCount = static_cast<std::uint32_t>(mesh.bones.size());
    ComputeBounds(mesh, h.boundsMin, h.boundsMax);

    Bytes out;
    out.reserve(sizeof h + mesh.vertices.size() * (sizeof(NmeshVertex) + sizeof(NmeshSkin)) + mesh.indices.size() * 4);
    Put(out, h);
    PutBytes(out, mesh.vertices.data(), mesh.vertices.size() * sizeof(NmeshVertex));
    if (h.flags & NmeshFlagSkinned)
        PutBytes(out, mesh.skin.data(), mesh.skin.size() * sizeof(NmeshSkin));
    PutBytes(out, mesh.indices.data(), mesh.indices.size() * sizeof(std::uint32_t));
    PutBytes(out, mesh.sections.data(), mesh.sections.size() * sizeof(NmeshSection));
    for (const MeshMaterial& m : mesh.materials)
    {
        PutString(out, m.shader);
        PutString(out, m.textures);
        Put(out, static_cast<std::uint32_t>(m.blend));
        Put(out, m.flags);
    }
    for (const MeshBone& b : mesh.bones)
    {
        PutString(out, b.name);
        Put(out, b.parent);
        PutBytes(out, b.position, sizeof b.position);
        PutBytes(out, b.rotation, sizeof b.rotation);
    }
    return out;
}

namespace
{
constexpr BlendMode kOpaque = BlendMode::Opaque, kMasked = BlendMode::Masked, kTranslucent = BlendMode::Translucent;

struct KnownShader
{
    const char* name;
    BlendMode blend;
    std::uint32_t flags;
};

// The games' shaders (shaders.xr), by blender class and its blend setting:
//  - CBlender_default_aref / CBlender_Vertex_aref ("Alpha-blend": off = alpha test, on = blend);
//  - CBlender_Tree, CBlender_Detail_Still (R2 draws them alpha-tested: uber_deffer with aref);
//  - CBlender_LmEbB / CBlender_Model_EbB ("Alpha-Blend": on = blend, off = alpha masks the reflection);
//  - CBlender_Model ("Use alpha-channel" = alpha blend; model_aref's alpha ref 128 is a cut-out);
//  - CBlender_Screen_SET / CBlender_Particle ("Blending": SET, BLEND, ADD, MUL, MUL_2X, ALPHA-ADD, ...);
//  - R2 scripts (gamedata\shaders\r2\*.s) that replace a blender: the light planes are added
//    (blend.srcalpha, blend.one), water is the reflective water shader.
constexpr KnownShader kKnownShaders[] = {
    {"default", kOpaque, 0},
    {"default_hm", kOpaque, 0},
    {"default_pn", kOpaque, 0},
    {"default_pn_hm", kOpaque, 0},
    {"selflight", kOpaque, 0},
    {"def_shaders\\def_vertex", kOpaque, 0},
    {"def_shaders\\def_vertex_hm", kOpaque, 0},
    {"def_shaders\\def_vertex_pn", kOpaque, 0},
    {"def_shaders\\def_vertex_pn_hm", kOpaque, 0},
    {"def_shaders\\def_aref", kMasked, 0},
    {"def_shaders\\def_aref_v", kMasked, 0},
    {"def_shaders\\def_trans", kTranslucent, 0},
    {"def_shaders\\def_trans_v", kTranslucent, 0},
    {"def_shaders\\def_trans_v_tuchi", kTranslucent, 0},
    {"def_shaders\\lod_old", kTranslucent, 0},
    {"def_shaders\\def_objects_lod_trans", kMasked, 0},
    {"def_shaders\\def_refl_alpha", kOpaque, 0},
    {"def_shaders\\def_refl_alpha_heli", kOpaque, 0},
    {"def_shaders\\def_refl_trans", kTranslucent, 0},
    {"def_shaders\\def_add", kTranslucent, MaterialAdditive},
    {"flora\\leaf_wave", kMasked, 0},
    {"flora\\trunk_wave", kOpaque, 0},
    {"details\\blend", kMasked, 0},
    {"details\\set", kMasked, 0},
    {"models\\model", kOpaque, 0},
    {"models\\model_hm", kOpaque, 0},
    {"models\\model_pn", kOpaque, 0},
    {"models\\model_pn_hm", kOpaque, 0},
    {"models\\selflight", kOpaque, 0},
    {"models\\selflight_det", kOpaque, 0},
    {"models\\selflightl", kOpaque, 0},
    {"models\\artefact", kOpaque, 0},
    {"models\\artefact2", kOpaque, 0},
    {"models\\mirror", kOpaque, 0},
    {"models\\weapons", kOpaque, 0},
    {"models\\window", kTranslucent, 0},
    {"models\\model_aref", kMasked, 0},
    {"models\\model_fur", kTranslucent, 0},
    {"models\\pautina", kTranslucent, 0},
    {"models\\transparent", kTranslucent, 0},
    {"models\\xanomaly", kTranslucent, 0},
    {"models\\xdistort", kTranslucent, 0},
    {"models\\xdistortcolor", kTranslucent, 0},
    {"models\\xdistortcolorl", kTranslucent, 0},
    {"models\\xdistortinv", kTranslucent, 0},
    {"models\\xmonolith", kTranslucent, 0},
    {"models\\xwindows", kTranslucent, 0},
    {"models\\lightplanes", kTranslucent, MaterialAdditive},
    {"effects\\lightplanes", kTranslucent, MaterialAdditive},
    {"effects\\glow", kTranslucent, MaterialAdditive},
    {"effects\\flare", kTranslucent, MaterialAdditive},
    {"effects\\sun", kTranslucent, MaterialAdditive},
    {"effects\\flame", kTranslucent, MaterialAdditive},
    {"effects\\lightning", kTranslucent, MaterialAdditive},
    {"effects\\bullet_tracer", kTranslucent, MaterialAdditive},
    {"effects\\wallmark", kTranslucent, MaterialModulate},
    {"effects\\wallmarkmult", kTranslucent, MaterialModulate},
    {"effects\\wallmarkblend", kTranslucent, 0},
    {"effects\\shadow", kTranslucent, MaterialModulate},
    {"effects\\moon", kTranslucent, 0},
    {"effects\\rain", kTranslucent, 0},
    {"effects\\water", kTranslucent, 0},
    {"effects\\waterryaska", kTranslucent, 0},
    {"effects\\waterstuden", kTranslucent, 0},
    {"effects\\fx_refl_pod", kOpaque, 0},
    {"glass", kTranslucent, 0},
    {"particles\\set", kMasked, 0},
    {"particles\\blend", kTranslucent, 0},
    {"particles\\add", kTranslucent, MaterialAdditive},
    {"particles\\alpha_add", kTranslucent, MaterialAdditive},
    {"particles\\dark", kTranslucent, MaterialModulate},
    {"particles\\xadd", kTranslucent, MaterialAdditive},
    {"particles\\xblend", kTranslucent, 0},
    {"particles\\xdistort", kTranslucent, 0},
};

bool Contains(const std::string& s, const char* key) { return s.find(key) != std::string::npos; }
} // namespace

ShaderBlend ShaderBlendFromShader(const std::string& shaderIn)
{
    std::string s = ToLower(shaderIn);
    std::replace(s.begin(), s.end(), '/', '\\');
    for (const KnownShader& k : kKnownShaders)
        if (s == k.name)
            return {k.blend, k.flags};

    // A shader the games don't have (mods): guess from the name.
    if (Contains(s, "wallmark") || Contains(s, "wmark"))
        return Contains(s, "blend") ? ShaderBlend{kTranslucent, 0} : ShaderBlend{kTranslucent, MaterialModulate};
    for (const char* key : {"lightplane", "_add", "\\add", "xadd", "glow", "flare"})
        if (Contains(s, key))
            return {kTranslucent, MaterialAdditive};
    for (const char* key : {"glass", "window", "transparent", "water", "_trans", "translucent", "lens", "distort"})
        if (Contains(s, key) && !Contains(s, "aref"))
            return {kTranslucent, 0};
    for (const char* key : {"aref", "alpha", "branch", "leaf", "leaves", "grass", "tree", "fence", "detail"})
        if (Contains(s, key))
            return {kMasked, 0};
    return {kOpaque, 0};
}

BlendMode BlendModeFromShader(const std::string& shader) { return ShaderBlendFromShader(shader).blend; }

// ---- glTF -------------------------------------------------------------------------------------

Bytes WriteGlb(const Mesh& mesh)
{
    // Buffer: positions, normals, uv0, then indices per section.
    Bytes bin;
    const std::size_t n = mesh.vertices.size();
    float mn[3] = {std::numeric_limits<float>::max(), std::numeric_limits<float>::max(), std::numeric_limits<float>::max()};
    float mx[3] = {std::numeric_limits<float>::lowest(), std::numeric_limits<float>::lowest(), std::numeric_limits<float>::lowest()};
    for (const NmeshVertex& v : mesh.vertices)
    {
        // Unreal (cm, X fwd, Y right, Z up, left-handed) -> X-Ray -> glTF (m, Y up, right-handed: z negated)
        const float p[3] = {v.position[1] / 100.0f, v.position[2] / 100.0f, -v.position[0] / 100.0f};
        PutBytes(bin, p, sizeof p);
        for (int k = 0; k < 3; ++k)
        {
            mn[k] = std::min(mn[k], p[k]);
            mx[k] = std::max(mx[k], p[k]);
        }
    }
    const std::size_t normalOffset = bin.size();
    for (const NmeshVertex& v : mesh.vertices)
    {
        const float nn[3] = {v.normal[1], v.normal[2], -v.normal[0]};
        PutBytes(bin, nn, sizeof nn);
    }
    const std::size_t uvOffset = bin.size();
    for (const NmeshVertex& v : mesh.vertices)
        PutBytes(bin, v.uv0, sizeof v.uv0);

    std::vector<std::size_t> indexOffsets;
    for (const NmeshSection& s : mesh.sections)
    {
        indexOffsets.push_back(bin.size());
        for (std::uint32_t t = 0; t + 2 < s.indexCount; t += 3)
        {
            // Mirroring z flips handedness, so reverse winding.
            const std::uint32_t tri[3] = {mesh.indices[s.firstIndex + t], mesh.indices[s.firstIndex + t + 2],
                mesh.indices[s.firstIndex + t + 1]};
            PutBytes(bin, tri, sizeof tri);
        }
    }
    while (bin.size() % 4)
        bin.push_back(0);

    auto esc = [](const std::string& s) {
        std::string o;
        for (char c : s)
        {
            if (c == '"' || c == '\\')
                o += '\\';
            o += c;
        }
        return o;
    };

    std::string json = "{\"asset\":{\"version\":\"2.0\",\"generator\":\"NoolithConverter\"},\"scene\":0,"
                       "\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],";
    json += "\"buffers\":[{\"byteLength\":" + std::to_string(bin.size()) + "}],";
    json += "\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":" + std::to_string(n * 12) +
        ",\"target\":34962},{\"buffer\":0,\"byteOffset\":" + std::to_string(normalOffset) + ",\"byteLength\":" +
        std::to_string(n * 12) + ",\"target\":34962},{\"buffer\":0,\"byteOffset\":" + std::to_string(uvOffset) +
        ",\"byteLength\":" + std::to_string(n * 8) + ",\"target\":34962}";
    for (std::size_t i = 0; i < mesh.sections.size(); ++i)
        json += ",{\"buffer\":0,\"byteOffset\":" + std::to_string(indexOffsets[i]) + ",\"byteLength\":" +
            std::to_string((mesh.sections[i].indexCount / 3) * 12) + ",\"target\":34963}";
    json += "],\"accessors\":[";
    char buf[256];
    std::snprintf(buf, sizeof buf,
        "{\"bufferView\":0,\"componentType\":5126,\"count\":%zu,\"type\":\"VEC3\",\"min\":[%g,%g,%g],\"max\":[%g,%g,%g]},", n,
        n ? mn[0] : 0.0f, n ? mn[1] : 0.0f, n ? mn[2] : 0.0f, n ? mx[0] : 0.0f, n ? mx[1] : 0.0f, n ? mx[2] : 0.0f);
    json += buf;
    json += "{\"bufferView\":1,\"componentType\":5126,\"count\":" + std::to_string(n) + ",\"type\":\"VEC3\"},";
    json += "{\"bufferView\":2,\"componentType\":5126,\"count\":" + std::to_string(n) + ",\"type\":\"VEC2\"}";
    for (std::size_t i = 0; i < mesh.sections.size(); ++i)
        json += ",{\"bufferView\":" + std::to_string(3 + i) + ",\"componentType\":5125,\"count\":" +
            std::to_string((mesh.sections[i].indexCount / 3) * 3) + ",\"type\":\"SCALAR\"}";
    json += "],\"materials\":[";
    for (std::size_t i = 0; i < mesh.materials.size(); ++i)
    {
        const MeshMaterial& m = mesh.materials[i];
        const std::string tex = m.textures.substr(0, m.textures.find(','));
        json += std::string(i ? "," : "") + "{\"name\":\"" + esc(tex + " | " + m.shader) + "\",\"doubleSided\":" +
            ((m.flags & MaterialTwoSided) ? "true" : "false") +
            (m.blend == BlendMode::Masked ? ",\"alphaMode\":\"MASK\"" : m.blend == BlendMode::Translucent ? ",\"alphaMode\":\"BLEND\"" : "") + "}";
    }
    if (mesh.materials.empty())
        json += "{\"name\":\"default\"}";
    json += "],\"meshes\":[{\"primitives\":[";
    for (std::size_t i = 0; i < mesh.sections.size(); ++i)
        json += std::string(i ? "," : "") + "{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"indices\":" +
            std::to_string(3 + i) + ",\"material\":" + std::to_string(mesh.materials.empty() ? 0 : mesh.sections[i].materialIndex) + "}";
    json += "]}]}";
    while (json.size() % 4)
        json += ' ';

    Bytes glb;
    auto u32 = [&](std::uint32_t v) { Put(glb, v); };
    u32(0x46546C67); // "glTF"
    u32(2);
    u32(static_cast<std::uint32_t>(12 + 8 + json.size() + 8 + bin.size()));
    u32(static_cast<std::uint32_t>(json.size()));
    u32(0x4E4F534A); // JSON
    PutBytes(glb, json.data(), json.size());
    u32(static_cast<std::uint32_t>(bin.size()));
    u32(0x004E4942); // BIN
    PutBytes(glb, bin.data(), bin.size());
    return glb;
}
} // namespace noolith
