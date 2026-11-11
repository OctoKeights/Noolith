#include "NoolithData/ActionPlanner.h"

#include <algorithm>
#include <cstddef>
#include <queue>
#include <tuple>

namespace noolith::ai
{
namespace
{
// The graph engine's limit for the problem solver (CSolverBaseParameters: 8000 vertices visited).
constexpr std::size_t kMaxVisited = 8000;

std::vector<WorldProperty>::const_iterator Find(const std::vector<WorldProperty>& properties, std::uint32_t condition)
{
    auto it = std::lower_bound(properties.begin(), properties.end(), WorldProperty(condition, false));
    return it != properties.end() && it->condition == condition ? it : properties.end();
}
} // namespace

void WorldState::Add(const WorldProperty& property)
{
    auto it = std::lower_bound(properties.begin(), properties.end(), WorldProperty(property.condition, false));
    if (it != properties.end() && it->condition == property.condition)
        it->value = property.value;
    else
        properties.insert(it, property);
}

void WorldState::Remove(std::uint32_t condition)
{
    auto it = std::lower_bound(properties.begin(), properties.end(), WorldProperty(condition, false));
    if (it != properties.end() && it->condition == condition)
        properties.erase(it);
}

const WorldProperty* WorldState::Property(std::uint32_t condition) const
{
    auto it = Find(properties, condition);
    return it == properties.end() ? nullptr : &*it;
}

bool WorldState::Includes(const WorldState& other) const
{
    for (const WorldProperty& p : other.properties)
    {
        const WorldProperty* mine = Property(p.condition);
        if (!mine || mine->value != p.value)
            return false;
    }
    return true;
}

void PropertyStorage::Set(std::uint32_t condition, bool value)
{
    for (WorldProperty& p : values)
        if (p.condition == condition)
        {
            p.value = value;
            return;
        }
    values.emplace_back(condition, value);
}

bool PropertyStorage::Get(std::uint32_t condition) const
{
    for (const WorldProperty& p : values)
        if (p.condition == condition)
            return p.value;
    return false;
}

bool PropertyStorage::Has(std::uint32_t condition) const
{
    for (const WorldProperty& p : values)
        if (p.condition == condition)
            return true;
    return false;
}

ActionPlanner::~ActionPlanner() { Clear(); }

void ActionPlanner::Reset()
{
    // CProblemSolver::setup and CActionPlanner::setup: the actions and evaluators stay.
    target.Clear();
    current.Clear();
    solution.clear();
    solutionChanged = false;
    actuality = true;
    failed = false;
    currentAction = kNoAction;
    storage.Clear();
    initialized = false;
}

bool ActionPlanner::AddAction(std::uint32_t id, PlannerAction* action)
{
    if (!action || actions.count(id))
        return false;
    actions[id] = action;
    actuality = false;
    return true;
}

void ActionPlanner::RemoveAction(std::uint32_t id)
{
    auto it = actions.find(id);
    if (it == actions.end())
        return;
    PlannerAction* action = it->second;
    actions.erase(it);
    actuality = false;
    ReleaseAction(action);
}

PlannerAction* ActionPlanner::Action(std::uint32_t id) const
{
    auto it = actions.find(id);
    return it == actions.end() ? nullptr : it->second;
}

bool ActionPlanner::AddEvaluator(std::uint32_t id, PlannerEvaluator* evaluator)
{
    if (!evaluator || evaluators.count(id))
        return false;
    evaluators[id] = evaluator;
    return true;
}

void ActionPlanner::RemoveEvaluator(std::uint32_t id)
{
    auto it = evaluators.find(id);
    if (it == evaluators.end())
        return;
    PlannerEvaluator* evaluator = it->second;
    evaluators.erase(it);
    actuality = false;
    ReleaseEvaluator(evaluator);
}

PlannerEvaluator* ActionPlanner::Evaluator(std::uint32_t id) const
{
    auto it = evaluators.find(id);
    return it == evaluators.end() ? nullptr : it->second;
}

void ActionPlanner::Clear()
{
    // CProblemSolver::clear: the last ones first.
    while (!actions.empty())
        RemoveAction(std::prev(actions.end())->first);
    while (!evaluators.empty())
        RemoveEvaluator(std::prev(evaluators.end())->first);
}

void ActionPlanner::SetTarget(const WorldState& state)
{
    actuality = actuality && target == state;
    target = state;
}

bool ActionPlanner::Actual() const
{
    if (!actuality)
        return false;
    for (const WorldProperty& p : current.Properties())
    {
        PlannerEvaluator* evaluator = Evaluator(p.condition);
        if (!evaluator || evaluator->Evaluate() != p.value)
            return false;
    }
    return true;
}

bool ActionPlanner::WorldValue(std::uint32_t condition) const
{
    if (const WorldProperty* known = current.Property(condition))
        return known->value;
    bool value = false;
    if (PlannerEvaluator* evaluator = Evaluator(condition))
        value = evaluator->Evaluate();
    else
        MissingEvaluator(condition);
    current.Add(WorldProperty(condition, value));
    return value;
}

bool ActionPlanner::Value(const WorldState& state, std::uint32_t condition) const
{
    const WorldProperty* p = state.Property(condition);
    return p ? p->value : WorldValue(condition);
}

bool ActionPlanner::Applicable(const WorldState& state, const PlannerAction& action) const
{
    // COperatorAbstract::applicable: every precondition holds in the state (the world where the
    // state says nothing).
    for (const WorldProperty& p : action.Conditions().Properties())
        if (Value(state, p.condition) != p.value)
            return false;
    return true;
}

WorldState ActionPlanner::Apply(const WorldState& state, const PlannerAction& action) const
{
    // COperatorAbstract::apply: the effects on top of the state, keeping only what differs from
    // the world.
    WorldState result = state;
    for (const WorldProperty& p : action.Effects().Properties())
    {
        if (WorldValue(p.condition) == p.value)
            result.Remove(p.condition);
        else
            result.Add(p);
    }
    return result;
}

bool ActionPlanner::GoalReached(const WorldState& state) const
{
    for (const WorldProperty& p : target.Properties())
        if (Value(state, p.condition) != p.value)
            return false;
    return true;
}

std::uint32_t ActionPlanner::Estimate(const WorldState& state) const
{
    // CProblemSolver::estimate_edge_weight: the goal's properties the state doesn't give as the goal
    // wants them (one it says nothing of counts too).
    std::uint32_t result = 0;
    for (const WorldProperty& p : target.Properties())
    {
        const WorldProperty* mine = state.Property(p.condition);
        if (!mine || mine->value != p.value)
            ++result;
    }
    return result;
}

bool ActionPlanner::Search()
{
    // The graph engine's A* over world states, from the world as it is (the empty state) to one
    // that reaches the goal; the path is the actions' ids.
    struct Node
    {
        WorldState state;
        std::uint32_t g = 0;
        std::size_t parent = static_cast<std::size_t>(-1);
        std::uint32_t action = kNoAction;
        bool closed = false;
    };
    std::vector<Node> nodes;
    std::map<WorldState, std::size_t> index;
    using Entry = std::tuple<std::uint32_t, std::size_t, std::size_t>; // f, order, node
    std::priority_queue<Entry, std::vector<Entry>, std::greater<Entry>> open;
    std::size_t order = 0;

    nodes.push_back(Node{WorldState(), 0, static_cast<std::size_t>(-1), kNoAction, false});
    index[nodes[0].state] = 0;
    open.emplace(Estimate(nodes[0].state), order++, 0);
    std::size_t visited = 0;
    while (!open.empty())
    {
        const auto [f, o, n] = open.top();
        (void)o;
        open.pop();
        if (nodes[n].closed || f != nodes[n].g + Estimate(nodes[n].state))
            continue; // a stale entry
        nodes[n].closed = true;
        if (GoalReached(nodes[n].state))
        {
            std::vector<std::uint32_t> path;
            for (std::size_t i = n; nodes[i].parent != static_cast<std::size_t>(-1); i = nodes[i].parent)
                path.push_back(nodes[i].action);
            std::reverse(path.begin(), path.end());
            solution = std::move(path);
            return true;
        }
        if (++visited > kMaxVisited)
            return false;
        for (const auto& [id, action] : actions)
        {
            if (!Applicable(nodes[n].state, *action))
                continue;
            WorldState next = Apply(nodes[n].state, *action);
            const std::uint32_t g = nodes[n].g + action->Weight(next, nodes[n].state);
            auto it = index.find(next);
            if (it == index.end())
            {
                const std::size_t added = nodes.size();
                const std::uint32_t h = Estimate(next);
                index.emplace(next, added);
                nodes.push_back(Node{std::move(next), g, n, id, false});
                open.emplace(g + h, order++, added);
            }
            else if (!nodes[it->second].closed && g < nodes[it->second].g)
            {
                Node& known = nodes[it->second];
                known.g = g;
                known.parent = n;
                known.action = id;
                open.emplace(g + Estimate(known.state), order++, it->second);
            }
        }
    }
    return false;
}

void ActionPlanner::Solve()
{
    // CProblemSolver::solve: a new plan only when the old one doesn't hold any more.
    solutionChanged = false;
    if (Actual())
        return;
    actuality = true;
    solutionChanged = true;
    current.Clear();
    try
    {
        failed = !Search();
    }
    catch (...)
    {
        actuality = false; // an evaluator failed: plan again next time
        throw;
    }
}

void ActionPlanner::Update()
{
    Solve();
    if (solution.empty())
        return;
    PlannerAction* first = Action(solution.front());
    if (!first)
        return;
    if (!initialized || currentAction != solution.front())
    {
        if (initialized)
            if (PlannerAction* before = CurrentAction())
                before->Finalize();
        initialized = true;
        currentAction = solution.front();
        first->Initialize();
    }
    first->Execute();
}

void ActionPlanner::Finalize()
{
    if (initialized)
        if (PlannerAction* action = CurrentAction())
            action->Finalize();
    initialized = false;
}
} // namespace noolith::ai
