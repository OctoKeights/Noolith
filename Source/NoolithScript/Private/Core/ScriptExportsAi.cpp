// The AI graphs as the scripts see them (OpenXRay xrAICore/Navigation/game_graph_script.cpp and
// the level graph's part of xrGame/level_script.cpp): game_graph() with its vertices and levels,
// level.vertex_position, level.vertex_id, level.vertex_in_direction, gg_* helpers; and the patrol
// paths (xrGame/patrol_path_script.cpp: patrol, level.patrol_path_exists) from all.spawn.

#include "Compiler.h"

#include "LuaInclude.h"
#include "ScriptCore.h"
#include "ScriptMath.h"

#include "NoolithData/AiGraph.h"
#include "NoolithData/AllSpawn.h"

#include <cmath>
#include <stdexcept>

namespace noolith::script
{
namespace
{
/** CGameGraph as a handle: the engine's graphs. */
struct GameGraphRef
{
    Engine* engine = nullptr;
    const ai::GameGraph* Graph() const { return engine ? engine->Graphs().Game() : nullptr; }
};

/** GameGraph__CVertex. */
struct GameVertexRef
{
    const ai::GameGraph::Vertex* vertex = nullptr;
    Fvector level_point() const { return vertex ? Fvector().set(vertex->levelPoint[0], vertex->levelPoint[1], vertex->levelPoint[2]) : Fvector(); }
    Fvector game_point() const { return vertex ? Fvector().set(vertex->gamePoint[0], vertex->gamePoint[1], vertex->gamePoint[2]) : Fvector(); }
    uint8_t level_id() const { return vertex ? vertex->levelId : 0xFF; }
    uint32_t level_vertex_id() const { return vertex ? vertex->levelVertexId : 0xFFFFFFFFu; }
};

/** GameGraph__LEVEL_MAP__value_type: {id, level}. */
struct LevelEntry
{
    uint8_t id = 0;
    const ai::GameGraph::Level* level = nullptr;
};

struct LevelRef
{
    const ai::GameGraph::Level* level = nullptr;
    const char* name() const { return level ? level->name.c_str() : ""; }
    const char* section() const { return level ? level->section.c_str() : ""; }
    uint8_t id() const { return level ? level->id : 0xFF; }
    Fvector offset() const { return level ? Fvector().set(level->offset[0], level->offset[1], level->offset[2]) : Fvector(); }
};

GameGraphRef GetGameGraph(lua_State* L) { return GameGraphRef{Engine::Get(L)}; }

bool GgValidVertexId(const GameGraphRef* g, uint32_t id)
{
    const ai::GameGraph* graph = g->Graph();
    return graph && graph->ValidVertexId(id);
}

GameVertexRef GgVertex(const GameGraphRef* g, uint32_t id)
{
    const ai::GameGraph* graph = g->Graph();
    return GameVertexRef{graph && graph->ValidVertexId(id) ? &graph->Vertices()[id] : nullptr};
}

uint32_t GgVertexId(const GameGraphRef* g, const GameVertexRef* v)
{
    const ai::GameGraph* graph = g->Graph();
    if (!graph || !v || !v->vertex)
        return 0xFFFFFFFFu;
    return static_cast<uint32_t>(v->vertex - graph->Vertices().data());
}

// levels(): an iterator function over {id, level} entries (luabind's return_stl_iterator makes a
// closure; a table-walking closure does the same for a for-in loop).
int GgLevels(lua_State* L)
{
    const GameGraphRef* g = luabind::object_cast<GameGraphRef*>(luabind::object(luabind::from_stack(L, 1)));
    const ai::GameGraph* graph = g ? g->Graph() : nullptr;
    luabind::object list = luabind::newtable(L);
    int n = 0;
    if (graph)
        for (const auto& [id, level] : graph->Levels())
        {
            LevelEntry entry;
            entry.id = id;
            entry.level = &level;
            list[++n] = entry;
        }
    list["n"] = n;
    list["i"] = 0;
    // The closure over the table: each call gives the next entry, nil at the end.
    list.push(L);
    lua_pushcclosure(L, +[](lua_State* S) -> int {
        luabind::object self(luabind::from_stack(S, lua_upvalueindex(1)));
        const int i = luabind::object_cast<int>(self["i"]) + 1;
        const int count = luabind::object_cast<int>(self["n"]);
        if (i > count)
        {
            lua_pushnil(S);
            return 1;
        }
        self["i"] = i;
        // Through an object: a proxy's push leaves its key on the stack and pops the value after.
        luabind::object entry = self[i];
        entry.push(S);
        return 1;
    }, 1);
    return 1;
}

const ai::LevelGraph* CurrentLevelGraph(lua_State* L)
{
    Engine* e = Engine::Get(L);
    return e && !e->LevelName().empty() ? e->Graphs().Level(e->LevelName()) : nullptr;
}

Fvector LevelVertexPosition(lua_State* L, uint32_t id)
{
    float p[3] = {0.0f, 0.0f, 0.0f};
    if (const ai::LevelGraph* g = CurrentLevelGraph(L))
        g->Position(id, p);
    return Fvector().set(p[0], p[1], p[2]);
}

uint32_t LevelVertexId(lua_State* L, const Fvector& position)
{
    const ai::LevelGraph* g = CurrentLevelGraph(L);
    const float p[3] = {position.x, position.y, position.z};
    return g ? g->VertexNear(p) : 0xFFFFFFFFu;
}

bool LevelValidVertexId(lua_State* L, uint32_t id)
{
    const ai::LevelGraph* g = CurrentLevelGraph(L);
    return g && g->ValidVertexId(id);
}

uint32_t LevelVertexCount(lua_State* L)
{
    const ai::LevelGraph* g = CurrentLevelGraph(L);
    return g ? g->VertexCount() : 0;
}

// level.vertex_in_direction: the farthest vertex reachable from one, walking a direction up to a distance.
uint32_t LevelVertexInDirection(lua_State* L, uint32_t id, Fvector direction, float maxDistance)
{
    const ai::LevelGraph* g = CurrentLevelGraph(L);
    if (!g || !g->ValidVertexId(id))
        return id;
    const float len = std::sqrt(direction.x * direction.x + direction.y * direction.y + direction.z * direction.z);
    if (len < 1e-6f || maxDistance <= 0.0f)
        return id;
    const float dx = direction.x / len, dz = direction.z / len;
    float start[3];
    g->Position(id, start);
    // Step by half a cell along the direction, staying on vertices that link on from the last (farthest_vertex_in_direction).
    uint32_t current = id;
    const float step = g->CellSize() * 0.5f;
    for (float d = step; d <= maxDistance + 1e-3f; d += step)
    {
        float pos[3];
        g->Position(current, pos);
        const float probe[3] = {start[0] + dx * d, pos[1], start[2] + dz * d};
        const uint32_t next = g->VertexId(probe);
        if (next == ai::kInvalidVertex)
            break;
        if (next == current)
            continue;
        bool linked = false;
        for (const uint32_t link : g->Vertices()[current].links)
            if (link == next)
                linked = true;
        if (!linked)
            break;
        current = next;
    }
    return current;
}

// patrol (CPatrolPathParams): a patrol path by name; made each time the scripts name one, so it
// holds a pointer into the engine's spawn data. X-Ray stops on an unknown name (THROW3), so does this.
struct PatrolRef
{
    const PatrolPath* path = nullptr;
    std::string pathName;

    explicit PatrolRef(const char* name) : pathName(name ? name : "")
    {
        Engine* engine = Engine::Current();
        const AllSpawn* spawns = engine ? engine->Spawns() : nullptr;
        path = spawns ? spawns->Patrol(pathName) : nullptr;
        if (!path)
            throw std::runtime_error("There is no patrol path named " + pathName);
    }
    PatrolRef(const char* name, int) : PatrolRef(name) {}
    PatrolRef(const char* name, int, int) : PatrolRef(name) {}
    PatrolRef(const char* name, int, int, bool) : PatrolRef(name) {}
    PatrolRef(const char* name, int, int, bool, uint32_t) : PatrolRef(name) {}

    const PatrolPoint* Point(uint32_t index) const
    {
        if (index >= path->points.size())
            throw std::runtime_error("patrol path " + pathName + " has no point " + std::to_string(index));
        return &path->points[index];
    }
    uint32_t count() const { return static_cast<uint32_t>(path->points.size()); }
    Fvector point(uint32_t index) const
    {
        const PatrolPoint* p = Point(index);
        return Fvector().set(p->position[0], p->position[1], p->position[2]);
    }
    uint32_t level_vertex_id(uint32_t index) const { return Point(index)->levelVertexId; }
    uint16_t game_vertex_id(uint32_t index) const { return Point(index)->gameVertexId; }
    Flags<uint32_t> flags(uint32_t index) const
    {
        Flags<uint32_t> f;
        f.flags = Point(index)->flags;
        return f;
    }
    bool flag(uint32_t index, uint8_t bit) const { return (Point(index)->flags & (1u << bit)) != 0; }
    const char* name(uint32_t index) const { return Point(index)->name.c_str(); }
    uint32_t index(const char* pointName) const
    {
        const int found = path->Index(pointName ? pointName : "");
        return found < 0 ? 0xFFFFFFFFu : static_cast<uint32_t>(found);
    }
    bool terminal(uint32_t index) const { return path->Terminal(index); }
    uint32_t get_nearest(const Fvector& position) const
    {
        const float p[3] = {position.x, position.y, position.z};
        const int found = path->Nearest(p);
        return found < 0 ? 0xFFFFFFFFu : static_cast<uint32_t>(found);
    }
};

bool PatrolPathExists(lua_State* L, const char* name)
{
    Engine* engine = Engine::Get(L);
    const AllSpawn* spawns = engine ? engine->Spawns() : nullptr;
    return spawns && name && spawns->Patrol(name) != nullptr;
}
} // namespace

void ExportAi(Engine& engine)
{
    using namespace luabind;
    lua_State* L = engine.State();
    module(L)
    [
        class_<GameGraphRef>("CGameGraph")
            .def("valid_vertex_id", &GgValidVertexId)
            .def("vertex", &GgVertex)
            .def("vertex_id", &GgVertexId)
            .def("accessible", +[](const GameGraphRef*, uint32_t) { return true; })
            .def("accessible", +[](const GameGraphRef*, uint32_t, bool) {}),

        class_<GameVertexRef>("GameGraph__CVertex")
            .def("level_point", &GameVertexRef::level_point)
            .def("game_point", &GameVertexRef::game_point)
            .def("level_id", &GameVertexRef::level_id)
            .def("level_vertex_id", &GameVertexRef::level_vertex_id),

        class_<LevelEntry>("GameGraph__LEVEL_MAP__value_type")
            .def_readonly("id", &LevelEntry::id)
            .property("level", +[](const LevelEntry* e) { return LevelRef{e->level}; }),

        class_<LevelRef>("GameGraph__SLevel")
            .def("name", &LevelRef::name)
            .def("section", &LevelRef::section)
            .def("id", &LevelRef::id)
            .def("offset", &LevelRef::offset),

        class_<PatrolRef>("patrol")
            .def(constructor<const char*>())
            .def(constructor<const char*, int>())
            .def(constructor<const char*, int, int>())
            .def(constructor<const char*, int, int, bool>())
            .def(constructor<const char*, int, int, bool, uint32_t>())
            .enum_("start_and_route_types")
            [
                value("start", 0),
                value("stop", 0),
                value("continue", 1),
                value("nearest", 2),
                value("custom", 3),
                value("next", 4),
                value("dummy", -1)
            ]
            .def("count", &PatrolRef::count)
            .def("point", &PatrolRef::point)
            .def("level_vertex_id", &PatrolRef::level_vertex_id)
            .def("game_vertex_id", &PatrolRef::game_vertex_id)
            .def("flags", &PatrolRef::flags)
            .def("flag", &PatrolRef::flag)
            .def("name", &PatrolRef::name)
            .def("index", &PatrolRef::index)
            .def("terminal", &PatrolRef::terminal)
            .def("get_nearest", &PatrolRef::get_nearest),

        def("game_graph", &GetGameGraph),
        def("gg_vertex_level_id", +[](lua_State* state, uint32_t id) -> uint8_t {
            const ai::GameGraph* g = Engine::Get(state) ? Engine::Get(state)->Graphs().Game() : nullptr;
            return g && g->ValidVertexId(id) ? g->Vertices()[id].levelId : 0xFF;
        }),
        def("gg_levels_count", +[](lua_State* state) -> uint32_t {
            const ai::GameGraph* g = Engine::Get(state) ? Engine::Get(state)->Graphs().Game() : nullptr;
            return g ? static_cast<uint32_t>(g->Levels().size()) : 0;
        }),
        def("gg_distance", +[](lua_State* state, uint32_t a, uint32_t b) -> float {
            const ai::GameGraph* g = Engine::Get(state) ? Engine::Get(state)->Graphs().Game() : nullptr;
            if (!g || !g->ValidVertexId(a) || !g->ValidVertexId(b))
                return 0.0f;
            const float* p = g->Vertices()[a].gamePoint;
            const float* q = g->Vertices()[b].gamePoint;
            return std::sqrt((p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]) + (p[2] - q[2]) * (p[2] - q[2]));
        })
    ];
    // The levels() iterator goes on the class by hand (a closure over the entries).
    luabind::object graphClass = luabind::globals(L)["CGameGraph"];
    lua_pushcfunction(L, &GgLevels);
    graphClass["levels"] = luabind::object(luabind::from_stack(L, -1));
    lua_pop(L, 1);

    module(L, "level")
    [
        def("vertex_position", &LevelVertexPosition),
        def("vertex_id", &LevelVertexId),
        def("valid_vertex_id", &LevelValidVertexId),
        def("vertex_count", &LevelVertexCount),
        def("vertex_in_direction", &LevelVertexInDirection),
        def("patrol_path_exists", &PatrolPathExists)
    ];
}
} // namespace noolith::script
