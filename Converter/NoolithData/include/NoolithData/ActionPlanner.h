#pragma once

// X-Ray's action planner, the GOAP planner its people's AI and the scripts' logic schemes run on
// (OpenXRay xrAICore CProblemSolver, COperatorAbstract, CConditionState; xrGame CActionPlanner,
// CActionBase, CPropertyEvaluator, CPropertyStorage). Plain C++.
//
// A world state is a set of properties (an id and a bool) sorted by id. The planner's evaluators
// give the current value of each property; its actions have preconditions and effects; A* finds
// the cheapest chain of actions from the world as it is to the goal. As in X-Ray, a property is
// evaluated only when the search asks for it, the search's states keep only what differs from the
// world as it is, and a plan is kept while every property it was made from evaluates the same.

#include "NoolithData/Export.h"

#include <cstdint>
#include <map>
#include <vector>

namespace noolith::ai
{
// GraphEngineSpace::CWorldProperty
struct WorldProperty
{
    std::uint32_t condition = 0;
    bool value = false;

    WorldProperty() = default;
    WorldProperty(std::uint32_t inCondition, bool inValue) : condition(inCondition), value(inValue) {}
    bool operator<(const WorldProperty& other) const
    {
        return condition < other.condition || (condition == other.condition && value < other.value);
    }
    bool operator==(const WorldProperty& other) const { return condition == other.condition && value == other.value; }
};

// GraphEngineSpace::CWorldState (CConditionState): properties sorted by id, one per id.
class WorldState
{
public:
    /** Adds the property (or sets its value when its id is there already). */
    NOOLITH_DATA_API void Add(const WorldProperty& property);
    NOOLITH_DATA_API void Remove(std::uint32_t condition);
    void Clear() { properties.clear(); }
    /** The property with this id; nullptr if there's none. */
    NOOLITH_DATA_API const WorldProperty* Property(std::uint32_t condition) const;
    /** Every property of other is here with the same value. */
    NOOLITH_DATA_API bool Includes(const WorldState& other) const;
    const std::vector<WorldProperty>& Properties() const { return properties; }
    bool Empty() const { return properties.empty(); }

    bool operator==(const WorldState& other) const { return properties == other.properties; }
    bool operator<(const WorldState& other) const { return properties < other.properties; }

private:
    std::vector<WorldProperty> properties;
};

// CPropertyStorage: values the actions set for the evaluators to read (property_storage).
class PropertyStorage
{
public:
    NOOLITH_DATA_API void Set(std::uint32_t condition, bool value);
    /** The value set; false if none was. */
    NOOLITH_DATA_API bool Get(std::uint32_t condition) const;
    NOOLITH_DATA_API bool Has(std::uint32_t condition) const;
    void Clear() { values.clear(); }

private:
    std::vector<WorldProperty> values;
};

// CPropertyEvaluator: the current value of a property.
class PlannerEvaluator
{
public:
    virtual ~PlannerEvaluator() = default;
    virtual bool Evaluate() { return false; }
};

// COperatorAbstract with CActionBase's weight: an action's preconditions and effects, and what it
// does while it's the plan's first.
class PlannerAction
{
public:
    virtual ~PlannerAction() = default;

    const WorldState& Conditions() const { return conditions; }
    const WorldState& Effects() const { return effects; }
    void AddCondition(const WorldProperty& condition) { conditions.Add(condition); }
    void RemoveCondition(std::uint32_t condition) { conditions.Remove(condition); }
    void AddEffect(const WorldProperty& effect) { effects.Add(effect); }
    void RemoveEffect(std::uint32_t effect) { effects.Remove(effect); }

    // CActionBase::weight and set_weight: the cost of the action in a plan, 1 unless set. (X-Ray's
    // minimum weight is worked out once, before an action has its preconditions and effects, so
    // it's always 0 and leaves the weight as it's set.)
    virtual std::uint16_t Weight(const WorldState& to, const WorldState& from) const
    {
        (void)to;
        (void)from;
        return weight;
    }
    void SetWeight(std::uint16_t value) { weight = value; }

    virtual void Initialize() {}
    virtual void Execute() {}
    virtual void Finalize() {}

private:
    WorldState conditions, effects;
    std::uint16_t weight = 1;
};

// CActionPlanner (searching forwards, as the scripts' and the people's planners do) over
// CProblemSolver. It owns its actions and evaluators: they go through ReleaseAction and
// ReleaseEvaluator when they're removed, so a class that overrides those calls Clear() in its own
// destructor.
class ActionPlanner
{
public:
    static constexpr std::uint32_t kNoAction = 0xFFFFFFFFu;

    ActionPlanner() = default;
    NOOLITH_DATA_API virtual ~ActionPlanner();
    ActionPlanner(const ActionPlanner&) = delete;
    ActionPlanner& operator=(const ActionPlanner&) = delete;

    /** CActionPlanner::setup (without the object): no plan, no current action, the storage empty. */
    NOOLITH_DATA_API void Reset();
    /**
     * CActionPlanner::update: plans again unless the plan is still good, then runs the plan's first
     * action: the one before it finalized and this one initialized when it changed, then executed.
     */
    NOOLITH_DATA_API void Update();
    /** The current action's finalize; the planner starts again on its next update. */
    NOOLITH_DATA_API void Finalize();

    /** False (and nothing is added) if the id is taken. */
    NOOLITH_DATA_API bool AddAction(std::uint32_t id, PlannerAction* action);
    NOOLITH_DATA_API void RemoveAction(std::uint32_t id);
    NOOLITH_DATA_API PlannerAction* Action(std::uint32_t id) const;
    NOOLITH_DATA_API bool AddEvaluator(std::uint32_t id, PlannerEvaluator* evaluator);
    NOOLITH_DATA_API void RemoveEvaluator(std::uint32_t id);
    NOOLITH_DATA_API PlannerEvaluator* Evaluator(std::uint32_t id) const;
    /** Every action and evaluator removed. */
    NOOLITH_DATA_API void Clear();

    std::uint32_t CurrentActionId() const { return currentAction; }
    PlannerAction* CurrentAction() const { return Action(currentAction); }
    bool Initialized() const { return initialized; }

    /** set_goal_world_state: the plan is made again when the goal changes. */
    NOOLITH_DATA_API void SetTarget(const WorldState& state);
    const WorldState& Target() const { return target; }
    /** The properties evaluated for the last plan, as they were then. */
    const WorldState& Current() const { return current; }
    /** The plan still holds: nothing changed and every property it was made from evaluates the same. */
    NOOLITH_DATA_API bool Actual() const;

    /** The plan: action ids, the first one running. */
    const std::vector<std::uint32_t>& Solution() const { return solution; }
    /** The last search found no plan (the one before is kept). */
    bool Failed() const { return failed; }
    bool SolutionChanged() const { return solutionChanged; }
    const std::map<std::uint32_t, PlannerAction*>& Actions() const { return actions; }
    const std::map<std::uint32_t, PlannerEvaluator*>& Evaluators() const { return evaluators; }

    PropertyStorage storage;

protected:
    virtual void ReleaseAction(PlannerAction* action) { delete action; }
    virtual void ReleaseEvaluator(PlannerEvaluator* evaluator) { delete evaluator; }
    /** A precondition or goal names a property no evaluator gives; it counts as false. */
    virtual void MissingEvaluator(std::uint32_t condition) const { (void)condition; }

private:
    void Solve();
    bool Search();
    /** The world's value of a property, evaluated the first time a search asks for it. */
    bool WorldValue(std::uint32_t condition) const;
    bool Value(const WorldState& state, std::uint32_t condition) const;
    bool Applicable(const WorldState& state, const PlannerAction& action) const;
    WorldState Apply(const WorldState& state, const PlannerAction& action) const;
    bool GoalReached(const WorldState& state) const;
    std::uint32_t Estimate(const WorldState& state) const;

    std::map<std::uint32_t, PlannerAction*> actions;
    std::map<std::uint32_t, PlannerEvaluator*> evaluators;
    std::vector<std::uint32_t> solution;
    WorldState target;
    mutable WorldState current;
    std::uint32_t currentAction = kNoAction;
    bool initialized = false;
    bool actuality = false;
    bool solutionChanged = false;
    bool failed = false;
};
} // namespace noolith::ai
