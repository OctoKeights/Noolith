// A person's motivation planner (OpenXRay xrGame: stalker_planner.cpp, stalker_death_planner.cpp,
// stalker_alife_planner.cpp, stalker_property_evaluators.cpp), as far as ported (StalkerPlanner.h).

#include "Compiler.h"

#include "StalkerPlanner.h"

#include "ALife.h"
#include "GameObject.h"
#include "LuaInclude.h"
#include "NoolithData/Ini.h"
#include "ScriptCore.h"

#include <memory>

namespace noolith::script
{
namespace
{
std::uint32_t ScriptId(lua_State* L, const char* name, std::uint32_t fallback)
{
    luabind::object ids = luabind::globals(L)["stalker_ids"];
    if (!ids.is_valid() || (luabind::type(ids) != LUA_TTABLE && luabind::type(ids) != LUA_TUSERDATA))
        return fallback;
    luabind::object value = ids[name];
    return value.is_valid() && luabind::type(value) == LUA_TNUMBER ? luabind::object_cast<std::uint32_t>(value) : fallback;
}

// CStalkerPropertyEvaluatorAlive
class EvaluatorAlive : public ScriptEvaluator
{
public:
    EvaluatorAlive(GameObject* object, const char* name) : ScriptEvaluator(object, name) {}
    bool evaluate() override { return m_object && m_object->alive(); }
};

// CStalkerPropertyEvaluatorALife: the simulator runs.
class EvaluatorALife : public ScriptEvaluator
{
public:
    EvaluatorALife(GameObject* object, const char* name) : ScriptEvaluator(object, name) {}
    bool evaluate() override { return m_object && m_object->GetEngine().ALife() != nullptr; }
};

// CStalkerPropertyEvaluatorSmartTerrainTask: its server object has a smart terrain.
class EvaluatorSmartTerrainTask : public ScriptEvaluator
{
public:
    EvaluatorSmartTerrainTask(GameObject* object, const char* name) : ScriptEvaluator(object, name) {}
    bool evaluate() override
    {
        ALifeSimulator* alife = m_object ? m_object->GetEngine().ALife() : nullptr;
        const ServerMonsterAbstract* stalker = alife ? dynamic_cast<const ServerMonsterAbstract*>(alife->Object(m_object->id())) : nullptr;
        return stalker && stalker->smartTerrainId != 0xFFFF;
    }
};

// CStalkerPropertyEvaluatorMember: a value in the planner's storage.
class EvaluatorStorage : public ScriptEvaluator
{
public:
    EvaluatorStorage(std::uint32_t inProperty, const char* name) : ScriptEvaluator(nullptr, name), property(inProperty) {}
    bool evaluate() override { return m_storage && m_storage->Get(property); }

private:
    std::uint32_t property;
};

// CStalkerActionDead's part that's ported: once it's run, the person is dead to the planner.
class ActionDying : public ScriptAction
{
public:
    ActionDying(GameObject* object, const char* name, std::uint32_t inDead) : ScriptAction(object, name), dead(inDead) {}
    void execute() override
    {
        ScriptAction::execute();
        if (m_storage)
            m_storage->Set(dead, true);
    }

private:
    std::uint32_t dead;
};

template <class T, class... Args>
T* Make(Args&&... args)
{
    return luabind::luabind_new<T>(std::forward<Args>(args)...);
}

void Condition(ScriptAction* action, std::uint32_t property, bool value) { action->AddCondition(ai::WorldProperty(property, value)); }
void Effect(ScriptAction* action, std::uint32_t property, bool value) { action->AddEffect(ai::WorldProperty(property, value)); }

// CStalkerDeathPlanner
class DeathPlanner : public ScriptPlannerAction
{
public:
    DeathPlanner(GameObject* object, const char* name, const StalkerIds& inIds) : ScriptPlannerAction(object, name), ids(inIds) {}
    void setup(GameObject* object, ai::PropertyStorage* parentStorage) override
    {
        ScriptPlannerAction::setup(object, parentStorage);
        Clear();
        AddScriptEvaluator(ids.propertyPuzzleSolved, Make<ScriptEvaluatorConst>(false));
        AddScriptEvaluator(ids.propertyDead, Make<EvaluatorStorage>(ids.propertyDead, "is_dead"));
        ScriptAction* dying = Make<ActionDying>(object, "dying", ids.propertyDead);
        Condition(dying, ids.propertyDead, false);
        Effect(dying, ids.propertyDead, true);
        AddScriptAction(ids.actionDying, dying);
        ScriptAction* dead = Make<ScriptAction>(object, "dead");
        Condition(dead, ids.propertyDead, true);
        Effect(dead, ids.propertyPuzzleSolved, true);
        AddScriptAction(ids.actionDead, dead);
    }

private:
    const StalkerIds& ids;
};

// CStalkerALifePlanner. Its actions don't move the person yet: the simulator walks it to its
// smart terrain's job until the scripts' logic takes it over.
class ALifePlanner : public ScriptPlannerAction
{
public:
    ALifePlanner(GameObject* object, const char* name, const StalkerIds& inIds) : ScriptPlannerAction(object, name), ids(inIds) {}
    void setup(GameObject* object, ai::PropertyStorage* parentStorage) override
    {
        ScriptPlannerAction::setup(object, parentStorage);
        Clear();
        AddScriptEvaluator(ids.propertyPuzzleSolved, Make<ScriptEvaluatorConst>(false));
        AddScriptEvaluator(ids.propertySmartTerrainTask, Make<EvaluatorSmartTerrainTask>(object, "under smart terrain"));
        AddScriptEvaluator(ids.propertyALife, Make<EvaluatorALife>(object, "ALife Simulator"));
        ScriptAction* action = Make<ScriptAction>(object, "free_no_alife");
        Condition(action, ids.propertyALife, false);
        Condition(action, ids.propertyPuzzleSolved, false);
        Effect(action, ids.propertyPuzzleSolved, true);
        AddScriptAction(ids.actionNoALife, action);
        action = Make<ScriptAction>(object, "smart terrain : get task location");
        Condition(action, ids.propertyALife, true);
        Condition(action, ids.propertySmartTerrainTask, true);
        Effect(action, ids.propertySmartTerrainTask, false);
        AddScriptAction(ids.actionSmartTerrainTask, action);
        action = Make<ScriptAction>(object, "solve_zone_puzzle");
        Condition(action, ids.propertyALife, true);
        Condition(action, ids.propertySmartTerrainTask, false);
        Condition(action, ids.propertyPuzzleSolved, false);
        Effect(action, ids.propertyPuzzleSolved, true);
        AddScriptAction(ids.actionSolveZonePuzzle, action);
    }

private:
    const StalkerIds& ids;
};
} // namespace

const StalkerIds& StalkerIds::Of(Engine& engine)
{
    std::shared_ptr<void>& kept = engine.Singleton("stalker_ids");
    if (!kept)
    {
        auto ids = std::make_shared<StalkerIds>();
        lua_State* L = engine.State();
        ids->propertyAlive = ScriptId(L, "property_alive", ids->propertyAlive);
        ids->propertyDead = ScriptId(L, "property_dead", ids->propertyDead);
        ids->propertyAlreadyDead = ScriptId(L, "property_already_dead", ids->propertyAlreadyDead);
        ids->propertyALife = ScriptId(L, "property_alife", ids->propertyALife);
        ids->propertyPuzzleSolved = ScriptId(L, "property_puzzle_solved", ids->propertyPuzzleSolved);
        ids->propertySmartTerrainTask = ScriptId(L, "property_smart_terrain_task", ids->propertySmartTerrainTask);
        ids->propertyItems = ScriptId(L, "property_items", ids->propertyItems);
        ids->propertyEnemy = ScriptId(L, "property_enemy", ids->propertyEnemy);
        ids->propertyDanger = ScriptId(L, "property_danger", ids->propertyDanger);
        ids->propertyAnomaly = ScriptId(L, "property_anomaly", ids->propertyAnomaly);
        ids->actionDead = ScriptId(L, "action_dead", ids->actionDead);
        ids->actionDying = ScriptId(L, "action_dying", ids->actionDying);
        ids->actionGatherItems = ScriptId(L, "action_gather_items", ids->actionGatherItems);
        ids->actionNoALife = ScriptId(L, "action_no_alife", ids->actionNoALife);
        ids->actionSmartTerrainTask = ScriptId(L, "action_smart_terrain_task", ids->actionSmartTerrainTask);
        ids->actionSolveZonePuzzle = ScriptId(L, "action_solve_zone_puzzle", ids->actionSolveZonePuzzle);
        ids->actionDeathPlanner = ScriptId(L, "action_death_planner", ids->actionDeathPlanner);
        ids->actionALifePlanner = ScriptId(L, "action_alife_planner", ids->actionALifePlanner);
        ids->actionCombatPlanner = ScriptId(L, "action_combat_planner", ids->actionCombatPlanner);
        ids->actionAnomalyPlanner = ScriptId(L, "action_anomaly_planner", ids->actionAnomalyPlanner);
        ids->actionDangerPlanner = ScriptId(L, "action_danger_planner", ids->actionDangerPlanner);
        kept = ids;
    }
    return *static_cast<const StalkerIds*>(kept.get());
}

void StalkerPlanner::setup(GameObject* object)
{
    ScriptActionPlanner::setup(object);
    Clear();
    const StalkerIds& ids = StalkerIds::Of(engine);

    // add_evaluators
    AddScriptEvaluator(ids.propertyAlreadyDead, Make<ScriptEvaluatorConst>(false));
    AddScriptEvaluator(ids.propertyPuzzleSolved, Make<ScriptEvaluatorConst>(false));
    AddScriptEvaluator(ids.propertyAlive, Make<EvaluatorAlive>(object, "is_alive"));
    AddScriptEvaluator(ids.propertyEnemy, Make<ScriptEvaluatorConst>(false));    // no memory of enemies yet
    AddScriptEvaluator(ids.propertyDanger, Make<ScriptEvaluatorConst>(false));   // nor of dangers
    AddScriptEvaluator(ids.propertyAnomaly, Make<ScriptEvaluatorConst>(false));  // nor anomalies near
    AddScriptEvaluator(ids.propertyItems, Make<ScriptEvaluatorConst>(false));    // nor items to pick up

    // add_actions
    ScriptAction* action = Make<DeathPlanner>(object, "death_planner", ids);
    Condition(action, ids.propertyAlive, false);
    Condition(action, ids.propertyPuzzleSolved, false);
    Effect(action, ids.propertyPuzzleSolved, true);
    AddScriptAction(ids.actionDeathPlanner, action);

    action = Make<ALifePlanner>(object, "alife_planner", ids);
    Condition(action, ids.propertyAlive, true);
    Condition(action, ids.propertyEnemy, false);
    Condition(action, ids.propertyAnomaly, false);
    Condition(action, ids.propertyDanger, false);
    Condition(action, ids.propertyItems, false);
    Condition(action, ids.propertyPuzzleSolved, false);
    Effect(action, ids.propertyPuzzleSolved, true);
    AddScriptAction(ids.actionALifePlanner, action);

    // The combat, danger and anomaly planners: the scripts add their actions and evaluators to
    // them; the engine's own aren't ported.
    action = Make<ScriptPlannerAction>(object, "combat_planner");
    Condition(action, ids.propertyAlive, true);
    Condition(action, ids.propertyAnomaly, false);
    Condition(action, ids.propertyEnemy, true);
    Effect(action, ids.propertyEnemy, false);
    AddScriptAction(ids.actionCombatPlanner, action);

    action = Make<ScriptPlannerAction>(object, "danger_planner");
    Condition(action, ids.propertyAlive, true);
    Condition(action, ids.propertyEnemy, false);
    Condition(action, ids.propertyAnomaly, false);
    Condition(action, ids.propertyDanger, true);
    Effect(action, ids.propertyDanger, false);
    AddScriptAction(ids.actionDangerPlanner, action);

    action = Make<ScriptPlannerAction>(object, "anomaly_planner");
    Condition(action, ids.propertyAlive, true);
    Condition(action, ids.propertyAnomaly, true);
    Effect(action, ids.propertyAnomaly, false);
    AddScriptAction(ids.actionAnomalyPlanner, action);

    action = Make<ScriptAction>(object, "gather_items");
    Condition(action, ids.propertyAlive, true);
    Condition(action, ids.propertyEnemy, false);
    Condition(action, ids.propertyAnomaly, false);
    Condition(action, ids.propertyDanger, false);
    Condition(action, ids.propertyItems, true);
    Effect(action, ids.propertyItems, false);
    AddScriptAction(ids.actionGatherItems, action);

    ai::WorldState goal;
    goal.Add(ai::WorldProperty(ids.propertyPuzzleSolved, true));
    SetTarget(goal);
}

bool IsStalkerSection(Engine& engine, const std::string& section)
{
    Ini* ini = engine.SystemIni();
    const std::string* cls = ini ? ini->ReadString(section, "class") : nullptr;
    return cls && *cls == "AI_STL_S";
}
} // namespace noolith::script
