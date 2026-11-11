#pragma once

// A person's motivation planner (OpenXRay xrGame CStalkerPlanner, stalker_planner.cpp), what
// game_object:motivation_action_manager() gives the scripts: the engine's evaluators and actions
// the scripts' logic schemes add theirs to and make their preconditions of. Ported so far: the
// planner with its evaluators and actions as X-Ray sets them up, the sub-planners for death and
// A-Life with theirs, and the evaluators for being alive and for A-Life. Enemies, dangers, anomalies
// and items to pick up aren't ported (no memory or sight yet): those properties are false, and
// combat, danger, anomaly and gathering items do nothing.
//
// The ids are the game's own (its scripts' stalker_ids table, from its lua_help.script).

#include "ScriptPlanner.h"

#include <cstdint>

namespace noolith::script
{
class Engine;

// StalkerDecisionSpace's ids the planner uses.
struct StalkerIds
{
    std::uint32_t propertyAlive = 0, propertyDead = 1, propertyAlreadyDead = 2, propertyALife = 3, propertyPuzzleSolved = 4,
                  propertySmartTerrainTask = 5, propertyItems = 6, propertyEnemy = 7, propertyDanger = 8, propertyAnomaly = 46;
    std::uint32_t actionDead = 0, actionDying = 1, actionGatherItems = 2, actionNoALife = 3, actionSmartTerrainTask = 4,
                  actionSolveZonePuzzle = 5, actionDeathPlanner = 87, actionALifePlanner = 88, actionCombatPlanner = 89,
                  actionAnomalyPlanner = 90, actionDangerPlanner = 91;

    /** The game's stalker_ids (Call of Pripyat's numbers when a game's scripts have none). */
    static const StalkerIds& Of(Engine& engine);
};

// CStalkerPlanner
class StalkerPlanner : public ScriptActionPlanner
{
public:
    explicit StalkerPlanner(Engine& inEngine) : engine(inEngine) {}
    /** Its evaluators and actions as X-Ray adds them; the goal: the zone's puzzle solved. */
    void setup(GameObject* object) override;

private:
    Engine& engine;
};

/** A section the engine makes a person of (CAI_Stalker: class AI_STL_S). */
bool IsStalkerSection(Engine& engine, const std::string& section);
} // namespace noolith::script
