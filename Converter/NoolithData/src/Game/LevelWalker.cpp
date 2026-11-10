#include "NoolithData/Game/LevelWalker.h"

#include <algorithm>
#include <cmath>

namespace noolith::game
{
namespace
{
constexpr float kPi = 3.14159265358979f;
constexpr float kMaxStep = 1.0f; // metres of height between neighbouring samples of a straight line

bool Linked(const ai::LevelGraph& graph, std::uint32_t a, std::uint32_t b)
{
    const ai::LevelGraph::Vertex& v = graph.Vertices()[a];
    for (std::uint32_t link : v.links)
        if (link == b)
            return true;
    return false;
}

/** Neighbours, or one cell apart diagonally through a neighbour linked to both. */
bool Adjacent(const ai::LevelGraph& graph, std::uint32_t a, std::uint32_t b)
{
    if (a == b || Linked(graph, a, b))
        return true;
    for (std::uint32_t link : graph.Vertices()[a].links)
        if (graph.ValidVertexId(link) && Linked(graph, link, b))
            return true;
    return false;
}

/** The vertex under a point at about the height y (the floor below a metre over it). */
std::uint32_t VertexUnder(const ai::LevelGraph& graph, float x, float y, float z)
{
    const float probe[3] = {x, y + 1.0f, z};
    return graph.VertexId(probe);
}

float AngleDifference(float from, float to)
{
    float d = std::fmod(to - from, 2.0f * kPi);
    if (d > kPi)
        d -= 2.0f * kPi;
    if (d < -kPi)
        d += 2.0f * kPi;
    return d;
}
} // namespace

bool LevelWalker::Straight(const ai::LevelGraph& graph, std::uint32_t fromVertex, const float a[3], const float b[3])
{
    if (!graph.ValidVertexId(fromVertex))
        return false;
    const float dx = b[0] - a[0], dz = b[2] - a[2];
    const float length = std::sqrt(dx * dx + dz * dz);
    const float step = graph.CellSize() * 0.4f;
    const int samples = std::max(1, static_cast<int>(std::ceil(length / step)));
    std::uint32_t current = fromVertex;
    float y = graph.PlaneY(current, a[0], a[2]);
    for (int i = 1; i <= samples; ++i)
    {
        const float t = static_cast<float>(i) / static_cast<float>(samples);
        const float x = a[0] + dx * t, z = a[2] + dz * t;
        const std::uint32_t v = VertexUnder(graph, x, y, z);
        if (!graph.ValidVertexId(v) || !Adjacent(graph, current, v))
            return false;
        const float ny = graph.PlaneY(v, x, z);
        if (std::fabs(ny - y) > kMaxStep)
            return false;
        current = v;
        y = ny;
    }
    return true;
}

void LevelWalker::Place(const ai::LevelGraph& graph, const float p[3], float h)
{
    points.clear();
    next = 0;
    heading = h;
    vertex = graph.VertexNear(p);
    position[0] = p[0];
    position[1] = p[1];
    position[2] = p[2];
    if (graph.ValidVertexId(vertex))
        position[1] = graph.PlaneY(vertex, p[0], p[2]);
}

bool LevelWalker::GoTo(const ai::LevelGraph& graph, std::uint32_t targetVertex, const float target[3], std::uint32_t maxVisited)
{
    points.clear();
    next = 0;
    if (!graph.ValidVertexId(vertex))
        return false;
    if (!graph.ValidVertexId(targetVertex))
        targetVertex = graph.VertexNear(target);
    if (!graph.ValidVertexId(targetVertex))
        return false;
    const std::vector<std::uint32_t> path = graph.FindPath(vertex, targetVertex, maxVisited);
    if (path.empty())
        return false;

    // The cells' centres, the last one the target itself; then the corners only: from each corner
    // as far along as a straight line goes.
    std::vector<std::array<float, 3>> centres;
    std::vector<std::uint32_t> centreVertices;
    centres.reserve(path.size());
    centreVertices.reserve(path.size());
    for (std::size_t i = 1; i + 1 < path.size(); ++i)
    {
        std::array<float, 3> c;
        graph.Position(path[i], c.data());
        centres.push_back(c);
        centreVertices.push_back(path[i]);
    }
    centres.push_back({target[0], graph.PlaneY(targetVertex, target[0], target[2]), target[2]});
    centreVertices.push_back(targetVertex);

    std::array<float, 3> from = {position[0], position[1], position[2]};
    std::uint32_t fromVertex = vertex;
    std::size_t i = 0;
    while (i < centres.size())
    {
        std::size_t far = i;
        for (std::size_t j = i + 1; j < centres.size(); ++j)
        {
            if (!Straight(graph, fromVertex, from.data(), centres[j].data()))
                break;
            far = j;
        }
        points.push_back(centres[far]);
        from = centres[far];
        fromVertex = centreVertices[far];
        i = far + 1;
    }
    return true;
}

void LevelWalker::Update(const ai::LevelGraph& graph, float seconds, float speed, float turnSpeed)
{
    float distance = std::max(0.0f, seconds * speed);
    while (distance > 0.0f && next < points.size())
    {
        const std::array<float, 3>& corner = points[next];
        const float dx = corner[0] - position[0], dz = corner[2] - position[2];
        const float left = std::sqrt(dx * dx + dz * dz);
        // X-Ray's heading: the direction (-sin h, 0, cos h) is where it faces.
        if (left > 1e-3f)
        {
            const float want = std::atan2(-dx, dz);
            const float turn = AngleDifference(heading, want);
            const float most = turnSpeed * seconds;
            heading += std::clamp(turn, -most, most);
        }
        if (left <= distance)
        {
            position[0] = corner[0];
            position[2] = corner[2];
            distance -= left;
            ++next;
        }
        else
        {
            position[0] += dx / left * distance;
            position[2] += dz / left * distance;
            distance = 0.0f;
        }
    }
    if (next >= points.size())
        points.clear(), next = 0;
    // On the ground of the cell it's over (the floor below, if there are several).
    const std::uint32_t v = VertexUnder(graph, position[0], position[1], position[2]);
    if (graph.ValidVertexId(v))
    {
        vertex = v;
        position[1] = graph.PlaneY(v, position[0], position[2]);
    }
}
} // namespace noolith::game
