#pragma once
// A space restrictor's shapes and its inside test (OpenXRay xrGame: CSpaceRestrictor::prepare and
// prepared_inside): the spheres and boxes of its spawn data, placed by the object's position and
// angles, and whether a small sphere (a point with a tolerance) touches any of them. Trigger
// zones, no-weapon zones, teleports and the like are tested this way. Plain C++, no Unreal.
#include <cmath>
#include <vector>

namespace noolith::game
{
class RestrictorShapes
{
public:
    /** The object's transform: XFORM().setXYZ(angles) at position. */
    void SetTransform(const float position[3], const float angles[3])
    {
        // Fmatrix::setXYZ(x, y, z) is setHPB(y, x, z).
        const float h = angles[1], p = angles[0], b = angles[2];
        const float sh = std::sin(h), ch = std::cos(h), sp = std::sin(p), cp = std::cos(p), sb = std::sin(b), cb = std::cos(b);
        const float cc = ch * cb, cs = ch * sb, sc = sh * cb, ss = sh * sb;
        rows[0][0] = cc - sp * ss; rows[0][1] = -cp * sb; rows[0][2] = sp * cs + sc;
        rows[1][0] = sp * sc + cs; rows[1][1] = cp * cb;  rows[1][2] = ss - sp * cc;
        rows[2][0] = -cp * sh;     rows[2][1] = sp;       rows[2][2] = cp * ch;
        for (int a = 0; a < 3; ++a)
            rows[3][a] = position[a];
    }
    void Clear()
    {
        spheres.clear();
        boxes.clear();
    }
    /** A sphere of the spawn data: its centre in the object's space. */
    void AddSphere(const float center[3], float radius)
    {
        Sphere s;
        Transform(rows, center, s.center);
        s.radius = radius;
        spheres.push_back(s);
    }
    /** A box of the spawn data: the matrix (rows i, j, k, c) that places the unit cube in the object's space. */
    void AddBox(const float box[12])
    {
        const float boxRows[4][3] = {{box[0], box[1], box[2]}, {box[3], box[4], box[5]}, {box[6], box[7], box[8]}, {box[9], box[10], box[11]}};
        static const float corners[8][3] = {{-.5f, -.5f, -.5f}, {-.5f, -.5f, +.5f}, {-.5f, +.5f, +.5f}, {-.5f, +.5f, -.5f},
            {+.5f, +.5f, +.5f}, {+.5f, +.5f, -.5f}, {+.5f, -.5f, +.5f}, {+.5f, -.5f, -.5f}};
        float b[8][3];
        for (int i = 0; i < 8; ++i)
        {
            float local[3];
            Transform(boxRows, corners[i], local);
            Transform(rows, local, b[i]);
        }
        // The six faces, their normals pointing out (the corners each plane is built from, as X-Ray's).
        static const int faces[6][3] = {{0, 3, 5}, {1, 2, 3}, {6, 5, 4}, {4, 2, 1}, {3, 2, 4}, {1, 0, 6}};
        Box made;
        for (int f = 0; f < 6; ++f)
        {
            const float* v1 = b[faces[f][0]];
            const float* v2 = b[faces[f][1]];
            const float* v3 = b[faces[f][2]];
            const float t1[3] = {v1[0] - v2[0], v1[1] - v2[1], v1[2] - v2[2]};
            const float t2[3] = {v1[0] - v3[0], v1[1] - v3[1], v1[2] - v3[2]};
            float n[3] = {t1[1] * t2[2] - t1[2] * t2[1], t1[2] * t2[0] - t1[0] * t2[2], t1[0] * t2[1] - t1[1] * t2[0]};
            const float length = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
            if (length > 0.0f)
                for (float& c : n)
                    c /= length;
            for (int a = 0; a < 3; ++a)
                made.planes[f][a] = n[a];
            made.planes[f][3] = -(n[0] * v1[0] + n[1] * v1[1] + n[2] * v1[2]);
        }
        boxes.push_back(made);
    }
    /** prepared_inside: the sphere at point touches one of the shapes. */
    bool Inside(const float point[3], float radius = 0.001f) const
    {
        for (const Sphere& s : spheres)
        {
            const float dx = point[0] - s.center[0], dy = point[1] - s.center[1], dz = point[2] - s.center[2];
            const float reach = s.radius + radius;
            if (dx * dx + dy * dy + dz * dz <= reach * reach)
                return true;
        }
        for (const Box& box : boxes)
        {
            bool inside = true;
            for (const float* plane : box.planes)
                if (plane[0] * point[0] + plane[1] * point[1] + plane[2] * point[2] + plane[3] > radius)
                {
                    inside = false;
                    break;
                }
            if (inside)
                return true;
        }
        return false;
    }
    bool Empty() const { return spheres.empty() && boxes.empty(); }

private:
    struct Sphere
    {
        float center[3] = {0.0f, 0.0f, 0.0f};
        float radius = 0.0f;
    };
    struct Box
    {
        float planes[6][4] = {};
    };
    // Fmatrix::transform_tiny: v.x * i + v.y * j + v.z * k + c.
    static void Transform(const float m[4][3], const float v[3], float out[3])
    {
        for (int a = 0; a < 3; ++a)
            out[a] = v[0] * m[0][a] + v[1] * m[1][a] + v[2] * m[2][a] + m[3][a];
    }
    float rows[4][3] = {{1.0f, 0.0f, 0.0f}, {0.0f, 1.0f, 0.0f}, {0.0f, 0.0f, 1.0f}, {0.0f, 0.0f, 0.0f}};
    std::vector<Sphere> spheres;
    std::vector<Box> boxes;
};
} // namespace noolith::game
