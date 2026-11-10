#pragma once

// X-Ray's AI graphs (OpenXRay xrAICore/Navigation): the level graph (level.ai: the walkable nodes
// of a level, a grid of cells with up to four links each, a cover value and the ground plane), the
// game graph (game.graph, or chunk 4 of Call of Pripyat's all.spawn: the Zone's A-Life vertices
// with their level, position and edges), and the cross table between them (level.gct, or inside
// the game graph: each level node's nearest game vertex). Read from the files as they are; positions
// in X-Ray's space (metres: x right, y up, z forward). Plain C++, no Unreal.

#include "NoolithData/Chunks.h"
#include "NoolithData/Export.h"

#include <array>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith::ai
{
constexpr std::uint32_t kInvalidVertex = 0xFFFFFFFFu;
constexpr std::uint16_t kInvalidGameVertex = 0xFFFFu;

/** CLevelGraph: level.ai. */
class LevelGraph
{
public:
    struct Vertex
    {
        std::uint32_t links[4];      // neighbouring vertices (kInvalidVertex for none)
        std::uint16_t highCover = 0; // four 4-bit covers (Shadow of Chernobyl has only these)
        std::uint16_t lowCover = 0;
        std::uint16_t plane = 0;     // the ground's normal, compressed (pvCompress)
        std::uint32_t xz = 0;        // packed cell: x * rowLength + z
        std::uint16_t y = 0;         // 0..65535 over factorY
    };

    /** Reads level.ai (versions 8 to 13). False with the reason if it isn't one. */
    NOOLITH_DATA_API bool Read(const std::uint8_t* data, std::size_t size, std::string* error = nullptr);
    bool Read(const Bytes& bytes, std::string* error = nullptr) { return Read(bytes.data(), bytes.size(), error); }

    std::uint32_t Version() const { return version; }
    std::uint32_t VertexCount() const { return static_cast<std::uint32_t>(vertices.size()); }
    float CellSize() const { return cellSize; }
    const std::vector<Vertex>& Vertices() const { return vertices; }
    const float* BoxMin() const { return boxMin; }
    const float* BoxMax() const { return boxMax; }
    bool ValidVertexId(std::uint32_t id) const { return id < vertices.size(); }

    /** The vertex's position (its cell's centre on its ground plane), X-Ray metres. */
    NOOLITH_DATA_API void Position(std::uint32_t id, float out[3]) const;
    /** The ground plane's normal. */
    NOOLITH_DATA_API void Normal(std::uint32_t id, float out[3]) const;
    /** The ground's height at (x, z) on the vertex's plane (CLevelGraph::vertex_plane_y). */
    NOOLITH_DATA_API float PlaneY(std::uint32_t id, float x, float z) const;
    /** CLevelGraph::vertex_id: the vertex whose cell holds the position (the one nearest in height), or kInvalidVertex. */
    NOOLITH_DATA_API std::uint32_t VertexId(const float position[3]) const;
    /** CLevelGraph::vertex(position): the vertex nearest a position, looking at every one (slow), or kInvalidVertex when there are none. */
    NOOLITH_DATA_API std::uint32_t NearestVertex(const float position[3]) const;
    /** The vertex for a position: its cell's, else the nearest in the cells around, else the nearest of all. */
    NOOLITH_DATA_API std::uint32_t VertexNear(const float position[3]) const;
    NOOLITH_DATA_API bool InsideBox(const float position[3]) const;
    /** The straight distance between two vertices. */
    NOOLITH_DATA_API float Distance(std::uint32_t a, std::uint32_t b) const;

    /** A* over the links (CGraphEngine::search): the vertices from `from` to `to`, both included; empty when there's no way. */
    NOOLITH_DATA_API std::vector<std::uint32_t> FindPath(std::uint32_t from, std::uint32_t to, std::uint32_t maxVisited = 0) const;

private:
    std::uint32_t version = 0;
    float cellSize = 0.7f, factorY = 1.0f;
    float boxMin[3] = {0.0f, 0.0f, 0.0f}, boxMax[3] = {0.0f, 0.0f, 0.0f};
    std::uint32_t rowLength = 1, columnLength = 1;
    std::vector<Vertex> vertices; // sorted by xz, as the compiler writes them

    void UnpackXz(std::uint32_t xz, float& x, float& z) const;
    bool PackXz(const float position[3], std::uint32_t& xz) const;
};

/** CGameLevelCrossTable: the game vertex each level vertex belongs to, with the distance to it. */
class CrossTable
{
public:
    struct Cell
    {
        std::uint16_t gameVertex;
        float distance;
    };
    /** From a level.gct file (chunks 0: header, 1: cells) or the bare header + cells inside a game graph. */
    NOOLITH_DATA_API bool Read(const std::uint8_t* data, std::size_t size, bool chunked, std::string* error = nullptr);
    std::uint32_t Version() const { return version; }
    std::uint32_t LevelVertexCount() const { return static_cast<std::uint32_t>(cells.size()); }
    std::uint32_t GameVertexCount() const { return gameVertexCount; }
    /** The cell of a level vertex; kInvalidGameVertex and 0 past the end. */
    NOOLITH_DATA_API Cell Vertex(std::uint32_t levelVertex) const;

private:
    std::uint32_t version = 0, gameVertexCount = 0;
    std::vector<Cell> cells;
};

/** CGameGraph: the A-Life graph of all the levels. */
class GameGraph
{
public:
    struct Level
    {
        std::string name;    // "zaton"
        float offset[3] = {0.0f, 0.0f, 0.0f};
        std::uint8_t id = 0;
        std::string section;
        std::uint8_t guid[16] = {};
    };
    struct Vertex
    {
        float levelPoint[3];  // on its level (the level's own space)
        float gamePoint[3];   // on the Zone (the level's offset added)
        std::uint8_t levelId;
        std::uint32_t levelVertexId;
        std::uint8_t vertexTypes[4]; // the terrain's location types (the simulation's masks)
        std::uint32_t edgeOffset;    // into edges
        std::uint32_t deathPointOffset;
        std::uint8_t edgeCount;
        std::uint8_t deathPointCount;
    };
    struct Edge
    {
        std::uint16_t vertex;
        float distance;
    };
    struct DeathPoint
    {
        float point[3];
        std::uint32_t levelVertexId;
        float distance;
    };

    /** Reads a game graph (game.graph, or all.spawn's chunk 4 payload). */
    NOOLITH_DATA_API bool Read(const std::uint8_t* data, std::size_t size, std::string* error = nullptr);

    std::uint32_t Version() const { return version; }
    const std::map<std::uint8_t, Level>& Levels() const { return levels; }
    const std::vector<Vertex>& Vertices() const { return vertices; }
    std::uint32_t VertexCount() const { return static_cast<std::uint32_t>(vertices.size()); }
    bool ValidVertexId(std::uint32_t id) const { return id < vertices.size(); }
    /** The edges out of a vertex (begin, count). */
    NOOLITH_DATA_API const Edge* Edges(std::uint32_t vertex, std::uint32_t& count) const;
    NOOLITH_DATA_API const DeathPoint* DeathPoints(std::uint32_t vertex, std::uint32_t& count) const;
    /** CGameGraph::distance: the edge's length between neighbours, or a negative number when they're not. */
    NOOLITH_DATA_API float EdgeDistance(std::uint32_t from, std::uint32_t to) const;
    /** The level with a name (lower-case compare), or nullptr. */
    NOOLITH_DATA_API const Level* FindLevel(const std::string& name) const;
    NOOLITH_DATA_API const Level* LevelById(std::uint8_t id) const;
    /** The first vertex on a level (CGameGraph::m_current_level_some_vertex_id), or kInvalidVertex. */
    NOOLITH_DATA_API std::uint32_t SomeVertexOfLevel(std::uint8_t levelId) const;
    /** The vertex of a level nearest a point in the level's own space, or kInvalidVertex. */
    NOOLITH_DATA_API std::uint32_t NearestVertexOnLevel(std::uint8_t levelId, const float levelPoint[3]) const;
    /** The cross table of a level, when the graph holds them (versions 9 and up); nullptr else (Shadow of Chernobyl's level.gct). */
    NOOLITH_DATA_API const CrossTable* CrossTableOf(std::uint8_t levelId) const;
    /** Dijkstra over the edges (CGraphEngine::search on the game graph), vertices from `from` to `to` inclusive. */
    NOOLITH_DATA_API std::vector<std::uint32_t> FindPath(std::uint32_t from, std::uint32_t to) const;
    /** The same through the vertices accessible(vertex) lets in (SGameVertex: a creature's location types); empty if none. */
    NOOLITH_DATA_API std::vector<std::uint32_t> FindPath(std::uint32_t from, std::uint32_t to,
        const std::function<bool(std::uint32_t vertex)>& accessible) const;

private:
    std::uint32_t version = 0;
    std::uint8_t guid[16] = {};
    std::map<std::uint8_t, Level> levels;
    std::vector<Vertex> vertices;
    std::vector<Edge> edges;
    std::vector<DeathPoint> deathPoints;
    std::map<std::uint8_t, std::unique_ptr<CrossTable>> crossTables;
};

/**
 * The graphs of a converted game, read on first use from its data folder: the game graph (all.spawn's
 * chunk 4, else game.graph / ai\game.graph), and per level its level.ai and cross table.
 */
class AiGraphs
{
public:
    NOOLITH_DATA_API explicit AiGraphs(std::string dataDir);
    NOOLITH_DATA_API ~AiGraphs();
    const std::string& DataDir() const { return dataDir; }

    /** The game graph, or nullptr when the game has none readable. */
    NOOLITH_DATA_API const GameGraph* Game();
    /** A level's graph, or nullptr. */
    NOOLITH_DATA_API const LevelGraph* Level(const std::string& level);
    /** A level's cross table: the game graph's own, else the level's level.gct; nullptr when neither. */
    NOOLITH_DATA_API const CrossTable* Cross(const std::string& level);
    /** The level's id in the game graph, or 0xFF. */
    NOOLITH_DATA_API std::uint8_t LevelId(const std::string& level);

    /** The game vertex a level position belongs to (through the level's graph and cross table), or kInvalidGameVertex. */
    NOOLITH_DATA_API std::uint16_t GameVertexAt(const std::string& level, const float position[3]);

    /** What was read and what failed (for the log). */
    const std::vector<std::string>& Warnings() const { return warnings; }

private:
    std::string dataDir;
    bool gameTried = false;
    std::unique_ptr<GameGraph> game;
    std::map<std::string, std::unique_ptr<LevelGraph>> levelGraphs;
    std::map<std::string, std::unique_ptr<CrossTable>> crossTables;
    std::vector<std::string> warnings;
};

/** pvDecompress: X-Ray's 16-bit compressed unit vector. */
NOOLITH_DATA_API void DecompressNormal(std::uint16_t packed, float out[3]);
} // namespace noolith::ai
