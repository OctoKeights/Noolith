#pragma once

// A person or monster walking on its level (X-Ray's CMovementManager with a level path and a
// detail path, much simplified): the way to a point found on the level graph (level.ai) with A*,
// its corners cut wherever the straight line stays on linked cells, then walked at a speed with the
// ground's height from the cells' planes, turning towards where it goes. Plain C++, X-Ray space.

#include "NoolithData/AiGraph.h"
#include "NoolithData/Export.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace noolith::game
{
class LevelWalker
{
public:
    /** Where it stands (X-Ray space; put on the graph's ground) and which way it faces (X-Ray's heading, radians). */
    NOOLITH_DATA_API void Place(const ai::LevelGraph& graph, const float position[3], float heading);
    /**
     * The way to a point (with its level vertex, kInvalidVertex to look it up). False if there is
     * none within maxVisited cells (it stays where it is). A target where it stands already is reached.
     */
    NOOLITH_DATA_API bool GoTo(const ai::LevelGraph& graph, std::uint32_t targetVertex, const float target[3], std::uint32_t maxVisited = 60000);
    void Stop() { points.clear(), next = 0; }
    /** Walks on for seconds at speed (m/s), turning at turnSpeed (radians/s). */
    NOOLITH_DATA_API void Update(const ai::LevelGraph& graph, float seconds, float speed, float turnSpeed = 4.0f);

    bool Moving() const { return next < points.size(); }
    const float* Position() const { return position; }
    float Heading() const { return heading; }
    /** Its level vertex (kInvalidVertex off the graph). */
    std::uint32_t Vertex() const { return vertex; }
    /** The corners of the way still to walk. */
    std::size_t CornersLeft() const { return points.size() - next; }

    /** True when the straight line from a to b stays on cells linked to each other, without steps over a metre. */
    NOOLITH_DATA_API static bool Straight(const ai::LevelGraph& graph, std::uint32_t fromVertex, const float a[3], const float b[3]);

private:
    std::vector<std::array<float, 3>> points; // corners, the last one the target
    std::size_t next = 0;
    float position[3] = {};
    float heading = 0.0f;
    std::uint32_t vertex = ai::kInvalidVertex;
};
} // namespace noolith::game
